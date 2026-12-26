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
    lossless_video: bool,
}

pub(crate) fn source_path(path: &Path) -> Result<std::path::PathBuf, String> {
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
    let mut command = Command::new("ffprobe");
    command
        .args(["-v", "error"])
        .args(LOCAL_INPUT)
        .args([
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=width,height,duration,pix_fmt,field_order,color_transfer:stream_side_data=rotation:format=duration",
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
    let width = dimension("width")?;
    let height = dimension("height")?;
    let lossless_video = stream["pix_fmt"] == "yuv420p"
        && stream["field_order"] == "progressive"
        && !matches!(
            stream["color_transfer"].as_str(),
            Some("smpte2084" | "arib-std-b67")
        )
        && stream["side_data_list"].as_array().is_none_or(|entries| {
            entries
                .iter()
                .all(|entry| entry["rotation"].as_i64() == Some(0))
        })
        && width % 2 == 0
        && height % 2 == 0;
    Ok(Source {
        duration_ms: (duration * 1000.0).floor() as u64,
        width,
        height,
        lossless_video,
    })
}

fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}

pub fn preview(path: &Path, at_ms: u64) -> Result<Vec<u8>, String> {
    let path = source_path(path)?;
    let mut command = Command::new("ffmpeg");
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

/// Audition a selected local range in the optional FFplay player.
pub fn play_range(path: &Path, start_ms: u64, end_ms: u64) -> Result<(), String> {
    let source = ExportSource::open(path)?;
    source.check_range(start_ms, end_ms)?;
    let status = Command::new("ffplay")
        .args([
            "-v",
            "error",
            "-autoexit",
            "-window_title",
            "ClipCaptionAI range preview",
        ])
        .args(LOCAL_INPUT)
        .args([
            "-ss",
            &seconds(start_ms),
            "-t",
            &seconds(end_ms - start_ms),
            "-i",
        ])
        .arg(&source.path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| {
            format!("Cannot open range playback: {error}. Install FFplay or use frame preview.")
        })?;
    if !status.success() {
        return Err(
            "FFplay could not play this range. Check that playback is supported on this system."
                .into(),
        );
    }
    Ok(())
}

pub fn export(path: &Path, destination: &Path, start_ms: u64, end_ms: u64) -> Result<(), String> {
    ExportSource::open(path)?.export(destination, start_ms, end_ms, true)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportProfile {
    #[default]
    Vertical,
    SourceQuality,
    LosslessVideo,
}

pub fn export_with_profile(
    path: &Path,
    destination: &Path,
    start_ms: u64,
    end_ms: u64,
    profile: ExportProfile,
) -> Result<(), String> {
    ExportSource::open(path)?.export_with_profile(destination, start_ms, end_ms, profile)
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
        let profile = if vertical {
            ExportProfile::Vertical
        } else {
            ExportProfile::SourceQuality
        };
        self.export_with_profile(destination, start_ms, end_ms, profile)
    }

    pub fn check_profile(&self, profile: ExportProfile) -> Result<(), String> {
        if profile == ExportProfile::LosslessVideo && !self.metadata.lossless_video {
            return Err("Lossless video requires even-sized, progressive, unrotated 8-bit YUV 4:2:0 SDR footage. Choose Source quality for a compatible encode.".into());
        }
        Ok(())
    }

    pub fn export_with_profile(
        &self,
        destination: &Path,
        start_ms: u64,
        end_ms: u64,
        profile: ExportProfile,
    ) -> Result<(), String> {
        self.check_range(start_ms, end_ms)?;
        self.check_profile(profile)?;
        export_clip(&self.path, destination, start_ms, end_ms, profile)
    }
}

fn export_clip(
    source: &Path,
    destination: &Path,
    start_ms: u64,
    end_ms: u64,
    profile: ExportProfile,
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
    let (filter, preset, crf, audio_bitrate) = match profile {
        ExportProfile::Vertical => (
            Some("scale=720:1280:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=720:1280:(ow-iw)/2:(oh-ih)/2,setsar=1"),
            "veryfast", "23", "128k",
        ),
        ExportProfile::SourceQuality => (
            Some("pad=ceil(iw/2)*2:ceil(ih/2)*2"), "medium", "16", "256k",
        ),
        ExportProfile::LosslessVideo => (None, "medium", "0", "256k"),
    };
    let mut command = Command::new("ffmpeg");
    command
        .args(["-v", "error", "-nostdin"])
        .args(LOCAL_INPUT)
        .arg("-ss")
        .arg(seconds(start_ms))
        .arg("-i")
        .arg(source)
        .arg("-t")
        .arg(seconds(end_ms - start_ms))
        .args(["-map", "0:V:0", "-map", "0:a:0?", "-sn", "-dn"]);
    if let Some(filter) = filter {
        command.args(["-vf", filter]);
    }
    if profile == ExportProfile::LosslessVideo {
        command.args(["-fps_mode", "passthrough"]);
    }
    command
        .args([
            "-c:v",
            "libx264",
            "-preset",
            preset,
            "-crf",
            crf,
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            audio_bitrate,
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
            "-y",
        ])
        .arg(temp.path());
    run(command, "ffmpeg")?;
    let rendered = probe(temp.path())?;
    if profile == ExportProfile::Vertical && (rendered.width != 720 || rendered.height != 1280) {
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
