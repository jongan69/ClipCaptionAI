use std::{
    path::Path,
    process::{Command, Output, Stdio},
};

pub(crate) const LOCAL_INPUT: [&str; 4] = [
    "-protocol_whitelist",
    "file",
    "-format_whitelist",
    "mov,matroska,webm",
];

#[derive(Debug, Clone)]
pub struct Source {
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
}

fn source_path(path: &Path) -> Result<std::path::PathBuf, String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("Cannot open source: {e}"))?;
    if !path.is_file() {
        return Err("Choose a local media file.".into());
    }
    Ok(path)
}

fn run(mut command: Command, program: &str) -> Result<Output, String> {
    let result = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Cannot start {program}: {e}"))?;
    if !result.status.success() {
        let detail = String::from_utf8_lossy(&result.stderr);
        let detail: String = detail.chars().take(800).collect();
        return Err(format!("{program} failed: {}", detail.trim()));
    }
    Ok(result)
}

pub fn probe(path: &Path) -> Result<Source, String> {
    probe_file(&source_path(path)?)
}

fn probe_file(path: &Path) -> Result<Source, String> {
    let mut command = crate::media_tools::command("ffprobe");
    command
        .args(["-v", "error"])
        .args(LOCAL_INPUT)
        .args([
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=width,height,duration:format=duration",
            "-of",
            "json",
            "-i",
        ])
        .arg(path);
    let result = run(command, "ffprobe")?;
    let metadata: serde_json::Value = serde_json::from_slice(&result.stdout)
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
    Ok(Source {
        duration_ms: (duration * 1000.0).floor() as u64,
        width: dimension("width")?,
        height: dimension("height")?,
    })
}

fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

pub fn preview(path: &Path, at_ms: u64) -> Result<Vec<u8>, String> {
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
    let result = run(command, "ffmpeg")?;
    if result.stdout.is_empty() {
        return Err("No video frame at that position.".into());
    }
    Ok(result.stdout)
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
        let path = source_path(path)?;
        let metadata = probe_file(&path)?;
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
        export_clip(&self.path, destination, start_ms, end_ms, vertical, audio)
    }
}

fn export_clip(
    source: &Path,
    destination: &Path,
    start_ms: u64,
    end_ms: u64,
    vertical: bool,
    audio: AudioMode,
) -> Result<(), String> {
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
    let temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Cannot create temporary export: {e}"))?;
    let filter = if vertical {
        "scale=720:1280:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=720:1280:(ow-iw)/2:(oh-ih)/2,setsar=1"
    } else {
        "pad=ceil(iw/2)*2:ceil(ih/2)*2"
    };
    let mut command = crate::media_tools::command("ffmpeg");
    command
        .args(["-v", "error", "-nostdin"])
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
    if audio == AudioMode::Normalize {
        command.args(["-af", "loudnorm=I=-16:TP=-2:LRA=11", "-ar", "48000"]);
    }
    command
        .args(["-movflags", "+faststart", "-f", "mp4", "-y"])
        .arg(temp.path());
    run(command, "ffmpeg")?;
    let rendered = probe(temp.path())?;
    if vertical && (rendered.width != 720 || rendered.height != 1280) {
        return Err("The export did not contain the expected vertical video.".into());
    }
    temp.as_file()
        .sync_all()
        .map_err(|e| format!("Cannot save export: {e}"))?;
    temp.persist_noclobber(destination).map_err(|e| {
        format!(
            "Cannot finalize export without replacing a file: {}",
            e.error
        )
    })?;
    Ok(())
}

#[cfg(test)]
mod audio_tests {
    use super::*;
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
        assert!(tp <= -0.9, "normalized true peak {tp}");
        assert_eq!(probe(&normalized).unwrap().width, 160);
        println!("Actual test: original {orig_i:.2} LUFS normalized {i:.2} LUFS / {tp:.2} dBTP");
    }
}
