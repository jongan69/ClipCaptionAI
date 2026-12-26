//! Source-clock acoustic change hints for private review, never laughter or editorial/safety labels.
//! A device-local cache stores only derived features, not media or transcript content.
//! Call analyze_cached once per verified project on a cancellable background worker.
//! Discard UI results with a source fingerprint different from the active project.
//! Cache JSON arrays are versioned by RECIPE: waveform = [start_ms, end_ms, observed_frames,
//! median_rms_dbfs, peak_dbfs, max_relative_db, low_energy_fraction, max_spectral_change];
//! reaction_hints = [start_ms, event_ms, end_ms, strength, observed_hits]. Missing bins
//! are unobserved audio, not silence. Strength is not a calibrated event probability.
use super::{ffmpeg_identity, is_local_path, Word};
use crate::{media, media_tools, project::Project};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub const RECIPE: &str = "acoustic-review-8khz-128ms-v1";
pub const BIN_MS: u64 = 1024;
const FRAME_MS: u64 = 128;
const MAX_DURATION_MS: u64 = 43_200_000;
const MAX_FRAMES: usize = (MAX_DURATION_MS / FRAME_MS) as usize + 2;
const MAX_STATS_BYTES: u64 = 128 * 1024 * 1024;
const MAX_CACHE_BYTES: u64 = 20 * 1024 * 1024;
const FILTER: &str = r"aformat=sample_rates=8000:channel_layouts=mono,asetnsamples=n=1024:p=0,astats=metadata=1:reset=1:measure_perchannel=RMS_level+Peak_level+Zero_crossings_rate:measure_overall=none,aspectralstats=win_size=1024:overlap=0:measure=centroid+flatness+flux+rolloff,ametadata=print:file='pipe\:1'";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewKey {
    pub source_sha256: String,
    pub source_bytes: u64,
    pub duration_ms: u64,
    pub tool_sha256: String,
}

