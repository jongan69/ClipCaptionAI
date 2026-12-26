use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    source: PathBuf,
    output: PathBuf,
    asset_id: String,
    identity: String,
    times: Vec<f64>,
    full_resolution: bool,
    #[serde(default)]
    transcribe: bool,
    model: Option<PathBuf>,
    range: Option<TimeRange>,
    cached_source_hash: Option<CachedHash>,
}
#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Fingerprint {
    device: u64,
    inode: u64,
    bytes: u64,
    modified: i64,
    modified_ns: i64,
    changed: i64,
    changed_ns: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CachedHash {
    sha256: String,
    fingerprint: Fingerprint,
}
#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
struct TimeRange {
    start: f64,
    end: f64,
}
#[derive(Deserialize)]
struct Probe {
    streams: Vec<Video>,
    format: Format,
}
#[derive(Deserialize)]
struct Video {
    width: u32,
    height: u32,
    avg_frame_rate: String,
    r_frame_rate: String,
}
#[derive(Deserialize)]
struct Format {
    duration: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Frame {
    requested_seconds: f64,
    seconds: f64,
    timecode: String,
    frame_number: Option<u64>,
    preview: String,
    still: Option<String>,
    preview_sha256: String,
    still_sha256: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    version: u32,
    asset_id: String,
    identity: String,
    source_sha256: String,
    source_fingerprint: Fingerprint,
    hash_verification: String,
    duration: f64,
    width: u32,
    height: u32,
    average_frame_rate: String,
    nominal_frame_rate: String,
    frames: Vec<Frame>,
    contact_sheet: String,
    selection_policy: String,
    transcript: Transcript,
    range: Option<TimeRange>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Transcript {
    status: String,
    segments: Vec<Segment>,
    error: Option<String>,
    model: Option<String>,
}
#[derive(Serialize, Deserialize)]
struct Segment {
    start: f64,
    end: f64,
    text: String,
}
#[derive(Deserialize)]
struct Whisper {
    transcription: Vec<WhisperLine>,
}
#[derive(Deserialize)]
struct WhisperLine {
    offsets: Offsets,
    text: String,
}
#[derive(Deserialize)]
struct Offsets {
    from: f64,
    to: f64,
}
fn transcribe(r: &Request) -> Transcript {
    let mut result = Transcript {
        status: "not-requested".into(),
        segments: Vec::new(),
        error: None,
        model: None,
    };
    if !r.transcribe {
        return result;
    }
    let attempt = (|| -> Result<Vec<Segment>> {
        let audio = execute(
            "ffprobe",
            &words(&[
                "-v",
                "error",
                "-select_streams",
                "a",
                "-show_entries",
                "stream=index",
                "-of",
                "csv=p=0",
                &r.source.to_string_lossy(),
            ]),
        )?;
        if audio.stdout.iter().all(u8::is_ascii_whitespace) {
            result.status = "no-audio".into();
            return Ok(Vec::new());
        }
        let model = r
            .model
            .as_ref()
            .ok_or("No local transcription model configured")?;
        if !model.is_file() {
            return Err("Local transcription model unavailable".into());
        }
        result.model = model.file_name().map(|n| n.to_string_lossy().to_string());
        let wav = r.output.join("audio.wav");
        let stem = r.output.join("transcript");
        eprintln!("stage transcription");
        let mut args = words(&[
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-threads",
            "1",
            "-ss",
            &r.range.map_or(0., |range| range.start).to_string(),
            "-i",
            &r.source.to_string_lossy(),
        ]);
        if let Some(range) = r.range {
            args.extend(words(&["-t", &(range.end - range.start).to_string()]));
        }
        args.extend(words(&[
            "-vn",
            "-ar",
            "16000",
            "-ac",
            "1",
            &wav.to_string_lossy(),
        ]));
        execute("ffmpeg", &args)?;
        execute(
            "whisper-cli",
            &words(&[
                "-m",
                &model.to_string_lossy(),
                "-f",
                &wav.to_string_lossy(),
                "-t",
                "2",
                "-l",
                "en",
                "-oj",
                "-of",
                &stem.to_string_lossy(),
                "-np",
            ]),
        )?;
        let data: Whisper = serde_json::from_slice(&fs::read(stem.with_extension("json"))?)?;
        fs::remove_file(wav)?;
        Ok(data
            .transcription
            .into_iter()
            .map(|line| Segment {
                start: r.range.map_or(0., |range| range.start) + line.offsets.from / 1000.,
                end: r.range.map_or(0., |range| range.start) + line.offsets.to / 1000.,
                text: line.text,
            })
            .collect())
    })();
    match attempt {
        Ok(segments) => {
            if result.status != "no-audio" {
                result.status = "ready".into();
            }
            result.segments = segments;
        }
        Err(e) => {
            result.status = "failed".into();
            result.error = Some(e.to_string());
        }
    }
    result
}
fn hash(p: &Path) -> Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut b = vec![0; 4 * 1024 * 1024];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}
fn execute(program: &str, args: &[String]) -> Result<std::process::Output> {
    let r = Command::new(program).args(args).output()?;
    if !r.status.success() {
        return Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&r.stderr)
                .chars()
                .rev()
                .take(1500)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        )
        .into());
    }
    Ok(r)
}
fn words(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}
fn timecode(t: f64) -> String {
    let ms = (t * 1000.).round() as u64;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3600000,
        (ms / 60000) % 60,
        (ms / 1000) % 60,
        ms % 1000
    )
}
// Normalize actual pixels before the MJPEG encoder, not just range metadata.
// Both preview routes must share this contract; full-resolution PNGs do not.
const JPEG_PREVIEW_FILTER: &str = "scale=320:180:force_original_aspect_ratio=decrease:out_range=full,format=yuvj420p,pad=320:180:(ow-iw)/2:(oh-ih)/2";
fn extraction_filter(full_resolution: bool) -> String {
    if full_resolution {
        "showinfo".into()
    } else {
        format!("showinfo,{JPEG_PREVIEW_FILTER}")
    }
}
fn extract(r: &Request, t: f64) -> Result<Frame> {
    let key = format!("frame-{:09}", (t * 1000.).round() as u64);
    let preview = format!("{key}.jpg");
    let still = r.full_resolution.then(|| format!("{key}.png"));
    let target = r.output.join(still.as_ref().unwrap_or(&preview));
    let filter = extraction_filter(r.full_resolution);
    let mut args = words(&[
        "-nostdin",
        "-hide_banner",
        "-nostats",
        "-n",
        "-threads",
        "1",
        "-filter_threads",
        "1",
        "-copyts",
        "-ss",
        &t.to_string(),
        "-i",
    ]);
    args.push(r.source.to_string_lossy().to_string());
    args.extend(words(&[
        "-map",
        "0:v:0",
        "-frames:v",
        "1",
        "-vf",
        &filter,
        "-threads",
        "1",
    ]));
    args.push(target.to_string_lossy().to_string());
    let out = execute("ffmpeg", &args)?;
    let log = String::from_utf8_lossy(&out.stderr);
    let seconds = log
        .lines()
        .find_map(|line| {
            line.find("pts_time:")
                .and_then(|i| line[i + 9..].split_whitespace().next())
                .and_then(|s| s.parse::<f64>().ok())
        })
        .ok_or("Frame presentation timestamp unavailable")?;
    if !seconds.is_finite() || (seconds - t).abs() > 1.0 {
        return Err("Unexpected extracted timestamp".into());
    }
    if r.full_resolution {
        let mut args = words(&[
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-i",
        ]);
        args.push(target.to_string_lossy().to_string());
        args.extend(words(&["-frames:v", "1", "-vf", JPEG_PREVIEW_FILTER]));
        args.push(r.output.join(&preview).to_string_lossy().to_string());
        execute("ffmpeg", &args)?;
    }
    Ok(Frame {
        requested_seconds: t,
        seconds,
        timecode: timecode(seconds),
        frame_number: None,
        preview_sha256: hash(&r.output.join(&preview))?,
        still_sha256: if r.full_resolution {
            Some(hash(&target)?)
        } else {
            None
        },
        preview,
        still,
    })
}
fn identity(m: &fs::Metadata) -> Fingerprint {
    Fingerprint {
        device: m.dev(),
        inode: m.ino(),
        bytes: m.len(),
        modified: m.mtime(),
        modified_ns: m.mtime_nsec(),
        changed: m.ctime(),
        changed_ns: m.ctime_nsec(),
    }
}
fn run(r: Request) -> Result<Report> {
    if r.times.is_empty() || r.times.len() > 48 || r.times.iter().any(|t| !t.is_finite() || *t < 0.)
    {
        return Err("Choose 1–48 valid timestamps".into());
    }
    if r.identity.len() != 64 || !r.identity.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid source revision".into());
    }
    if r.output.exists() {
        return Err("Output already exists; do not overwrite".into());
    }
    let before = fs::metadata(&r.source)?;
    if !before.is_file() {
        return Err("Not a media file".into());
    }
    let probe = execute(
        "ffprobe",
        &words(&[
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate,r_frame_rate:format=duration",
            "-of",
            "json",
            &r.source.to_string_lossy(),
        ]),
    )?;
    let p: Probe = serde_json::from_slice(&probe.stdout)?;
    let video = p.streams.first().ok_or("No video stream")?;
    let duration = p.format.duration.parse::<f64>()?;
    if !duration.is_finite() || r.times.iter().any(|t| *t >= duration) {
        return Err("Timestamp beyond source duration".into());
    }
    if let Some(range) = r.range
        && (!range.start.is_finite()
            || !range.end.is_finite()
            || range.start < 0.
            || range.end <= range.start
            || range.end > duration
            || range.end - range.start > 1800.
            || r.times.iter().any(|t| *t < range.start || *t >= range.end))
    {
        return Err("Invalid indexing range or samples outside range".into());
    }
    eprintln!("stage verifying");
    let cached = r.cached_source_hash.as_ref().filter(|cached| {
        cached.fingerprint == identity(&before)
            && cached.sha256.len() == 64
            && cached.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    });
    let source_sha256 = match cached {
        Some(value) => value.sha256.clone(),
        None => hash(&r.source)?,
    };
    let hash_verification = if cached.is_some() {
        "cached-stat-match"
    } else {
        "fresh"
    }
    .to_string();
    fs::create_dir(&r.output)?;
    eprintln!("stage frames");
    let mut frames = Vec::new();
    for (i, t) in r.times.iter().enumerate() {
        frames.push(extract(&r, *t)?);
        eprintln!("frames {}/{}", i + 1, r.times.len());
    }
    if identity(&before) != identity(&fs::metadata(&r.source)?) {
        return Err("Source changed during extraction".into());
    }
    eprintln!("stage contact");
    let font = [
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ]
    .into_iter()
    .find(|p| Path::new(p).is_file())
    .ok_or("Contact sheet font unavailable")?;
    let mut montage = words(&[
        "montage",
        "-background",
        "#101114",
        "-fill",
        "white",
        "-font",
        font,
        "-pointsize",
        "14",
    ]);
    for frame in &frames {
        montage.extend(words(&["-label", &frame.timecode]));
        montage.push(r.output.join(&frame.preview).to_string_lossy().to_string());
    }
    montage.extend(words(&["-tile", "4x", "-geometry", "320x180+4+6"]));
    montage.push(r.output.join("contact.jpg").to_string_lossy().to_string());
    execute("magick", &montage)?;
    let transcript = transcribe(&r);
    if identity(&before) != identity(&fs::metadata(&r.source)?) {
        return Err("Source changed during transcription".into());
    }
    Ok(Report{version:1,range:r.range,transcript,asset_id:r.asset_id,identity:r.identity,source_sha256,source_fingerprint:identity(&before),hash_verification,duration,width:video.width,height:video.height,average_frame_rate:video.avg_frame_rate.clone(),nominal_frame_rate:video.r_frame_rate.clone(),frames,contact_sheet:"contact.jpg".into(),selection_policy:"Chronological samples for human review; no face identity recognition or automatic final selection. Frame numbers unavailable; timecodes use decoded presentation timestamps.".into()})
}
fn main() {
    let result = (|| -> Result<Report> {
        let mut s = String::new();
        io::stdin().take(65536).read_to_string(&mut s)?;
        run(serde_json::from_str(&s)?)
    })();
    match result {
        Ok(r) => println!("{}", serde_json::to_string(&r).expect("serialize report")),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
#[cfg(test)]
#[path = "firevault-frames/jpeg_range_tests.rs"]
mod jpeg_range_tests;
