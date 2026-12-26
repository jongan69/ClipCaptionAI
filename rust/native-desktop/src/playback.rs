//! Bounded private selection preview via local FFmpeg and FFplay.
//! The player owns its real A/V clock; this is not a fake embedded playhead.
use crate::{
    analysis, media,
    project::{Project, MAX_CLIP_MS},
};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackRange {
    pub start_ms: u64,
    pub end_ms: u64,
    pub position_ms: u64,
}
impl PlaybackRange {
    pub fn new(
        start_ms: u64,
        end_ms: u64,
        position_ms: u64,
        duration_ms: u64,
    ) -> Result<Self, String> {
        if start_ms >= end_ms || end_ms > duration_ms || end_ms - start_ms > MAX_CLIP_MS {
            return Err("Choose a source range of up to three minutes.".into());
        }
        if position_ms < start_ms || position_ms >= end_ms {
            return Err("Choose a playhead inside the selected range.".into());
        }
        Ok(Self {
            start_ms,
            end_ms,
            position_ms,
        })
    }
    fn offset(self) -> u64 {
        self.position_ms - self.start_ms
    }
}
fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}
fn stopped(stop: &AtomicBool) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        Err("Playback cancelled.".into())
    } else {
        Ok(())
    }
}
struct Preview {
    _temp: tempfile::TempDir,
    path: PathBuf,
}
fn prepare(project: &Project, range: PlaybackRange, stop: &AtomicBool) -> Result<Preview, String> {
    stopped(stop)?;
    if !analysis::is_local_path(&project.source) {
        return Err("Playback requires a local source file.".into());
    }
    let source = media::source_path(&project.source)?;
    if !analysis::is_local_path(&source) {
        return Err("Playback requires a local source.".into());
    }
    project.verify_preview_source()?;
    let info = media::probe(&source)?;
    PlaybackRange::new(
        range.start_ms,
        range.end_ms,
        range.position_ms,
        info.duration_ms,
    )?;
    let temp = tempfile::tempdir().map_err(|e| format!("Create private playback preview: {e}"))?;
    let path = temp.path().join("selection.mp4");
    render_proxy(&source, range, &path, stop)?;
    project.verify_preview_source()?;
    Ok(Preview { _temp: temp, path })
}