impl ReviewKey {
    fn valid(&self) -> bool {
        let digest = |s: &str| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        };
        digest(&self.source_sha256)
            && digest(&self.tool_sha256)
            && self.source_bytes > 0
            && (1..=MAX_DURATION_MS).contains(&self.duration_ms)
    }
    fn value(&self) -> Value {
        json!({"recipe":RECIPE,"source_sha256":self.source_sha256,"source_bytes":self.source_bytes,
            "duration_ms":self.duration_ms,"tool_sha256":self.tool_sha256})
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaveformBin {
    pub start_ms: u64,
    pub end_ms: u64,
    pub observed_frames: u8,
    pub median_rms_dbfs: f64,
    pub peak_dbfs: f64,
    pub max_relative_db: f64,
    /// Relative to the local 30s energy baseline; not silence or speech probability.
    pub low_energy_fraction: f64,
    pub max_spectral_change: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReactionHint {
    pub start_ms: u64,
    pub event_ms: u64,
    pub end_ms: u64,
    pub strength: f64,
    pub observed_hits: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReviewData {
    pub key: ReviewKey,
    pub frame_count: usize,
    pub waveform: Vec<WaveformBin>,
    pub reaction_hints: Vec<ReactionHint>,
}
impl ReviewData {
    pub fn value(&self) -> Value {
        json!({"key":self.key.value(),"frame_count":self.frame_count,
            "waveform":self.waveform.iter().map(|x|json!([x.start_ms,x.end_ms,x.observed_frames,
                x.median_rms_dbfs,x.peak_dbfs,x.max_relative_db,x.low_energy_fraction,x.max_spectral_change])).collect::<Vec<_>>(),
            "reaction_hints":self.reaction_hints.iter().map(|x|json!([x.start_ms,x.event_ms,x.end_ms,x.strength,x.observed_hits])).collect::<Vec<_>>()})
    }
    fn from_value(key: &ReviewKey, v: &Value) -> Result<Self, String> {
        if !key.valid() || v["key"] != key.value() {
            return Err("Acoustic cache identity mismatch".into());
        }
        let frame_count = usize::try_from(v["frame_count"].as_u64().ok_or("Missing frame count")?)
            .map_err(|_| "Frame count overflow")?;
        let wb = v["waveform"].as_array().ok_or("Missing waveform")?;
        let hints = v["reaction_hints"].as_array().ok_or("Missing hints")?;
        if frame_count == 0
            || frame_count > MAX_FRAMES
            || wb.len() > frame_count
            || hints.len() > frame_count / 2
        {
            return Err("Acoustic cache bounds failed".into());
        }
        let mut waveform = Vec::with_capacity(wb.len());
        let mut reaction_hints = Vec::with_capacity(hints.len());
        let num = |a: &Value| {
            a.as_f64()
                .filter(|x| x.is_finite())
                .ok_or("Invalid feature")
        };
        let int = |a: &Value| a.as_u64().ok_or("Invalid clock");
        for x in wb {
            if x.as_array().is_none_or(|r| r.len() != 8) {
                return Err("Invalid waveform row".into());
            }
            let y = WaveformBin {
                start_ms: int(&x[0])?,
                end_ms: int(&x[1])?,
                observed_frames: u8::try_from(int(&x[2])?).map_err(|_| "Frame count overflow")?,
                median_rms_dbfs: num(&x[3])?,
                peak_dbfs: num(&x[4])?,
                max_relative_db: num(&x[5])?,
                low_energy_fraction: num(&x[6])?,
                max_spectral_change: num(&x[7])?,
            };
            if y.start_ms >= y.end_ms
                || y.end_ms > key.duration_ms
                || y.start_ms % BIN_MS != 0
                || y.end_ms != (y.start_ms + BIN_MS).min(key.duration_ms)
                || !(1..=9).contains(&y.observed_frames)
                || !(0.0..=1.0).contains(&y.low_energy_fraction)
                || y.max_spectral_change < 0.0
                || waveform
                    .last()
                    .is_some_and(|p: &WaveformBin| p.start_ms >= y.start_ms)
            {
                return Err("Invalid waveform bounds".into());
            }
            waveform.push(y);
        }
        if waveform
            .iter()
            .map(|x| x.observed_frames as usize)
            .sum::<usize>()
            != frame_count
        {
            return Err("Incomplete waveform cache".into());
        }
        for x in hints {
            if x.as_array().is_none_or(|r| r.len() != 5) {
                return Err("Invalid hint row".into());
            }
            let y = ReactionHint {
                start_ms: int(&x[0])?,
                event_ms: int(&x[1])?,
                end_ms: int(&x[2])?,
                strength: num(&x[3])?,
                observed_hits: u32::try_from(int(&x[4])?).map_err(|_| "Hint count overflow")?,
            };
            if y.start_ms > y.event_ms
                || y.event_ms >= y.end_ms
                || y.end_ms > key.duration_ms
                || y.observed_hits < 2
                || y.observed_hits as usize > frame_count
                || reaction_hints
                    .last()
                    .is_some_and(|p: &ReactionHint| p.end_ms > y.start_ms)
            {
                return Err("Invalid hint bounds".into());
            }
            reaction_hints.push(y);
        }
        Ok(Self {
            key: key.clone(),
            frame_count,
            waveform,
            reaction_hints,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    t: u64,
    rms: f64,
    peak: f64,
    flux: f64,
    centroid: f64,
}
#[derive(Default)]
struct PartialFrame {
    t: u64,
    rms: Option<f64>,
    peak: Option<f64>,
    flux: Option<f64>,
    centroid: Option<f64>,
}
impl PartialFrame {
    fn finish(self) -> Result<Frame, String> {
        Ok(Frame {
            t: self.t,
            rms: self.rms.ok_or("Missing RMS")?,
            peak: self.peak.ok_or("Missing peak")?,
            flux: self.flux.ok_or("Missing spectral flux")?,
            centroid: self.centroid.ok_or("Missing centroid")?,
        })
    }
}
fn cancel(stop: &AtomicBool) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        Err("Acoustic review cancelled".into())
    } else {
        Ok(())
    }
}
fn parse_stats(
    mut reader: impl BufRead,
    key: &ReviewKey,
    stop: &AtomicBool,
) -> Result<Vec<Frame>, String> {
    if !key.valid() {
        return Err("Invalid acoustic review identity".into());
    }
    let mut prev = None::<PartialFrame>;
    let mut frames = Vec::new();
    let mut bytes = 0u64;
    let mut line_bytes = Vec::with_capacity(514);
    loop {
        cancel(stop)?;
        line_bytes.clear();
        // Cap each read before allocation, including malformed or unterminated metadata.
        let n = reader
            .by_ref()
            .take(514)
            .read_until(b'\n', &mut line_bytes)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > MAX_STATS_BYTES || n > 512 {
            return Err("Acoustic feature output exceeds bounds".into());
        }
        let line = std::str::from_utf8(&line_bytes)
            .map_err(|_| "Invalid audio metadata encoding")?
            .trim_end();
        if let Some((_, t)) = line.split_once("pts_time:") {
            if let Some(p) = prev.take() {
                frames.push(p.finish()?);
            }
            let t = t.trim().parse::<f64>().map_err(|_| "Invalid audio clock")? * 1000.0;
            if !t.is_finite()
                || t < 0.0
                || t >= key.duration_ms as f64
                || frames.len() >= MAX_FRAMES
            {
                return Err("Audio clock outside source bounds".into());
            }
            let t = t.round() as u64;
            if frames
                .last()
                .is_some_and(|p: &Frame| t <= p.t || t - p.t < FRAME_MS - 2)
            {
                return Err("Nonmonotonic audio clock".into());
            }
            prev = Some(PartialFrame {
                t,
                ..Default::default()
            });
        } else if let Some((k, v)) = line.split_once('=') {
            let Some(p) = prev.as_mut() else {
                return Err("Stats precede time".into());
            };
            let slot = match k {
                "lavfi.astats.1.RMS_level" => &mut p.rms,
                "lavfi.astats.1.Peak_level" => &mut p.peak,
                "lavfi.aspectralstats.1.flux" => &mut p.flux,
                "lavfi.aspectralstats.1.centroid" => &mut p.centroid,
                _ => continue,
            };
            let mut n = v
                .trim()
                .parse::<f64>()
                .map_err(|_| "Invalid audio feature")?;
            if n == f64::NEG_INFINITY
                && matches!(k, "lavfi.astats.1.RMS_level" | "lavfi.astats.1.Peak_level")
            {
                n = -90.0;
            }
            if !n.is_finite()
                || (matches!(
                    k,
                    "lavfi.aspectralstats.1.flux" | "lavfi.aspectralstats.1.centroid"
                ) && n < 0.0)
                || slot.is_some()
            {
                return Err("Invalid or duplicate audio feature".into());
            }
            *slot = Some(n);
        }
    }
    if let Some(p) = prev {
        frames.push(p.finish()?);
    }
    if frames.is_empty() {
        return Err("No audio statistics (silent or missing track)".into());
    }
    Ok(frames)
}
fn quant(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() as f64 * q) as usize).min(v.len() - 1)]
}
fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 0 {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    } else {
        v[n / 2]
    }
}
#[derive(Clone, Copy)]
struct Normal {
    t: u64,
    rms: f64,
    peak: f64,
    relative: f64,
    energy: f64,
    flux: f64,
    quiet: bool,
}

