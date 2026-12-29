pub mod audio_quality;
pub mod process;
use std::{sync::atomic::AtomicBool, time::{Duration, Instant}};
use crate::{
    analysis::Word,
    render_style::{self, RenderStyle},
};
use std::path::Path;

pub(crate) const LOCAL_INPUT: [&str; 4] = [
    "-protocol_whitelist",
    "file",
    "-format_whitelist",
    "mov,matroska,webm",
];

#[derive(Debug, Clone)]
pub struct Source {
    pub duration_ms: u64,
    /// Pixel dimensions after FFmpeg applies the stream display rotation.
    pub width: u32,
    pub height: u32,
}

pub(crate) fn source_path(path: &Path) -> Result<std::path::PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| format!("Invalid local path: {e}"))?;
    if !crate::analysis::is_local_path(&absolute) {
        return Err("Choose a local recording, not a network or device path.".into());
    }
    let path = absolute
        .canonicalize()
        .map_err(|e| format!("Cannot open source: {e}"))?;
    if !crate::analysis::is_local_path(&path) || !path.is_file() {
        return Err("Choose a local regular file.".into());
    }
    Ok(path)
}

pub fn probe(path: &Path) -> Result<Source, String> {
    probe_file(&source_path(path)?)
}

fn probe_file(path: &Path) -> Result<Source, String> {
    probe_controlled(path, &AtomicBool::new(false))
}

fn probe_controlled(path: &Path, stop: &AtomicBool) -> Result<Source, String> {
    let mut command = crate::media_tools::command("ffprobe");
    command
        .args(["-v", "error"])
        .args(LOCAL_INPUT)
        .args([
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=width,height,duration:stream_side_data=side_data_type,rotation:format=duration",
            "-of",
            "json",
            "-i",
        ])
        .arg(path);
    let result = process::capture(&mut command, "ffprobe", stop, Duration::from_secs(60), None)?;
    let metadata: serde_json::Value = serde_json::from_slice(&result)
        .map_err(|e| format!("Invalid media metadata: {e}"))?;
    let stream = metadata["streams"].get(0).ok_or("No video stream found.")?;
    let dimension = |key: &str| {
        stream[key]
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| *value > 0)
            .ok_or_else(|| format!("Invalid video {key}."))
    };
    let duration = [&stream["duration"], &metadata["format"]["duration"]]
        .into_iter()
        .filter_map(|value| value.as_str()?.parse::<f64>().ok())
        .find(|value| value.is_finite() && *value > 0.0 && *value <= 604_800.0)
        .ok_or("A finite video duration of up to seven days is required.")?;
    let mut width = dimension("width")?;
    let mut height = dimension("height")?;
    // FFmpeg autorotates before our preview and export filters. Plan source
    // padding and both speaker crops in the displayed frame, rotating only once.
    if swaps_axes(stream) {
        std::mem::swap(&mut width, &mut height);
    }
    Ok(Source {
        duration_ms: (duration * 1000.0).floor() as u64,
        width,
        height,
    })
}

fn swaps_axes(stream: &serde_json::Value) -> bool {
    stream["side_data_list"]
        .as_array()
        .and_then(|data| {
            data.iter().find(|item| item["side_data_type"] == "Display Matrix")
        })
        .and_then(|matrix| matrix["rotation"].as_i64())
        .is_some_and(|degrees| degrees.rem_euclid(180) == 90)
}

fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

pub fn preview(path: &Path, at_ms: u64) -> Result<Vec<u8>, String> {
    preview_controlled(path, at_ms, &AtomicBool::new(false))
}

