use crate::project::{Select, MAX_SELECTS};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use crate::media::process::{capture, check};

const MAX_FRAMES: usize = 1_000_000;

pub fn export(source: &Path, output: &Path, selects: &[Select]) -> Result<(), String> {
    export_controlled(source, output, selects, &AtomicBool::new(false), &mut |_| {})
}

pub(crate) fn export_controlled(
    source: &Path,
    output: &Path,
    selects: &[Select],
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    check(stop)?;
    if selects.is_empty() || selects.len() > MAX_SELECTS {
        return Err(format!(
            "Choose between 1 and {MAX_SELECTS} selects for the timeline."
        ));
    }
    if !output
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("otio"))
    {
        return Err("Choose an .otio filename.".into());
    }

    let source = crate::media::source_path(source)?;
    if !source.is_file() {
        return Err("Choose a local recording.".into());
    }
    let file_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Use a UTF-8 source filename.")?;
    let locator = file_url(&source)?;
    report("Checking source frame timestamps…".into());
    let timing = timing(&source, stop)?;
    let clips = selects.iter().enumerate().map(|(index, select)| {
        report(format!("Preparing timeline clip {} of {}", index + 1, selects.len()));
        check(stop)?;
        let start = timing.frame(select.start_ms)?;
        let end = timing.frame(select.end_ms)?;
        if start >= end || end > timing.frames {
            return Err("Choose a nonempty frame range within the recording.".into());
        }
        Ok(json!({
            "OTIO_SCHEMA":"Clip.2", "metadata":{"clipcaptionai":{"role":select.role.to_string()}}, "name":select.label,
            "source_range":time_range(start, end - start, timing.rate),
            "effects":[], "markers":[], "enabled":true,
            "active_media_reference_key":"DEFAULT_MEDIA",
            "media_references": {"DEFAULT_MEDIA": {
                "OTIO_SCHEMA":"ExternalReference.1", "metadata":{}, "name":file_name,
                "target_url":locator, "available_range":time_range(0, timing.frames, timing.rate),
                "available_image_bounds":null
            }}
        }))
    }).collect::<Result<Vec<Value>,String>>()?;
    let tracks = if timing.audio {
        vec![track("Video", &clips), track("Audio", &clips)]
    } else {
        vec![track("Video", &clips)]
    };
    let timeline = json!({
        "OTIO_SCHEMA":"Timeline.1", "metadata":{}, "name":"ClipCaptionAI selects",
        "global_start_time":rational_time(0,timing.rate),
        "tracks":{"OTIO_SCHEMA":"Stack.1", "metadata":{}, "name":"Tracks",
                  "source_range":null, "effects":[], "markers":[], "enabled":true, "children":tracks}
    });

    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| format!("Prepare timeline: {error}"))?;
    serde_json::to_writer_pretty(&mut file, &timeline)
        .map_err(|error| format!("Write timeline: {error}"))?;
    file.write_all(b"\n")
        .and_then(|()| file.as_file().sync_all())
        .map_err(|error| format!("Save timeline: {error}"))?;
    check(stop)?;
    file.persist_noclobber(output)
        .map_err(|error| format!("Save new timeline: {error}"))?;
    Ok(())
}

fn track(kind: &str, clips: &[Value]) -> Value {
    json!({"OTIO_SCHEMA":"Track.1","metadata":{},"name":kind,"kind":kind,
           "source_range":null,"effects":[],"markers":[],"enabled":true,"children":clips})
}

fn time_range(start: u64, length: u64, rate: f64) -> Value {
    json!({"OTIO_SCHEMA":"TimeRange.1","start_time":rational_time(start,rate),"duration":rational_time(length,rate)})
}

fn rational_time(value: u64, rate: f64) -> Value {
    json!({"OTIO_SCHEMA":"RationalTime.1","value":value,"rate":rate})
}

struct Timing {
    rate: f64,
    frames: u64,
    audio: bool,
}

impl Timing {
    fn frame(&self, milliseconds: u64) -> Result<u64, String> {
        let exact = milliseconds as f64 * self.rate / 1000.0;
        let frame = exact.round();
        // The input controls use milliseconds, which cannot represent every frame exactly.
        if (exact - frame).abs() > self.rate * 0.000_5 + 1.0e-9 {
            return Err(format!(
                "Choose a cut aligned to a source frame near {milliseconds} ms."
            ));
        }
        Ok(frame as u64)
    }
}

fn probe(source: &Path, options: &[&str], stop: &AtomicBool) -> Result<Value, String> {
    let mut probe = crate::media_tools::command("ffprobe");
    probe
        .args(["-v", "error", "-of", "json"])
        .args(crate::media::LOCAL_INPUT)
        .args(options)
        .arg("-i")
        .arg(source);
    let result = capture(&mut probe, "ffprobe", stop, Duration::from_secs(1800), None)?;
    serde_json::from_slice(&result)
        .map_err(|_| "FFprobe returned invalid timing data.".into())
}

