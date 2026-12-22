use std::{
    path::Path,
    process::{Command, Output, Stdio},
};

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
    let path = source_path(path)?;
    let mut command = Command::new("ffprobe");
    command
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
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
    let mut command = Command::new("ffmpeg");
    command
        .args([
            "-v",
            "error",
            "-nostdin",
            "-protocol_whitelist",
            "file",
            "-ss",
        ])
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
    export_select(path, destination, start_ms, end_ms, true)
}

pub fn export_select(
    path: &Path,
    destination: &Path,
    start_ms: u64,
    end_ms: u64,
    vertical: bool,
) -> Result<(), String> {
    let source = source_path(path)?;
    let duration = probe(&source)?.duration_ms;
    if start_ms >= end_ms || end_ms > duration || end_ms - start_ms > 180_000 {
        return Err("Choose an ordered clip within the source, up to three minutes.".into());
    }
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
    let mut command = Command::new("ffmpeg");
    command
        .args([
            "-v",
            "error",
            "-nostdin",
            "-protocol_whitelist",
            "file",
            "-ss",
        ])
        .arg(seconds(start_ms))
        .arg("-i")
        .arg(source)
        .arg("-t")
        .arg(seconds(end_ms - start_ms))
        .args([
            "-map",
            "0:V:0",
            "-map",
            "0:a:0?",
            "-sn",
            "-dn",
            "-vf",
            filter,
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
            "-y",
        ])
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