pub fn preview_controlled(path: &Path, at_ms: u64, stop: &AtomicBool) -> Result<Vec<u8>, String> {
    process::check(stop)?;
    let path = source_path(path)?;
    let mut command = crate::media_tools::command("ffmpeg");
    command
        .args(["-v", "error", "-nostdin"])
        .args(LOCAL_INPUT)
        .arg("-ss")
        .arg(seconds(at_ms))
        .arg("-i")
        .arg(path)
        .args([
            "-map",
            "0:V:0",
            "-frames:v",
            "1",
            "-vf",
            "scale=640:640:force_original_aspect_ratio=decrease",
            "-an",
            "-c:v",
            "png",
            "-threads",
            "1",
            "-f",
            "image2pipe",
            "pipe:1",
        ]);
    let png = process::capture(&mut command, "ffmpeg", stop, Duration::from_secs(45), None)?;
    if png.is_empty() {
        return Err("No video frame at that position.".into());
    }
    Ok(png)
}

pub fn export(path: &Path, destination: &Path, start_ms: u64, end_ms: u64) -> Result<(), String> {
    ExportSource::open(path)?.export(destination, start_ms, end_ms, true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioMode {
    #[default]
    Original,
    Normalize,
}
impl AudioMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Normalize => "loudnorm-i16-tp2",
        }
    }
}
pub fn export_with_audio(
    path: &Path,
    destination: &Path,
    start_ms: u64,
    end_ms: u64,
    audio: AudioMode,
) -> Result<(), String> {
    ExportSource::open(path)?.export_with_audio(destination, start_ms, end_ms, true, audio)
}

pub struct ExportSource {
    path: std::path::PathBuf,
    metadata: Source,
}