pub(crate) fn render_proxy(
    source: &Path,
    range: PlaybackRange,
    path: &Path,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut ffmpeg = crate::media_tools::command("ffmpeg");
    ffmpeg
        .args(["-hide_banner", "-v", "error", "-nostdin", "-n"])
        .args(media::LOCAL_INPUT)
        .args(["-ss", &seconds(range.start_ms), "-i"])
        .arg(source)
        .args([
            "-t",
            &seconds(range.end_ms - range.start_ms),
            "-map",
            "0:V:0",
            "-map",
            "0:a:0?",
            "-sn",
            "-dn",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-vf",
            "scale=640:640:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "24",
            "-threads",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-movflags",
            "+faststart",
        ])
        .arg(path);
    analysis::bounded_capture(&mut ffmpeg, Duration::from_secs(300), stop)?;
    stopped(stop)?;
    let preview = media::probe(path)?;
    // Allow the bounded container's final frame/codec rounding, never a
    // substantive overshoot that would permit scrubbing outside the select.
    let expected = range.end_ms - range.start_ms;
    if preview.duration_ms.abs_diff(expected) > 150 || preview.width > 640 || preview.height > 640 {
        return Err("Private preview did not match the requested range.".into());
    }
    let (metadata, _) = analysis::bounded_capture(
        crate::media_tools::command("ffprobe")
            .args(["-v", "error"])
            .args(media::LOCAL_INPUT)
            .args([
                "-show_entries",
                "format=duration:stream=codec_type,start_time,duration",
                "-of",
                "json",
                "-i",
            ])
            .arg(path),
        Duration::from_secs(15),
        stop,
    )?;
    let metadata: serde_json::Value =
        serde_json::from_slice(&metadata).map_err(|e| e.to_string())?;
    let parse = |value: &serde_json::Value| {
        value
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let seconds_expected = expected as f64 / 1000.0;
    if !parse(&metadata["format"]["duration"]).is_some_and(|d| (d - seconds_expected).abs() <= 0.15)
    {
        return Err("Private preview container duration does not match range.".into());
    }
    let streams = metadata["streams"]
        .as_array()
        .ok_or("Missing private playback streams.")?;
    let mut video = 0;
    let mut audio = 0;
    for stream in streams {
        match stream["codec_type"].as_str() {
            Some("video") => video += 1,
            Some("audio") => audio += 1,
            _ => return Err("Unexpected private playback stream.".into()),
        }
        let start = parse(&stream["start_time"]).ok_or("Missing playback stream start.")?;
        let duration = parse(&stream["duration"]).ok_or("Missing playback stream duration.")?;
        if start < -0.15 || duration <= 0.0 || start + duration > seconds_expected + 0.15 {
            return Err("Private playback stream exceeds the selected range.".into());
        }
    }
    if video != 1 || audio > 1 {
        return Err("Unexpected private playback track count.".into());
    }
    Ok(())
}
fn command(path: &Path, range: PlaybackRange) -> Command {
    let mut command = crate::media_tools::command("ffplay");
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-autoexit",
            "-sync",
            "audio",
            "-seek_interval",
            "1",
            "-window_title",
            "ClipCaptionAI - selected range (Space pause, arrows seek, Esc close)",
            "-ss",
            &seconds(range.offset()),
        ])
        .args(media::LOCAL_INPUT)
        .arg("-i")
        .arg(path);
    command
}
/// User-initiated playback in a separate local player window. Space pauses,
/// arrows and mouse seek within the ephemeral excerpt, Escape closes it.
/// The parent app can cancel the child and clean the excerpt at any time.
pub fn play(project: &Project, range: PlaybackRange, stop: &AtomicBool) -> Result<(), String> {
    // Detect missing FFplay before doing any preview work.
    analysis::bounded_capture(
        crate::media_tools::command("ffplay").arg("-version"),
        Duration::from_secs(10),
        stop,
    )
    .map_err(|e| format!("Local FFplay required (install matching FFmpeg suite): {e}"))?;
    let preview = prepare(project, range, stop)?;
    stopped(stop)?;
    analysis::bounded_capture(
        &mut command(&preview.path, range),
        Duration::from_secs(1800),
        stop,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;
    #[test]
    fn range_and_position_are_bounded() {
        assert!(PlaybackRange::new(100, 200, 200, 500).is_err());
        assert!(PlaybackRange::new(100, 200, 99, 500).is_err());
        assert!(PlaybackRange::new(0, 501, 0, 500).is_err());
        assert!(PlaybackRange::new(10, 10, 10, 100).is_err());
        assert_eq!(PlaybackRange::new(100, 200, 150, 500).unwrap().offset(), 50);
    }
    #[test]
    fn actual_bounded_excerpt_video_audio_and_dummy_player() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("fixture.mp4");
        let status = crate::media_tools::command("ffmpeg")
            .args([
                "-hide_banner",
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=160x90:r=25:d=4",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=if(between(t\\,1.5\\,1.7)\\,0.2*sin(2*PI*1000*t)\\,0):s=48000:d=4",
                "-vf",
                "drawbox=color=white:t=fill:enable='between(t,1.5,1.7)'",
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
            .stdin(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        let project = Project::new(&source, Vec::new()).unwrap();
        let stop = AtomicBool::new(false);
        let range = PlaybackRange::new(1000, 2500, 1000, 4000).unwrap();
        let preview = prepare(&project, range, &stop).unwrap();
        let path = preview.path.clone();
        let probes = crate::media_tools::command("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,start_time,duration",
                "-of",
                "json",
            ])
            .arg(&path)
            .output()
            .unwrap();
        assert!(probes.status.success());
        let json: serde_json::Value = serde_json::from_slice(&probes.stdout).unwrap();
        let streams = json["streams"].as_array().unwrap();
        assert_eq!(streams.len(), 2);
        for stream in streams {
            let start = stream["start_time"]
                .as_str()
                .unwrap()
                .parse::<f64>()
                .unwrap();
            let length = stream["duration"].as_str().unwrap().parse::<f64>().unwrap();
            assert!(start.abs() < 0.05);
            assert!((length - 1.5).abs() < 0.10);
        }
        // Decode the actual clipped audio pulse and video flash, independently.
        let decoded = crate::media_tools::command("ffmpeg")
            .args(["-hide_banner", "-v", "info", "-i"])
            .arg(&path)
            .args([
                "-vf",
                "signalstats,metadata=print:key=lavfi.signalstats.YAVG",
                "-af",
                "silencedetect=n=-35dB:d=0.05",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        let log = String::from_utf8_lossy(&decoded.stderr);
        let mut current_pts = None;
        let mut flash = None;
        let mut audio = None;
        for l in log.lines() {
            if let Some((_, suffix)) = l.split_once("pts_time:") {
                current_pts = suffix
                    .split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<f64>().ok());
            }
            if let Some((_, avg)) = l.split_once("lavfi.signalstats.YAVG=") {
                if avg.trim().parse::<f64>().is_ok_and(|v| v > 150.0) && flash.is_none() {
                    flash = current_pts;
                }
            }
            if let Some((_, value)) = l.split_once("silence_end: ") {
                if audio.is_none() {
                    audio = value
                        .split_whitespace()
                        .next()
                        .and_then(|x| x.parse::<f64>().ok());
                }
            }
        }
        let (flash, audio) = (flash.unwrap(), audio.unwrap());
        assert!((flash - 0.5).abs() < 0.065, "flash {flash}");
        assert!((audio - 0.5).abs() < 0.065, "audio {audio}");
        assert!((flash - audio).abs() < 0.065);
        println!(
            "Actual excerpt pulse: video {:.3}s, audio {:.3}s, difference {:.3}s",
            flash,
            audio,
            (flash - audio).abs()
        );
        let mut player = command(&path, range);
        player
            .env("SDL_VIDEODRIVER", "dummy")
            .env("SDL_AUDIODRIVER", "dummy");
        analysis::bounded_capture(&mut player, Duration::from_secs(15), &stop).unwrap();
        // Stop a second actual local player during playback. The shared bounded
        // child runner kills and reaps the child before returning.
        let cancel = AtomicBool::new(false);
        let offset_range = PlaybackRange::new(1000, 2500, 1250, 4000).unwrap();
        let mut child = command(&path, offset_range);
        child
            .env("SDL_VIDEODRIVER", "dummy")
            .env("SDL_AUDIODRIVER", "dummy");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(250));
                cancel.store(true, Ordering::Relaxed);
            });
            assert!(
                analysis::bounded_capture(&mut child, Duration::from_secs(15), &cancel).is_err()
            );
        });
        drop(preview);
        assert!(!path.exists());
        project.verify_source().unwrap();
        stop.store(true, Ordering::Relaxed);
        assert!(prepare(&project, range, &stop).is_err());
    }
}