fn timing(source: &Path, stop: &AtomicBool) -> Result<Timing, String> {
    let input = probe(source, &[
        "-show_entries",
        "stream=codec_type,r_frame_rate,avg_frame_rate,time_base,start_pts,duration_ts:stream_tags=timecode:format_tags=timecode",
    ], stop)?;
    let streams = input["streams"]
        .as_array()
        .ok_or("FFprobe returned no streams.")?;
    let video = streams
        .iter()
        .filter(|stream| stream["codec_type"] == "video")
        .collect::<Vec<_>>();
    let audio = streams
        .iter()
        .filter(|stream| stream["codec_type"] == "audio")
        .collect::<Vec<_>>();
    if video.len() != 1
        || audio.len() > 1
        || video[0]["start_pts"].as_i64() != Some(0)
        || audio
            .first()
            .is_some_and(|stream| stream["start_pts"].as_i64() != Some(0))
        || !input["format"]["tags"]["timecode"].is_null()
        || streams
            .iter()
            .any(|stream| !stream["tags"]["timecode"].is_null())
    {
        return Err("Timeline export supports zero-based sources without embedded timecode, with one video and at most one audio stream.".into());
    }
    let video = video[0];
    let rate = fraction(&video["r_frame_rate"])
        .filter(|rate| (1.0..=120.0).contains(rate))
        .ok_or("The source frame rate is unavailable or unsupported.")?;
    if fraction(&video["avg_frame_rate"]).is_none_or(|average| (average - rate).abs() > 1.0e-9) {
        return Err("Timeline export requires constant frame rate footage.".into());
    }
    let time_base = fraction(&video["time_base"]).ok_or("Source time base is unavailable.")?;
    let interval = format!("%+#{}", MAX_FRAMES + 1);
    let packets = probe(
        source,
        &[
            "-select_streams",
            "v:0",
            "-read_intervals",
            &interval,
            "-show_entries",
            "packet=pts",
        ],
        stop,
    )?;
    check(stop)?;
    let mut stamps = packets["packets"]
        .as_array()
        .ok_or("FFprobe returned no frame timestamps.")?
        .iter()
        .map(|packet| {
            packet["pts"]
                .as_i64()
                .ok_or("A source frame has no timestamp.")
        })
        .collect::<Result<Vec<_>, _>>()?;
    if stamps.is_empty() || stamps.len() > MAX_FRAMES {
        return Err("Timeline export supports recordings with up to one million frames.".into());
    }
    stamps.sort_unstable();
    let matches_frame =
        |index: usize, pts: i64| (pts as f64 - (index as f64 / rate / time_base)).abs() <= 0.51;
    if rate * time_base >= 1.0
        || stamps
            .iter()
            .enumerate()
            .any(|(index, &pts)| !matches_frame(index, pts))
        || video["duration_ts"]
            .as_i64()
            .is_none_or(|duration| !matches_frame(stamps.len(), duration))
    {
        return Err("The source frame timestamps are irregular or incomplete. Export a constant-frame-rate copy before creating a timeline.".into());
    }
    if let Some(audio) = audio.first() {
        let audio_time_base =
            fraction(&audio["time_base"]).ok_or("Audio time base is unavailable.")?;
        let audio_duration = audio["duration_ts"]
            .as_u64()
            .ok_or("Audio duration is unavailable.")?;
        if (audio_duration as f64 + 1.0) * audio_time_base < stamps.len() as f64 / rate {
            return Err("The audio stream ends before the video. Export an aligned copy before creating a timeline.".into());
        }
    }
    Ok(Timing {
        rate,
        frames: stamps.len() as u64,
        audio: !audio.is_empty(),
    })
}

fn fraction(value: &Value) -> Option<f64> {
    let (numerator, denominator) = value.as_str()?.split_once('/')?;
    let numerator = numerator.parse::<u32>().ok()?;
    let denominator = denominator.parse::<u32>().ok()?;
    (numerator > 0 && denominator > 0).then_some(f64::from(numerator) / f64::from(denominator))
}

fn file_url(path: &Path) -> Result<String, String> {
    use std::fmt::Write as _;

    let path = path
        .to_str()
        .ok_or("Use a UTF-8 source path for timeline export.")?;
    #[cfg(windows)]
    let path = path.replace('\\', "/");
    #[cfg(windows)]
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    #[cfg(windows)]
    if path.starts_with("UNC/") || path.starts_with("//") {
        return Err("Copy network media to a local drive before exporting a timeline.".into());
    }
    let mut locator = if path.starts_with('/') {
        "file://".into()
    } else {
        "file:///".to_string()
    };
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:._~-".contains(&byte) {
            locator.push(char::from(byte));
        } else {
            write!(locator, "%{byte:02X}").expect("writing to a String cannot fail");
        }
    }
    Ok(locator)
}