impl ExportSource {
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::open_controlled(path, &AtomicBool::new(false))
    }

    pub fn open_controlled(path: &Path, stop: &AtomicBool) -> Result<Self, String> {
        let path = source_path(path)?;
        let metadata = probe_controlled(&path, stop)?;
        Ok(Self { path, metadata })
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.metadata.width, self.metadata.height)
    }

    pub fn check_range(&self, start_ms: u64, end_ms: u64) -> Result<(), String> {
        if start_ms >= end_ms
            || end_ms > self.metadata.duration_ms
            || end_ms - start_ms > crate::project::MAX_CLIP_MS
        {
            return Err("Choose an ordered clip within the source, up to three minutes.".into());
        }
        Ok(())
    }

    pub fn export(
        &self,
        destination: &Path,
        start_ms: u64,
        end_ms: u64,
        vertical: bool,
    ) -> Result<(), String> {
        self.export_with_audio(destination, start_ms, end_ms, vertical, AudioMode::Original)
    }
    pub fn export_with_audio(
        &self,
        destination: &Path,
        start_ms: u64,
        end_ms: u64,
        vertical: bool,
        audio: AudioMode,
    ) -> Result<(), String> {
        self.check_range(start_ms, end_ms)?;
        self.export_styled(
            destination,
            start_ms,
            end_ms,
            RenderStyle::default().resolved(vertical),
            &[],
            audio,
        )
    }
    pub fn export_styled(
        &self,
        destination: &Path,
        start_ms: u64,
        end_ms: u64,
        style: RenderStyle,
        words: &[Word],
        audio: AudioMode,
    ) -> Result<(), String> {
        self.export_styled_report(destination, start_ms, end_ms, style, words, audio)
            .map(|_| ())
    }
    /// Same render path with measured encoded audio metrics for package manifests.
    pub fn export_styled_report(
        &self,
        destination: &Path,
        start_ms: u64,
        end_ms: u64,
        style: RenderStyle,
        words: &[Word],
        audio: AudioMode,
    ) -> Result<Option<audio_quality::AudioReview>, String> {
        self.export_controlled(
            destination, start_ms, end_ms, style, words, audio,
            &AtomicBool::new(false), &mut |_| {},
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn export_controlled(
        &self,
        destination: &Path,
        start_ms: u64,
        end_ms: u64,
        style: RenderStyle,
        words: &[Word],
        audio: AudioMode,
        stop: &AtomicBool,
        report: &mut dyn FnMut(String),
    ) -> Result<Option<audio_quality::AudioReview>, String> {
        process::check(stop)?;
        self.check_range(start_ms, end_ms)?;
        let plan = render_style::plan(style, self.dimensions(), start_ms, end_ms, words, None)?;
        export_clip(&self.path, destination, start_ms, end_ms, plan, audio, stop, report)
    }
    pub fn check_style(
        &self,
        start: u64,
        end: u64,
        style: RenderStyle,
        words: &[Word],
    ) -> Result<(), String> {
        self.check_range(start, end)?;
        render_style::plan(style, self.dimensions(), start, end, words, None).map(|_| ())
    }
    pub fn preview_styled(
        &self,
        start_ms: u64,
        end_ms: u64,
        at_ms: u64,
        style: RenderStyle,
        words: &[Word],
    ) -> Result<Vec<u8>, String> {
        self.preview_styled_controlled(start_ms, end_ms, at_ms, style, words, &AtomicBool::new(false))
    }
    pub fn preview_styled_controlled(
        &self, start_ms: u64, end_ms: u64, at_ms: u64, style: RenderStyle,
        words: &[Word], stop: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        process::check(stop)?;
        self.check_range(start_ms, end_ms)?;
        if at_ms < start_ms || at_ms >= end_ms {
            return Err("Move the playhead into the selected range.".into());
        }
        let plan = render_style::plan(
            style,
            self.dimensions(),
            start_ms,
            end_ms,
            words,
            Some(at_ms),
        )?;
        let mut command = crate::media_tools::command("ffmpeg");
        if let Some(dir) = plan.work_dir() {
            command.current_dir(dir);
        }
        let filter = format!(
            "{},scale=640:640:force_original_aspect_ratio=decrease",
            plan.filter
        );
        command
            .args(["-v", "error", "-nostdin"])
            .args(LOCAL_INPUT)
            .args(["-ss", &seconds(at_ms), "-i"])
            .arg(&self.path)
            .args([
                "-map",
                "0:V:0",
                "-frames:v",
                "1",
                "-vf",
                &filter,
                "-an",
                "-c:v",
                "png",
                "-threads",
                "1",
                "-f",
                "image2pipe",
                "pipe:1",
            ]);
        let frame = process::capture(&mut command, "ffmpeg", stop, Duration::from_secs(60), None)?;
        if frame.is_empty() {
            return Err("No rendered preview frame at that position.".into());
        }
        Ok(frame)
    }
}

#[allow(clippy::too_many_arguments)]
fn export_clip(
    source: &Path,
    destination: &Path,
    start_ms: u64,
    end_ms: u64,
    plan: render_style::RenderPlan,
    audio: AudioMode,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<Option<audio_quality::AudioReview>, String> {
    if destination
        .extension()
        .and_then(|value| value.to_str())
        .is_none_or(|value| !value.eq_ignore_ascii_case("mp4"))
    {
        return Err("Choose an .mp4 output filename.".into());
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = parent
        .canonicalize()
        .map_err(|e| format!("Cannot open output directory: {e}"))?;
    let destination = parent.join(
        destination
            .file_name()
            .ok_or("Choose an output filename.")?,
    );
    if destination.symlink_metadata().is_ok() {
        return Err("The output already exists. Choose a different filename.".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(&parent)
        .map_err(|e| format!("Cannot create temporary export: {e}"))?;
    let audio_plan = if audio == AudioMode::Normalize {
        report("Measuring source audio…".into());
        Some(audio_quality::plan_source(source, start_ms, end_ms, stop)?)
    } else {
        None
    };
    let filter = &plan.filter;
    let mut command = crate::media_tools::command("ffmpeg");
    if let Some(dir) = plan.work_dir() {
        command.current_dir(dir);
    }
    command
        .args(["-v", "error", "-nostdin", "-nostats", "-progress", "pipe:1"])
        .args(LOCAL_INPUT)
        .arg("-ss")
        .arg(seconds(start_ms))
        .arg("-i")
        .arg(source)
        .arg("-t")
        .arg(seconds(end_ms - start_ms))
        .args([
            "-map", "0:V:0", "-map", "0:a:0?", "-sn", "-dn", "-vf", filter, "-c:v", "libx264",
            "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac",
        ]);
    if let Some(audio_plan) = &audio_plan {
        if let Some(filter) = &audio_plan.filter {
            command.args(["-af", filter]);
        }
        command.args(["-ar", "48000"]);
    }
    command
        .args(["-movflags", "+faststart", "-f", "mp4", "-y"])
        .arg(temp.path());
    report("Encoding…".into());
    let started = Instant::now();
    process::capture(&mut command, "ffmpeg", stop, Duration::from_secs(3600), Some(&mut |ms| {
        let text = process::progress_text(ms, end_ms - start_ms, started.elapsed());
        report(format!("Encoding · {text}"));
    }))?;
    report("Checking video…".into());
    let rendered = probe_controlled(&source_path(temp.path())?, stop)?;
    if rendered.width != plan.width || rendered.height != plan.height {
        return Err("The export did not match the planned frame geometry (rotated/anamorphic sources need separate review).".into());
    }
    let audio_review = if let Some(audio_plan) = &audio_plan {
        report("Checking encoded audio…".into());
        let mut initial = audio_quality::measure_controlled(temp.path(), stop)?;
        initial.processing = audio_plan.processing;
        if initial.peak_over_limit() {
            let corrected = tempfile::NamedTempFile::new_in(&parent)
                .map_err(|e| format!("Prepare corrected audio export: {e}"))?;
            report("Correcting and rechecking audio…".into());
            let measured = audio_quality::correct_overshoot(
                temp.path(),
                source,
                start_ms,
                end_ms,
                corrected.path(),
                &initial,
                audio_plan,
                stop,
            )?;
            let retried = probe_controlled(&source_path(corrected.path())?, stop)?;
            if retried.width != rendered.width
                || retried.height != rendered.height
                || retried.duration_ms.abs_diff(rendered.duration_ms) > 50
            {
                return Err("Audio-only correction changed video geometry or duration; no export finalized.".into());
            }
            temp = corrected;
            Some(measured)
        } else {
            Some(initial)
        }
    } else {
        None
    };
    temp.as_file()
        .sync_all()
        .map_err(|e| format!("Cannot save export: {e}"))?;
    process::check(stop)?;
    temp.persist_noclobber(destination).map_err(|e| {
        format!(
            "Cannot finalize export without replacing a file: {}",
            e.error
        )
    })?;
    Ok(audio_review)
}

#[cfg(test)]
mod audio_tests {
    use super::*;
    #[test]
    fn nested_http_manifest_never_opens_network() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let addr = listener.local_addr().unwrap();
        for (name, content) in [
            ("hls.mp4", format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:10\n#EXTINF:10,\nhttp://{addr}/fake.ts\n#EXT-X-ENDLIST\n")),
            ("concat.mov", format!("ffconcat version 1.0\nfile 'http://{addr}/fake.mp4'\n")),
        ] {
            let path = tmp.path().join(name);
            std::fs::write(&path, content).unwrap();
            assert!(probe(&path).is_err());
            assert!(preview(&path, 0).is_err());
            assert!(matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock));
        }
    }
    #[cfg(windows)]
    #[test]
    fn network_and_device_paths_rejected_before_open() {
        for path in [
            r"\\unreachable.invalid\share\file.mp4",
            r"\\?\UNC\unreachable.invalid\share\file.mp4",
            r"\\.\PhysicalDrive0",
        ] {
            assert!(source_path(Path::new(path))
                .unwrap_err()
                .contains("not a network or device"));
        }
        let fixture = tempfile::NamedTempFile::new().unwrap();
        assert!(source_path(fixture.path()).is_ok());
    }
    fn loudness(path: &Path) -> (f64, f64) {
        let output = crate::media_tools::command("ffmpeg")
            .args(["-hide_banner", "-nostdin", "-i"])
            .arg(path)
            .args([
                "-vn",
                "-af",
                "loudnorm=I=-16:TP=-2:LRA=11:print_format=json",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        let log = String::from_utf8_lossy(&output.stderr);
        let start = log.rfind('{').unwrap();
        let end = log.rfind('}').unwrap() + 1;
        let data: serde_json::Value = serde_json::from_str(&log[start..end]).unwrap();
        (
            data["input_i"].as_str().unwrap().parse().unwrap(),
            data["input_tp"].as_str().unwrap().parse().unwrap(),
        )
    }
    #[test]
    fn explicit_normalization_render_and_original_default() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source.mp4");
        let status = crate::media_tools::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=160x90:r=25:d=4",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=0.01*sin(2*PI*1000*t):s=48000:d=4",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-threads",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(status.success());
        let src = ExportSource::open(&source).unwrap();
        let original = tmp.path().join("original.mp4");
        let normalized = tmp.path().join("normalized.mp4");
        src.export(&original, 0, 4000, false).unwrap();
        src.export_with_audio(&normalized, 0, 4000, false, AudioMode::Normalize)
            .unwrap();
        let (orig_i, _) = loudness(&original);
        let (i, tp) = loudness(&normalized);
        assert!(orig_i < -30.0);
        assert!((-18.0..=-14.0).contains(&i), "normalized LUFS {i}");
        assert!(tp <= -2.0, "encoded normalized true peak {tp}");
        assert_eq!(probe(&normalized).unwrap().width, 160);
        let measured = audio_quality::measure(&normalized).unwrap();
        assert_eq!(measured.status, audio_quality::AudioStatus::WithinTarget);
        assert_eq!(measured.true_peak_dbtp, Some(tp));
        println!("Actual test: original {orig_i:.2} LUFS normalized {i:.2} LUFS / {tp:.2} dBTP");
    }
}

#[cfg(test)]
mod render_style_tests {
    use super::*;
    use crate::render_style::{Framing, RenderStyle};
    fn rgb(path: &Path, at: &str) -> Vec<u8> {
        let result = crate::media_tools::command("ffmpeg")
            .args(["-v", "error", "-ss", at, "-i"])
            .arg(path)
            .args([
                "-frames:v",
                "1",
                "-vf",
                "scale=360:640",
                "-pix_fmt",
                "rgb24",
                "-f",
                "rawvideo",
                "-",
            ])
            .output()
            .unwrap();
        assert!(result.status.success());
        assert_eq!(result.stdout.len(), 360 * 640 * 3);
        result.stdout
    }
    fn pixel(rgb: &[u8], x: usize, y: usize) -> (u8, u8, u8) {
        let i = (y * 360 + x) * 3;
        (rgb[i], rgb[i + 1], rgb[i + 2])
    }
    fn bright_bounds(buf: &[u8]) -> Option<(usize, usize, usize, usize, usize)> {
        let mut bounds: Option<(usize, usize, usize, usize, usize)> = None;
        for (i, p) in buf.chunks_exact(3).enumerate() {
            if p[0] > 180 && p[1] > 170 && p[2] > 60 {
                let (x, y) = (i % 360, i / 360);
                bounds = Some(match bounds {
                    None => (x, y, x, y, 1),
                    Some((l, t, r, b, n)) => (l.min(x), t.min(y), r.max(x), b.max(y), n + 1),
                });
            }
        }
        bounds
    }
    #[test]
    fn only_quarter_turn_display_matrices_swap_axes() {
        use serde_json::json;
        assert!(!swaps_axes(&json!({})));
        for degrees in [-270, -180, -90, 0, 45, 90, 180, 270] {
            let stream = json!({"side_data_list": [
                {"side_data_type": "Other", "rotation": 90},
                {"side_data_type": "Display Matrix", "rotation": degrees},
            ]});
            assert_eq!(swaps_axes(&stream), matches!(degrees, -270 | -90 | 90 | 270));
        }
    }

    #[test]
    fn rotated_trim_preserves_source_and_both_stacked_subjects() {
        let tmp = tempfile::tempdir().unwrap();
        let coded = tmp.path().join("coded.mp4");
        let rotated = tmp.path().join("portrait.mp4");
        // Outside the trim is green. In display orientation blue is above red.
        let encode = crate::media_tools::command("ffmpeg")
            .args([
                "-v", "error", "-nostdin", "-f", "lavfi", "-i", "color=red:s=320x180:r=10:d=2",
                "-vf", "drawbox=x=160:y=0:w=160:h=180:color=blue:t=fill,drawbox=color=lime:t=fill:enable='lt(t,0.5)+gte(t,1.5)'",
                "-threads", "1", "-c:v", "libx264", "-pix_fmt", "yuv420p",
            ])
            .arg(&coded)
            .output()
            .unwrap();
        assert!(encode.status.success(), "{}", String::from_utf8_lossy(&encode.stderr));
        let mut remux = crate::media_tools::command("ffmpeg")
            .args(["-v", "error", "-nostdin", "-display_rotation:v:0", "90", "-i"])
            .arg(&coded)
            .args(["-c", "copy"])
            .arg(&rotated)
            .output()
            .unwrap();
        if !remux.status.success() && String::from_utf8_lossy(&remux.stderr).contains("display_rotation") {
            // Older FFmpeg builds set the matrix through the rotate tag.
            remux = crate::media_tools::command("ffmpeg")
                .args(["-v", "error", "-nostdin", "-i"])
                .arg(&coded)
                .args(["-c", "copy", "-metadata:s:v:0", "rotate=90"])
                .arg(&rotated)
                .output()
                .unwrap();
        }
        assert!(remux.status.success(), "{}", String::from_utf8_lossy(&remux.stderr));

        let source = ExportSource::open(&rotated).unwrap();
        let words = [Word {
            text: "Edit".into(), start_ms: 800, end_ms: 1100, confidence: None,
        }];
        let stack = RenderStyle {
            framing: Framing::StackedTwoGuest,
            focus_x: 0, focus_y: 0, bottom_x: 100, bottom_y: 100,
            stack_zoom: 62, burn_captions: true,
        };
        let subjects = |frame: &[u8]| {
            let top = pixel(frame, 180, 144);
            let bottom = pixel(frame, 180, 496);
            assert!(top.2 > 200 && bottom.0 > 200, "top {top:?}, bottom {bottom:?}");
        };
        let preview = tmp.path().join("preview.png");
        let still = source.preview_styled(500, 1500, 900, stack, &words).unwrap();
        std::fs::write(&preview, still).unwrap();
        subjects(&rgb(&preview, "0"));

        for (name, framing, dims) in [
            ("stack.mp4", Framing::StackedTwoGuest, (720, 1280)),
            ("source.mp4", Framing::Source, (180, 320)),
        ] {
            let path = tmp.path().join(name);
            let style = RenderStyle { framing, ..stack };
            source
                .export_styled(&path, 500, 1500, style, &words, AudioMode::Original)
                .unwrap();
            let info = probe(&path).unwrap();
            assert_eq!((info.width, info.height), dims);
            assert_eq!(info.duration_ms, 1000);
            for (at, caption) in [("0", false), ("0.4", true), ("0.9", false)] {
                let frame = rgb(&path, at);
                subjects(&frame);
                assert_eq!(bright_bounds(&frame).is_some(), caption, "{name} at {at}");
            }
        }
    }

    #[test]
    fn actual_burned_caption_crop_preview_and_render_match() {
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("synthetic.mp4");
        let status = crate::media_tools::command("ffmpeg")
            .args([
                "-hide_banner",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=640x360:r=25:d=2",
                "-vf",
                "drawbox=x=320:y=0:w=320:h=360:color=blue:t=fill",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-threads",
                "1",
            ])
            .arg(&input)
            .status()
            .unwrap();
        assert!(status.success());
        let source = ExportSource::open(&input).unwrap();
        let words = vec![
            Word {
                text: "Edited".into(),
                start_ms: 300,
                end_ms: 700,
                confidence: None,
            },
            Word {
                text: "caption".into(),
                start_ms: 700,
                end_ms: 1100,
                confidence: Some(0.9),
            },
        ];
        let style = RenderStyle {
            framing: Framing::VerticalCrop,
            focus_x: 0,
            focus_y: 50,
            burn_captions: true,
            ..Default::default()
        };
        let output = tmp.path().join("crop-left.mp4");
        source
            .export_styled(&output, 0, 1800, style, &words, AudioMode::Original)
            .unwrap();
        let p = tmp.path().join("preview.png");
        std::fs::write(
            &p,
            source.preview_styled(0, 1800, 440, style, &words).unwrap(),
        )
        .unwrap();
        let a = rgb(&p, "0");
        let b = rgb(&output, "0.44");
        let (ar, ag, ab) = pixel(&a, 180, 150);
        let (br, bg, bb) = pixel(&b, 180, 150);
        assert!(ar > 180 && ag < 80 && ab < 80 && br > 180 && bg < 80 && bb < 80);
        let pa = bright_bounds(&a).expect("preview caption visible");
        let pb = bright_bounds(&b).expect("render caption visible");
        for (l, t, r, b, n) in [pa, pb] {
            assert!(
                l >= 20 && r <= 340 && t >= 350 && b <= 590 && n > 15,
                "caption bounds {l} {t} {r} {b} {n}"
            );
        }
        assert!(
            pa.0.abs_diff(pb.0) <= 5
                && pa.1.abs_diff(pb.1) <= 5
                && pa.2.abs_diff(pb.2) <= 5
                && pa.3.abs_diff(pb.3) <= 5
        );
        assert!(bright_bounds(&rgb(&output, "0.12")).is_none());
        assert!(bright_bounds(&rgb(&output, "1.40")).is_none());
        let right = RenderStyle {
            focus_x: 100,
            ..style
        };
        let p2 = tmp.path().join("right.png");
        std::fs::write(
            &p2,
            source.preview_styled(0, 1800, 440, right, &words).unwrap(),
        )
        .unwrap();
        let (r, g, b) = pixel(&rgb(&p2, "0"), 180, 150);
        assert!(r < 80 && g < 80 && b > 180);
        let fit = RenderStyle {
            framing: Framing::VerticalFit,
            ..style
        };
        let p3 = tmp.path().join("fit.png");
        std::fs::write(
            &p3,
            source.preview_styled(0, 1800, 440, fit, &words).unwrap(),
        )
        .unwrap();
        let f = rgb(&p3, "0");
        let (r, _, _) = pixel(&f, 60, 320);
        let (_, _, b) = pixel(&f, 300, 320);
        assert!(r > 180 && b > 180); // both halves preserved, not a hidden crop
        // The same synthetic left/red and right/blue source should occupy the
        // top and bottom panels, with centered captions only in the band.
        let stack = RenderStyle {
            framing: Framing::StackedTwoGuest,
            focus_x: 0, focus_y: 0, bottom_x: 100, bottom_y: 100,
            stack_zoom: 55, burn_captions: true,
        };
        let stacked = tmp.path().join("stacked.mp4");
        source.export_styled(&stacked, 0, 1800, stack, &words, AudioMode::Original).unwrap();
        let stacked_preview=tmp.path().join("stacked-preview.png");
        std::fs::write(&stacked_preview,source.preview_styled(0,1800,440,stack,&words).unwrap()).unwrap();
        let sa=rgb(&stacked_preview,"0"); let sb=rgb(&stacked,"0.44");
        for frame in [&sa,&sb] {
            let (r,g,b)=pixel(frame,180,120); assert!(r>180 && g<80 && b<80);
            let (r,g,b)=pixel(frame,180,500); assert!(r<80 && g<80 && b>180);
            let (r,g,b)=pixel(frame,15,320); assert!(r<25 && g<25 && b<25);
            let (l,t,r,b,n)=bright_bounds(frame).expect("middle band caption visible");
            assert!(l>=20 && r<=340 && t>=288 && b<=351 && n>15,"caption outside middle band: {l} {t} {r} {b}");
        }
        println!(
            "Style proof: chosen crop preview bounds {:?}, encoded bounds {:?}",
            pa, pb
        );
    }
}