/// Parse a locally produced FFmpeg metadata stream and derive bounded source-clock bins.
/// Callers importing existing stats must independently verify their source identity.
pub fn derive_from_stats(
    reader: impl BufRead,
    key: ReviewKey,
    stop: &AtomicBool,
) -> Result<ReviewData, String> {
    let frames = parse_stats(reader, &key, stop)?;
    let block = 234usize;
    let mut normal = Vec::with_capacity(frames.len());
    for i in (0..frames.len()).step_by(block) {
        cancel(stop)?;
        let ctx = &frames[i.saturating_sub(block / 2)..(i + block + block / 2).min(frames.len())];
        let mut rms = ctx.iter().map(|x| x.rms).collect::<Vec<_>>();
        let mut flux = ctx
            .iter()
            .map(|x| (100.0 * x.flux).ln_1p())
            .collect::<Vec<_>>();
        let r50 = median(&mut rms);
        let r90 = quant(&mut rms, 0.9);
        let r10 = quant(&mut rms, 0.1);
        let f50 = median(&mut flux);
        let f90 = quant(&mut flux, 0.9);
        for f in &frames[i..(i + block).min(frames.len())] {
            // Centroid is parsed to validate the same measured stream. Flux is the contrast cue.
            let _centroid = f.centroid;
            normal.push(Normal {
                t: f.t,
                rms: f.rms,
                peak: f.peak,
                relative: f.rms - r50,
                energy: ((f.rms - r50) / (r90 - r50).max(3.0)).max(0.0),
                flux: (((100.0 * f.flux).ln_1p() - f50) / (f90 - f50).max(0.03)).max(0.0),
                quiet: f.rms < (-65.0_f64).max(r10 + 2.0),
            });
        }
    }
    let mut reaction_hints = Vec::<ReactionHint>::new();
    let mut cluster = None::<ReactionHint>;
    let flush = |c: Option<ReactionHint>, out: &mut Vec<ReactionHint>| {
        if let Some(mut h) = c.filter(|h| h.observed_hits >= 2) {
            h.strength += (h.observed_hits as f64 * 0.35).min(6.0);
            out.push(h);
        }
    };
    for f in &normal {
        if f.relative < 6.0 || f.energy < 0.85 || f.flux < 0.65 {
            continue;
        }
        let strength = f.relative + 4.0 * f.flux;
        if let Some(h) = cluster
            .as_mut()
            .filter(|h| f.t.saturating_sub(h.end_ms.saturating_sub(FRAME_MS)) <= 640)
        {
            h.end_ms = (f.t + FRAME_MS).min(key.duration_ms);
            h.observed_hits += 1;
            if strength > h.strength {
                h.strength = strength;
                h.event_ms = f.t;
            }
        } else {
            flush(cluster.take(), &mut reaction_hints);
            cluster = Some(ReactionHint {
                start_ms: f.t,
                event_ms: f.t,
                end_ms: (f.t + FRAME_MS).min(key.duration_ms),
                strength,
                observed_hits: 1,
            });
        }
    }
    flush(cluster, &mut reaction_hints);
    let mut waveform = Vec::new();
    let mut i = 0;
    while i < normal.len() {
        cancel(stop)?;
        let start = normal[i].t / BIN_MS * BIN_MS;
        let end = (start + BIN_MS).min(key.duration_ms);
        let j = i + normal[i..].partition_point(|f| f.t < end);
        let part = &normal[i..j];
        let mut rms = part.iter().map(|f| f.rms).collect::<Vec<_>>();
        waveform.push(WaveformBin {
            start_ms: start,
            end_ms: end,
            observed_frames: part.len() as u8,
            median_rms_dbfs: median(&mut rms),
            peak_dbfs: part
                .iter()
                .map(|f| f.peak)
                .fold(f64::NEG_INFINITY, f64::max),
            max_relative_db: part
                .iter()
                .map(|f| f.relative)
                .fold(f64::NEG_INFINITY, f64::max),
            low_energy_fraction: part.iter().filter(|f| f.quiet).count() as f64 / part.len() as f64,
            max_spectral_change: part.iter().map(|f| f.flux).fold(0.0, f64::max),
        });
        i = j;
    }
    Ok(ReviewData {
        key,
        frame_count: frames.len(),
        waveform,
        reaction_hints,
    })
}
fn local_cache_file(root: &Path, key: &ReviewKey) -> Result<PathBuf, String> {
    if !key.valid() || !is_local_path(root) {
        return Err("Acoustic review cache must be an absolute local path".into());
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let canonical = root.canonicalize().map_err(|e| e.to_string())?;
    if !is_local_path(&canonical) {
        return Err("Acoustic cache is not device-local".into());
    }
    Ok(canonical.join(format!(
        "{}-{}-{}-{}-{}.json",
        RECIPE, key.source_sha256, key.source_bytes, key.duration_ms, key.tool_sha256
    )))
}
fn load(path: &Path, key: &ReviewKey) -> Result<ReviewData, String> {
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !m.is_file() || m.file_type().is_symlink() || m.len() > MAX_CACHE_BYTES {
        return Err("Invalid acoustic cache file".into());
    }
    let f = File::open(path).map_err(|e| e.to_string())?;
    let v = serde_json::from_reader(BufReader::new(f)).map_err(|e| e.to_string())?;
    ReviewData::from_value(key, &v)
}
fn save(path: &Path, data: &ReviewData, stop: &AtomicBool) -> Result<(), String> {
    cancel(stop)?;
    let mut f = tempfile::NamedTempFile::new_in(path.parent().ok_or("No cache directory")?)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut f, &data.value()).map_err(|e| e.to_string())?;
    f.flush().map_err(|e| e.to_string())?;
    if f.as_file().metadata().map_err(|e| e.to_string())?.len() > MAX_CACHE_BYTES {
        return Err("Acoustic cache exceeds bounds".into());
    }
    cancel(stop)?;
    f.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
/// Verify source bytes once before trusting any cache. Each cache identity includes source bytes,
/// duration, recipe and exact local FFmpeg version digest; notes are device-local only.
/// Call off the UI thread. Cancellation is checked throughout decode and derivation.
pub fn analyze_cached(
    project: &Project,
    duration_ms: u64,
    cache_root: &Path,
    stop: &AtomicBool,
) -> Result<ReviewData, String> {
    cancel(stop)?;
    if !is_local_path(&project.source) || duration_ms == 0 || duration_ms > MAX_DURATION_MS {
        return Err("Acoustic review requires a local recording up to 12 hours".into());
    }
    let verified = project.verified_preview_clone(stop)?;
    let project = &verified;
    cancel(stop)?;
    let before = fs::metadata(&project.source).map_err(|e| e.to_string())?;
    let key = ReviewKey {
        source_sha256: project.source_sha256.clone(),
        source_bytes: before.len(),
        duration_ms,
        tool_sha256: ffmpeg_identity(stop)?,
    };
    let path = local_cache_file(cache_root, &key)?;
    if let Ok(data) = load(&path, &key) {
        project.verify_preview_source()?;
        return Ok(data);
    }
    let stats = tempfile::tempfile().map_err(|e| e.to_string())?;
    let stdout = stats.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = media_tools::command("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-v",
        "error",
        "-nostdin",
        "-threads",
        "1",
        "-filter_threads",
        "1",
    ])
    .args(media::LOCAL_INPUT)
    .arg("-i")
    .arg(&project.source)
    .args([
        "-map", "0:a:0", "-vn", "-sn", "-dn", "-af", FILTER, "-f", "null", "-",
    ])
    .stdout(Stdio::from(stdout))
    .stderr(Stdio::null())
    .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000 | 0x00004000);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Start local acoustic scan: {e}"))?;
    let began = Instant::now();
    let result = loop {
        if stop.load(Ordering::Relaxed)
            || began.elapsed() > Duration::from_secs(900)
            || stats
                .metadata()
                .map(|m| m.len() > MAX_STATS_BYTES)
                .unwrap_or(true)
        {
            let _ = child.kill();
            let _ = child.wait();
            break Err("Acoustic scan cancelled or exceeded output/time bound".into());
        }
        match child.try_wait() {
            Ok(Some(s)) => {
                break if s.success() {
                    Ok(())
                } else {
                    Err("Local acoustic scan failed or has no audio track".into())
                }
            }
            Ok(None) => thread::sleep(Duration::from_millis(25)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(e.to_string());
            }
        }
    };
    result?;
    let after = fs::metadata(&project.source).map_err(|e| e.to_string())?;
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        return Err("Source changed during acoustic scan".into());
    }
    project.verify_preview_source()?;
    let mut stats = stats;
    use std::io::{Seek, SeekFrom};
    stats.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let data = derive_from_stats(BufReader::new(stats), key, stop)?;
    save(&path, &data, stop)?;
    Ok(data)
}
/// Search a verified project's timed words, returning exact match and nearby context clocks.
/// No index is written to disk, and no matching text is sent elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptHit {
    pub start_ms: u64,
    pub end_ms: u64,
    pub context_start_ms: u64,
    pub context_end_ms: u64,
    pub context: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptSearch {
    pub source_sha256: String,
    pub hits: Vec<TranscriptHit>,
}
/// Bind asynchronous UI search results to the exact project source fingerprint.
pub fn search_project(project: &Project, query: &str, limit: usize) -> TranscriptSearch {
    TranscriptSearch {
        source_sha256: project.source_sha256.clone(),
        hits: search(&project.words, query, limit),
    }
}
pub fn search(words: &[Word], query: &str, limit: usize) -> Vec<TranscriptHit> {
    let norm = |s: &str| {
        s.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let q = query
        .split_whitespace()
        .map(norm)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if q.is_empty()
        || q.len() > 40
        || query.len() > 512
        || words.len() > super::MAX_WORDS
        || limit == 0
    {
        return Vec::new();
    }
    let tokens = words.iter().map(|w| norm(&w.text)).collect::<Vec<_>>();
    tokens
        .windows(q.len())
        .enumerate()
        .filter(|(_, w)| *w == q.as_slice())
        .take(limit.min(500))
        .map(|(i, _)| {
            let end = i + q.len() - 1;
            let a = i.saturating_sub(6);
            let b = (end + 6).min(words.len() - 1);
            TranscriptHit {
                start_ms: words[i].start_ms,
                end_ms: words[end].end_ms,
                context_start_ms: words[a].start_ms,
                context_end_ms: words[b].end_ms,
                context: words[a..=b]
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    fn key(duration_ms: u64) -> ReviewKey {
        ReviewKey {
            source_sha256: "a".repeat(64),
            source_bytes: 100,
            duration_ms,
            tool_sha256: "b".repeat(64),
        }
    }
    fn frame(t: u64, r: f64, peak: f64, flux: f64) -> String {
        format!("frame:0 pts:0 pts_time:{}\nlavfi.astats.1.Peak_level={}\nlavfi.astats.1.RMS_level={}\nlavfi.aspectralstats.1.centroid=800\nlavfi.aspectralstats.1.flux={}\n",t as f64/1000.0,peak,r,flux)
    }
    #[test]
    fn exact_source_clock_bins_gaps_and_event_hints() {
        let mut input = String::new();
        for i in 0..30 {
            let t = i * 128 + if i >= 16 { 1024 } else { 0 };
            let loud = i == 5 || i == 6 || i == 22 || i == 23;
            input.push_str(&frame(
                t,
                if loud { -12.0 } else { -44.0 },
                if loud { -2.0 } else { -38.0 },
                if loud { 0.05 } else { 0.001 },
            ));
        }
        let d = derive_from_stats(Cursor::new(input), key(5000), &AtomicBool::new(false)).unwrap();
        assert_eq!(d.frame_count, 30);
        assert_eq!(d.waveform[0].start_ms, 0);
        assert_eq!(d.waveform[1].end_ms, 2048);
        assert!(!d.waveform.iter().any(|b| b.start_ms == 2048));
        assert_eq!(d.reaction_hints.len(), 2);
        assert_eq!(d.reaction_hints[0].event_ms, 640);
        assert_eq!(d.reaction_hints[0].end_ms, 896);
        assert_eq!(d, ReviewData::from_value(&d.key, &d.value()).unwrap());
    }
    #[test]
    fn rejects_bad_time_missing_features_and_cancel() {
        let bad = frame(128, -30.0, -12.0, 0.01) + &frame(0, -30.0, -12.0, 0.01);
        let stop = AtomicBool::new(false);
        assert!(derive_from_stats(Cursor::new(bad), key(5000), &stop).is_err());
        assert!(
            derive_from_stats(Cursor::new("frame:0 pts:0 pts_time:0\n"), key(5000), &stop).is_err()
        );
        stop.store(true, Ordering::Relaxed);
        assert!(
            derive_from_stats(Cursor::new(frame(0, -30.0, -12.0, 0.01)), key(5000), &stop).is_err()
        );
    }
    #[test]
    fn cache_requires_bound_source_tool_duration_and_valid_clock() {
        let stop = AtomicBool::new(false);
        let d =
            derive_from_stats(Cursor::new(frame(0, -30.0, -12.0, 0.01)), key(5000), &stop).unwrap();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("cache.json");
        save(&path, &d, &stop).unwrap();
        assert_eq!(load(&path, &d.key).unwrap(), d);
        let mut different = d.key.clone();
        different.tool_sha256 = "c".repeat(64);
        assert!(load(&path, &different).is_err());
        different = d.key.clone();
        different.source_sha256 = "d".repeat(64);
        assert!(load(&path, &different).is_err());
        different = d.key.clone();
        different.duration_ms += 1;
        assert!(load(&path, &different).is_err());
        let mut bad = d.value();
        bad["waveform"][0][0] = json!(7000);
        assert!(ReviewData::from_value(&d.key, &bad).is_err());
        stop.store(true, Ordering::Relaxed);
        assert!(save(&root.path().join("cancel.json"), &d, &stop).is_err());
        assert!(!root.path().join("cancel.json").exists());
    }
    #[test]
    fn native_ffmpeg_local_fixture_cache_hit_and_mutation_reject() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("synthetic.mp4");
        let status = media_tools::command("ffmpeg")
            .args([
                "-hide_banner",
                "-v",
                "error",
                "-y",
                "-threads",
                "1",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=64x64:d=2:r=10",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=2:sample_rate=8000",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&src)
            .status()
            .unwrap();
        assert!(status.success());
        let p = Project::new(&src, vec![]).unwrap();
        let cache = tmp.path().join("cache");
        let stop = AtomicBool::new(false);
        let first = analyze_cached(&p, 2000, &cache, &stop).unwrap();
        assert_eq!(first.frame_count, 16);
        let cached = analyze_cached(&p, 2000, &cache, &stop).unwrap();
        assert_eq!(first.frame_count, cached.frame_count);
        assert_eq!(first.key, cached.key);
        assert_eq!(first.waveform.len(), cached.waveform.len());
        for (a, b) in first.waveform.iter().zip(&cached.waveform) {
            assert_eq!(a.start_ms, b.start_ms);
            assert!((a.median_rms_dbfs - b.median_rms_dbfs).abs() < 1e-9);
        }
        let mut f = fs::OpenOptions::new().append(true).open(&src).unwrap();
        f.write_all(b"changed").unwrap();
        drop(f);
        assert!(analyze_cached(&p, 2000, &cache, &stop).is_err());
    }
    #[test]
    fn exact_phrase_search_preserves_word_clock_and_context() {
        let words = ["A", "short", "question:", "What", "now?", "Answer."]
            .iter()
            .enumerate()
            .map(|(i, w)| Word {
                text: w.to_string(),
                start_ms: i as u64 * 250,
                end_ms: i as u64 * 250 + 200,
                confidence: None,
            })
            .collect::<Vec<_>>();
        let h = search(&words, "what NOW", 10);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].start_ms, 750);
        assert_eq!(h[0].end_ms, 1200);
        assert_eq!(h[0].context_start_ms, 0);
        assert!(h[0].context.contains("Answer."));
        assert!(search(&words, "short now", 10).is_empty());
        assert!(search(&words, "", 10).is_empty());
    }
}
