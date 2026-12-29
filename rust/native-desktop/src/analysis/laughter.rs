// Audio-only listening cues. A short run of similarly voiced, breathy pulses
// is not proof of laughter. No speech, speaker, mood or meaning is inferred.
use std::collections::VecDeque;

const FRAME: usize = 160; // 20 ms at 8 kHz
const SIDE: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub peak_ms: u64,
    pub pulses: usize,
    /// Relative ranking points, not a probability.
    pub strength: u32,
    pub evidence: String,
}

impl Cue {
    pub fn is_priority(&self) -> bool {
        self.pulses >= 4 && self.strength >= 96
    }
}

struct Frame {
    pcm: [f32; FRAME],
    db: f32,
    roughness: f32,
    crest: f32,
    rail_samples: usize,
    first_half_rails: usize,
}

impl Frame {
    // Place a second window half a frame later. Reuse the high-passed PCM
    // so a sample near a frame boundary gets the same filtering both ways.
    fn between(a: &Frame, b: &Frame) -> Self {
        let mut pcm = [0.0; FRAME];
        pcm[..FRAME/2].copy_from_slice(&a.pcm[FRAME/2..]);
        pcm[FRAME/2..].copy_from_slice(&b.pcm[..FRAME/2]);
        let first = a.rail_samples - a.first_half_rails;
        Self::measure(pcm, a.pcm[FRAME/2-1], first, first + b.first_half_rails)
    }

    fn measure(pcm: [f32; FRAME], mut last: f32, first_half_rails: usize, rail_samples: usize) -> Self {
        // First-difference energy is a cheap measure of spectral brightness.
        let (mut power, mut slope, mut peak) = (0.0, 0.0, 0.0_f32);
        for v in pcm {
            power += v*v;
            slope += (v-last).powi(2);
            peak = peak.max(v.abs());
            last = v;
        }
        let mean = (power / FRAME as f32).max(1e-10);
        Self {
            pcm, db: 10.0 * mean.log10(), roughness: (slope / power.max(1e-9)).sqrt(),
            crest: peak / mean.sqrt(), first_half_rails, rail_samples,
        }
    }
}

#[derive(Clone, Copy)]
struct Pulse {
    start: u64,
    end: u64,
    peak: u64,
    db: f32,
    depth: f32,
    roughness: f32,
    voice: f32,
    pitch: f32,
    airy: bool,
    limited: bool,
}

// Short normalized autocorrelation at 130–615 Hz. Only compute it at
// envelope peaks. Prefer the first strong lag to limit octave errors.
fn periodicity(x: &[f32]) -> (f32, f32) {
    let mut best = 0.0;
    let mut pitch = 0.0;
    for lag in 13..=61 {
        let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
        for i in lag..x.len() {
            let (a, b) = (x[i], x[i - lag]);
            xy += a * b;
            xx += a * a;
            yy += b * b;
        }
        let corr = xy / (xx * yy).sqrt().max(1e-9);
        if corr > best + 0.025 {
            best = corr;
            pitch = 8_000.0 / lag as f32;
        }
    }
    (best, pitch)
}

fn pulse(frames: &VecDeque<Frame>, ms: u64) -> Option<Pulse> {
    let center = &frames[SIDE];
    let top = center.db;
    if top < -52.0 || center.rail_samples > FRAME / 8 || center.crest > 5.8
        || !(0.18..=1.48).contains(&center.roughness)
        || frames.iter().take(2 * SIDE + 1).enumerate().any(|(i, f)| {
            i.abs_diff(SIDE) <= 2 && (f.db > top || (i < SIDE && f.db == top))
        })
    {
        return None;
    }
    // Occasional full-scale samples can coincide with a loud reaction.
    // Never recover heavily saturated peaks or shoulders.
    let mut limited = center.rail_samples >= 2;
    let mut width = 1;
    let mut start = ms;
    let mut end = ms + 20;
    let mut depth = 100.0_f32;
    let mut breath = false;
    for before in [true, false] {
        let mut drop = 0.0_f32;
        let mut shoulder = true;
        for j in 1..=SIDE {
            let f = &frames[if before { SIDE - j } else { SIDE + j }];
            drop = drop.max(top - f.db);
            if drop > 7.0 {
                shoulder = false;
            }
            if shoulder {
                limited |= f.rail_samples >= 2;
                if f.rail_samples > FRAME / 8 {
                    return None;
                }
                width += 1;
                if before { start = start.saturating_sub(20); } else { end += 20; }
            }
            breath |= j <= 3 && (2.0..=16.0).contains(&(top - f.db))
                && f.roughness > center.roughness * 1.18;
        }
        depth = depth.min(drop);
    }
    if depth < 4.5 || !(2..=9).contains(&width) {
        return None;
    }
    let (voice, pitch) = periodicity(&center.pcm);
    if voice > 0.97 {
        return None; // isolated clean tone
    }
    Some(Pulse {
        start, end, peak: ms + 10, db: top, depth,
        roughness: center.roughness, voice, pitch,
        limited, airy: breath || (0.23..=0.70).contains(&voice),
    })
}

struct Train {
    first: Pulse,
    last: Pulse,
    strongest: Pulse,
    count: usize,
    strength: u32,
}

fn train(group: &[Pulse]) -> Option<Train> {
    let n = group.len();
    let first = group[0];
    let last = group[n - 1];
    let period = (last.peak - first.peak) as f32 / (n - 1) as f32;
    if !(125.0..=310.0).contains(&period) {
        return None;
    }
    let mut spread = 0.0_f32;
    let mut variation = 0.0;
    for pair in group.windows(2) {
        let interval = (pair[1].peak - pair[0].peak) as f32;
        let error = (interval / period - 1.0).abs();
        spread = spread.max(error);
        variation += error;
    }
    if spread > 0.41 || variation / (n - 1) as f32 > 0.23 || spread < 0.035 {
        return None; // scattered syllables or an exact metronome
    }
    let mut strongest = first;
    let (mut loudest, mut quietest) = (first.db, first.db);
    let (mut bright, mut dark) = (first.roughness, first.roughness);
    let (mut voiced, mut airy, mut higher, mut depth) = (0, 0, 0, 0.0);
    for p in group {
        if p.db > strongest.db { strongest = *p; }
        loudest = loudest.max(p.db);
        quietest = quietest.min(p.db);
        bright = bright.max(p.roughness);
        dark = dark.min(p.roughness);
        depth += p.depth.min(18.0);
        airy += usize::from(p.airy);
        voiced += usize::from(p.voice >= 0.34);
        higher += usize::from(p.voice >= 0.34 && p.pitch >= 165.0);
    }
    let contrast = depth / n as f32;
    if voiced * 2 < n || higher < 2 || airy * 2 < n || contrast < 6.5
        || loudest - quietest > 14.0 || bright > dark * 2.15
        || (n == 3 && (spread > 0.20 || voiced < 3 || airy < 2
            || contrast < 8.0 || bright > dark * 1.65 || higher < 3))
    {
        return None;
    }
    let strength = (n * 8 + 12 * voiced / n + 12 * airy / n + 8 * higher / n) as u32
        + contrast.round() as u32 + (10.0 * dark / bright).round() as u32;
    Some(Train { first, last, strongest, count: n, strength })
}

// Long strings of ordinary speech can also meet the rhythm test.
// Cap run length points and measure rise against nearby peaks, excluding
// silence. Short and soft reactions remain available in the wider list.
fn local_rise(hit: &Train, history: &VecDeque<Pulse>) -> Option<f32> {
    let start = hit.first.start;
    let mut baseline: Vec<_> = history.iter()
        .filter(|p| (start.saturating_sub(10_000)..start).contains(&p.peak))
        .map(|p| p.db).collect();
    if baseline.len() < 9 { return None; }
    baseline.sort_unstable_by(f32::total_cmp);
    let median = (baseline[baseline.len()/2] + baseline[(baseline.len()-1)/2]) * 0.5;
    Some(hit.strongest.db - median)
}

fn salience(hit: &Train, history: &VecDeque<Pulse>) -> (u32, String) {
    let start = hit.first.start;
    let bright = history.iter().filter(|p| (start..hit.last.end).contains(&p.peak)
        && p.roughness >= 0.64 && p.voice > 0.45).count();
    let (bonus, level) = if let Some(rise) = local_rise(hit, history) {
        (((rise - 9.0) * 1.5).round().clamp(-16., 21.) as i32,
         format!("{rise:+.0} dB vs recent peaks"))
    } else {
        (0, "limited prior audio".to_owned())
    };
    let score = hit.strength.min(86) as i32 + bonus + 9 * bright.min(3) as i32;
    (score.max(0) as u32, format!("{bright} bright peaks, {level}"))
}

// Keep a second, short history so suspect peaks cannot change the ordinary
// pulse spacing, speech baseline or score. A clipped frame alone is never
// evidence of laughter. Require repeated voiced peaks and local contrast.
#[derive(Default)]
struct Recovery {
    peaks: Vec<Pulse>,
    cues: Vec<Cue>,
}

fn remember(peaks: &mut Vec<Pulse>, p: Pulse) -> bool {
    if let Some(last) = peaks.last() {
        if p.peak - last.peak < 100 { return false; }
        if p.peak - last.peak > 380 { peaks.clear(); }
    }
    if peaks.len() == 8 { peaks.remove(0); }
    peaks.push(p);
    true
}

impl Recovery {
    fn observe(&mut self, p: Pulse, history: &VecDeque<Pulse>) {
        if !remember(&mut self.peaks, p) || self.peaks.len() < 5
            || self.peaks.iter().filter(|p| p.limited).count() < 2 { return; }
        for n in (5..=self.peaks.len()).rev() {
            let group = &self.peaks[self.peaks.len()-n..];
            if group.iter().filter(|p| p.limited).count() < 2
                || group.iter().filter(|p| p.voice >= 0.45 && p.pitch >= 165.).count() * 2 < n
            { continue; }
            // A clipped regular beat can move by one frame at either end
            // of an interval. Require variation beyond that timing jitter.
            let (short, long) = group.windows(2).map(|p| p[1].peak - p[0].peak)
                .fold((u64::MAX, 0), |(lo, hi), dt| (lo.min(dt), hi.max(dt)));
            if long - short <= 40 { continue; }
            let Some(hit) = train(group) else { continue };
            let Some(rise) = local_rise(&hit, history) else { continue };
            if rise < 10.0 { continue; }
            let bright = group.iter().filter(|p| p.roughness >= 0.64 && p.voice > 0.45).count();
            if bright == 0 { continue; }
            // Keep these less certain events below the strongest clean runs.
            let score = (hit.strength.min(86) + (rise - 9.).min(14.).round() as u32
                + (bright.min(2) * 9) as u32).min(108);
            if score < 96 { continue; }
            let cue = Cue {
                start_ms: hit.first.start, end_ms: hit.last.end,
                peak_ms: hit.strongest.peak, pulses: n, strength: score,
                evidence: format!("{n} pulses with partial clipping, {rise:+.0} dB vs recent peaks. Check for shouting or distortion."),
            };
            if let Some(last) = self.cues.last_mut().filter(|c| c.end_ms >= cue.start_ms) {
                if (cue.strength, cue.pulses) > (last.strength, last.pulses) { *last = cue; }
            } else {
                self.cues.push(cue);
            }
            break;
        }
    }

    fn add_missing(mut self, cues: &mut Vec<Cue>) {
        // A later matching suffix can begin earlier. Restore source order,
        // never double count, and always prefer an existing ordinary cue.
        let ordinary = cues.len();
        let mut pos = 0;
        let mut last_end = 0;
        self.cues.sort_by_key(|c| (c.start_ms, std::cmp::Reverse(c.strength), c.peak_ms));
        for extra in self.cues {
            if extra.start_ms < last_end { continue; }
            while pos < ordinary && cues[pos].end_ms <= extra.start_ms { pos += 1; }
            if pos == ordinary || cues[pos].start_ms >= extra.end_ms {
                last_end = extra.end_ms;
                cues.push(extra);
            }
        }
        if cues.len() > ordinary { cues.sort_by_key(|c| c.start_ms); }
    }
}

/// Feed mono signed 16-bit PCM at 8 kHz. Only the most recent 280 ms of
/// samples and a bounded train of peaks are retained, plus accepted timings.
pub struct Detector {
    frames: VecDeque<Frame>,
    pending: [i16; FRAME],
    filled: usize,
    previous: f32,
    high: f32,
    elapsed: u64,
    peaks: Vec<Pulse>,
    history: VecDeque<Pulse>,
    active: Option<Train>,
    recovery: Recovery,
    offset_recovery: Recovery,
    offset_frames: VecDeque<Frame>,
    offset_until: u64,
    cues: Vec<Cue>,
}

impl Default for Detector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector {
    pub fn new() -> Self {
        let mut detector = Self {
            frames: VecDeque::with_capacity(2 * SIDE + 1),
            pending: [0; FRAME], filled: 0, previous: 0.0, high: 0.0,
            recovery: Recovery::default(), offset_recovery: Recovery::default(),
            offset_frames: VecDeque::new(), offset_until: 0,
            elapsed: 0, peaks: Vec::with_capacity(8), history: VecDeque::new(), active: None, cues: Vec::new(),
        };
        // Silence outside the source only provides context for edge peaks.
        for _ in 0..SIDE { detector.frame(); }
        detector
    }

    pub fn push(&mut self, mut samples: &[i16]) {
        while !samples.is_empty() {
            let count = (FRAME - self.filled).min(samples.len());
            self.pending[self.filled..self.filled + count].copy_from_slice(&samples[..count]);
            self.filled += count;
            samples = &samples[count..];
            if self.filled == FRAME {
                self.frame();
                self.filled = 0;
            }
        }
    }

    fn frame(&mut self) {
        let mut pcm = [0.0; FRAME];
        let last = self.high;
        let (mut clipped, mut first_half_rails) = (0, 0);
        for (i, (dst, &sample)) in pcm.iter_mut().zip(&self.pending).enumerate() {
            let raw = sample as f32 / 32768.0;
            let value = raw - self.previous + 0.89 * self.high;
            self.previous = raw;
            self.high = value;
            clipped += usize::from(raw.abs() > 0.985);
            if i == FRAME/2 - 1 { first_half_rails = clipped; }
            *dst = value;
        }
        self.frames.push_back(Frame::measure(pcm, last, first_half_rails, clipped));
        if self.frames.len() <= 2 * SIDE { return; }
        // Only check the second alignment around potentially limited sound.
        // Neither route shifts the source clock or replaces ordinary cues.
        if clipped > 0 && clipped <= FRAME / 8 { self.offset_until = self.elapsed + 3_000; }
        if self.elapsed < self.offset_until {
            if self.offset_frames.is_empty() {
                for i in 1..2*SIDE {
                    self.offset_frames.push_back(Frame::between(&self.frames[i-1], &self.frames[i]));
                }
            }
            self.offset_frames.push_back(Frame::between(&self.frames[2*SIDE-1], &self.frames[2*SIDE]));
            if self.offset_frames.len() > 2*SIDE {
                if let Some(p) = pulse(&self.offset_frames, self.elapsed-10) {
                    self.offset_recovery.observe(p, &self.history);
                }
                self.offset_frames.pop_front();
            }
        } else {
            self.offset_frames.clear();
        }
        if let Some(p) = pulse(&self.frames, self.elapsed) {
            self.recovery.observe(p, &self.history);
            if !p.limited { self.observe(p); }
        }
        self.frames.pop_front();
        self.elapsed += 20;
    }

    fn observe(&mut self, p: Pulse) {
        // Store only bounded pulse metadata. After a gap, flush first so
        // the preceding ten seconds are available for scoring.
        if self.active.as_ref().is_some_and(|t| p.peak > t.last.peak + 8 * 380) {
            self.flush();
        }
        while self.history.front().is_some_and(|old| p.peak - old.peak > 18_000) {
            self.history.pop_front();
        }
        self.history.push_back(p);
        if !remember(&mut self.peaks, p) { return; }
        // Longest matching suffix wins. Overlapping detections count once.
        let Some(hit) = (3..=self.peaks.len()).rev()
            .find_map(|n| train(&self.peaks[self.peaks.len() - n..])) else { return };
        if let Some(old) = self.active.as_mut().filter(|t| hit.first.start <= t.last.end) {
            if hit.first.peak <= old.first.peak {
                old.first = hit.first;
                old.count = hit.count;
            } else {
                old.count += self.peaks.iter().filter(|q| q.peak > old.last.peak).count();
            }
            old.last = hit.last;
            old.strength = old.strength.max(hit.strength);
            if hit.strongest.db > old.strongest.db { old.strongest = hit.strongest; }
        } else {
            self.flush();
            self.active = Some(hit);
        }
    }

    fn flush(&mut self) {
        let Some(hit) = self.active.take() else { return };
        let period = (hit.last.peak - hit.first.peak) / (hit.count - 1) as u64;
        // Long unbroken sequences often indicate music or machinery.
        if hit.count > 16 || hit.last.end - hit.first.start > 4_500 { return; }
        let (strength, detail) = salience(&hit, &self.history);
        self.cues.push(Cue {
            start_ms: hit.first.start, end_ms: hit.last.end, peak_ms: hit.strongest.peak,
            pulses: hit.count, strength,
            evidence: format!("{} pulses, mean spacing {period} ms, {detail}", hit.count),
        });
    }

    pub fn finish(mut self) -> Vec<Cue> {
        let length_ms = self.elapsed + (self.frames.len() - SIDE) as u64 * 20
            + (self.filled as u64 / 8);
        if self.filled > 0 {
            self.pending[self.filled..].fill(0);
            self.frame();
        }
        self.pending.fill(0);
        for _ in 0..SIDE { self.frame(); }
        self.flush();
        // Merge both alignments before choosing one event. Otherwise a
        // half-frame shift can swap the preferred peak of the same run.
        self.recovery.cues.append(&mut self.offset_recovery.cues);
        self.recovery.add_missing(&mut self.cues);
        self.cues.retain_mut(|cue| {
            cue.end_ms = cue.end_ms.min(length_ms);
            cue.peak_ms < cue.end_ms
        });
        self.cues
    }
}

// FFmpeg integration
use crate::{media, media_tools, project::Project};
use std::{
    io::Read,
    path::Path,
    process::Stdio,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

fn pcm(
    mut reader: impl Read,
    duration_ms: u64,
    stop: &AtomicBool,
    clock: &AtomicU64,
) -> Result<Vec<Cue>, String> {
    let mut detector = Detector::new();
    let mut bytes = [0u8; 32_768];
    let mut chunk = [0i16; 16_384];
    let mut carry = 0;
    let mut samples = 0;
    loop {
        media::process::check(stop)?;
        let n = match reader.read(&mut bytes[carry..]) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Read local PCM: {e}")),
            Ok(0) => break,
            Ok(n) => n + carry,
        };
        let pairs = n / 2;
        for (dst, pair) in chunk.iter_mut().zip(bytes[..n].chunks_exact(2)) {
            *dst = i16::from_le_bytes([pair[0], pair[1]]);
        }
        carry = n % 2;
        if carry != 0 {
            bytes[0] = bytes[n - 1];
        }
        samples += pairs as u64;
        if samples > duration_ms * 8 {
            return Err("Decoded audio exceeded the selected source clock.".into());
        }
        detector.push(&chunk[..pairs]);
        clock.store(samples / 8, Ordering::Relaxed);
    }
    if carry != 0 || samples == 0 {
        return Err("No complete audio stream was available for the scan.".into());
    }
    Ok(detector.finish())
}

/// Run on a background worker. Zero marks verification, then the callback
/// reports measured decoded source milliseconds. A short audio track can end
/// before video. Completion is signaled by the returned result.
pub fn scan(
    project: &Project,
    duration_ms: u64,
    stop: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<Vec<Cue>, String> {
    media::process::check(stop)?;
    if !super::is_local_path(&project.source) || !(1..=super::MAX_RECORDING_MS).contains(&duration_ms) {
        return Err("Choose a local recording up to 12 hours long.".into());
    }
    progress(0);
    let verified = project.audio_scan_identity(stop)?;
    media::process::check(stop)?;
    let mut cmd = media_tools::command("ffmpeg");
    if !super::is_local_path(Path::new(cmd.get_program())) {
        return Err("Choose a local FFmpeg executable.".into());
    }
    // Preserve the source timeline, including audio that starts after video.
    // first_pts adds initial silence, async maintains later timestamp gaps.
    let mut child = cmd
        .args(["-hide_banner", "-v", "error", "-xerror", "-nostdin", "-copyts", "-start_at_zero"])
        .args(media::LOCAL_INPUT)
        .arg("-i").arg(&verified.source)
        .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-af",
               "aresample=8000:async=1:first_pts=0", "-ac", "1", "-ar", "8000", "-t"])
        .arg(format!("{}.{:03}", duration_ms / 1000, duration_ms % 1000))
        .args(["-c:a", "pcm_s16le", "-f", "s16le", "pipe:1"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| format!("Start FFmpeg audio scan: {e}"))?;
    let out = child.stdout.take().expect("piped PCM");
    let err = child.stderr.take().expect("piped diagnostics");
    let clock = AtomicU64::new(0);
    let began = Instant::now();
    let result = thread::scope(|scope| {
        let audio = scope.spawn(|| pcm(out, duration_ms, stop, &clock));
        let diagnostics = scope.spawn(move || {
            let mut detail = Vec::new();
            let mut reader = err;
            let _ = reader.by_ref().take(4096).read_to_end(&mut detail);
            let _ = std::io::copy(&mut reader, &mut std::io::sink());
            String::from_utf8_lossy(&detail).trim().chars().take(400).collect::<String>()
        });
        let mut last = 0;
        let mut update = || {
            let ms = clock.load(Ordering::Relaxed);
            if ms > last {
                progress(ms);
                last = ms;
            }
        };
        let status = loop {
            update();
            if let Err(e) = media::process::check(stop) {
                break Err(e);
            }
            if began.elapsed() >= Duration::from_secs(3_600) {
                break Err("Local audio scan timed out after an hour.".into());
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => thread::sleep(Duration::from_millis(60)),
                Err(e) => break Err(format!("Check FFmpeg audio scan: {e}")),
            }
        };
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let status = status?;
        let cues = audio.join().map_err(|_| "Local audio analysis failed.")?;
        let detail = diagnostics.join().map_err(|_| "Cannot read FFmpeg diagnostics.")?;
        update();
        media::process::check(stop)?;
        if !status.success() {
            return Err(format!("Cannot decode the first audio track ({status}). {detail}"));
        }
        cues
    })?;
    verified.verify_preview_source()?;
    media::process::check(stop)?;
    Ok(result)
}

/// Prefer sustained runs with strong combined voicing, rhythmic and contrast
/// evidence. Keep the original cues available for broader manual review.
/// The points are uncalibrated. The returned subset stays in source order.
pub fn priority(cues: &[Cue], limit: usize) -> Vec<Cue> {
    use std::cmp::Reverse;
    let mut ranked: Vec<_> = cues.iter()
        .filter(|cue| cue.is_priority())
        .collect();
    ranked.sort_by_key(|c| (Reverse(c.strength), Reverse(c.pulses), c.peak_ms));
    ranked.truncate(limit);
    ranked.sort_by_key(|c| (c.start_ms, c.peak_ms));
    ranked.into_iter().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATTERN: [usize; 6] = [240, 440, 620, 860, 1080, 1280];

    // Synthetic excitation only, not a labeled recording or accuracy test.
    fn bursts(starts: &[usize], breath: f32, frequency: f32) -> Vec<i16> {
        let mut pcm = vec![0i16; 8 * (starts.last().copied().unwrap_or_default() + 320)];
        let mut seed = 47u32;
        for (k, start) in starts.iter().enumerate() {
            for j in 0..800 {
                let t = j as f32 / 8000.0;
                let envelope = (std::f32::consts::PI * j as f32 / 800.0).sin();
                let phase = std::f32::consts::TAU * t * (frequency + 3.0 * k as f32);
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                // More aspiration on the shoulders than at the voiced peak.
                let signal = phase.sin() + 0.45 * (2.0 * phase).sin()
                    + 0.32 * (3.0 * phase).sin() + breath * noise * (1.0 + 3.5 * (1.0 - envelope));
                pcm[start * 8 + j] = (signal * envelope * 10000.0) as i16;
            }
        }
        pcm
    }

    fn detect(samples: &[i16], step: usize) -> Vec<Cue> {
        let mut detector = Detector::new();
        for chunk in samples.chunks(step) { detector.push(chunk); }
        detector.finish()
    }

    #[test]
    fn irregular_voiced_bursts_keep_one_clock_across_chunk_sizes() {
        let x = bursts(&PATTERN, 0.25, 245.0);
        let found = detect(&x, x.len());
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].pulses >= 4);
        assert!(found[0].start_ms <= found[0].peak_ms && found[0].peak_ms < found[0].end_ms);
        assert!(found[0].end_ms <= x.len() as u64 / 8);
        for step in [1, 33, 159, 160, 161, 777] {
            assert_eq!(detect(&x, step), found);
        }
        let mut delayed = vec![0i16; 8_000];
        delayed.extend(&x);
        assert_eq!(detect(&delayed, 193)[0].peak_ms, 1_000 + found[0].peak_ms);
    }

    #[test]
    fn a_longer_matching_suffix_can_move_the_peak_earlier() {
        let mut d = Detector::new();
        for peak in [200, 500, 660, 840, 1_080] {
            d.observe(Pulse {
                start: peak - 40, end: peak + 40, peak,
                db: if peak == 200 { -12.0 } else { -18.0 },
                depth: 10.0, roughness: 0.6, voice: 0.5, pitch: 220.0, airy: true, limited: false,
            });
        }
        d.flush();
        assert_eq!(d.cues.len(), 1);
        let hit = &d.cues[0];
        assert_eq!((hit.start_ms, hit.peak_ms, hit.end_ms, hit.pulses), (160, 200, 1120, 5));
    }

    #[test]
    fn silence_isolated_noises_clipping_and_regular_tones_are_not_enough() {
        assert!(detect(&[0; 8000], 101).is_empty());
        assert!(detect(&bursts(&[240], 0.25, 245.0), 277).is_empty());
        assert!(detect(&bursts(&PATTERN, 0.0, 245.0), 93).is_empty());
        let steady = [240, 440, 640, 840, 1040, 1240];
        assert!(detect(&bursts(&steady, 0.25, 245.0), 259).is_empty());
        let clipped: Vec<_> = bursts(&PATTERN, 0.25, 245.0).into_iter()
            .map(|x| x.saturating_mul(14)).collect();
        assert!(detect(&clipped, 211).is_empty());
    }

    #[test]
    fn occasional_saturation_can_recover_a_loud_train_without_relabeling_clipping() {
        let test = |pitch, starts: &[usize], scale: f32, quiet: bool| {
            let mut samples = bursts(&PATTERN,0.25,245.);
            samples.extend(bursts(&PATTERN,0.25,245.));
            if quiet { for s in &mut samples { *s /= 4; } }
            let at = samples.len() as u64 / 8;
            samples.extend(bursts(starts,0.5,pitch).iter().map(|s|(*s as f32 * scale) as i16));
            let result = detect(&samples, 191);
            assert_eq!(result,detect(&samples, samples.len()));
            assert!(result.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));
            result.into_iter().filter(|c| c.peak_ms >= at && c.evidence.contains("partial clipping"))
                .collect::<Vec<_>>()
        };
        for pitch in [225., 325., 425.] {
            let found = test(pitch, &PATTERN, 2.2, true);
            assert_eq!(found.len(),1);
            assert!(found[0].is_priority() && found[0].evidence.contains("distortion"));
            assert!(test(pitch, &PATTERN, 2.2, false).is_empty());
            assert!(test(pitch, &PATTERN, 14., true).is_empty());
            assert!(test(pitch, &PATTERN[..3], 2.2, true).is_empty());
            assert!(test(pitch, &[240,440,640,840,1040,1240], 2.2, true).is_empty());
        }
    }

    #[test]
    fn off_grid_measurement_preserves_samples_and_source_clock() {
        let mut pcm = [0.; FRAME];
        pcm[130] = 1.;
        let a = Frame::measure(pcm, 0., 0, 1);
        let mut pcm = [0.; FRAME];
        pcm[30] = -1.;
        let b = Frame::measure(pcm, 0., 1, 1);
        let middle = Frame::between(&a, &b);
        assert_eq!((middle.pcm[50],middle.pcm[110]),(1.,-1.));
        assert_eq!((middle.first_half_rails,middle.rail_samples),(1,2));

        let mut x = bursts(&PATTERN,0.25,245.);
        x.extend(bursts(&PATTERN,0.25,245.));
        for v in &mut x { *v /= 4; }
        x.extend(bursts(&PATTERN,0.5,325.).iter().map(|s| (*s as f32 * 2.2) as i16));
        let recovered = |pcm: &[i16]| detect(pcm, 73).into_iter()
            .find(|c| c.evidence.contains("partial clipping")).unwrap();
        let hit = recovered(&x);
        let mut delayed = vec![0; FRAME/2];
        delayed.extend(x);
        let shifted = recovered(&delayed);
        assert!(shifted.peak_ms.abs_diff(hit.peak_ms + 10) <= 20, "{hit:?} {shifted:?}");
        assert!(shifted.peak_ms < shifted.end_ms && shifted.end_ms <= delayed.len() as u64 / 8);
    }

    #[test]
    fn a_recovered_interval_never_displaces_or_duplicates_an_ordinary_cue() {
        let cue = |start_ms| Cue { start_ms, peak_ms: start_ms + 300,
            end_ms: start_ms + 700, pulses: 5, strength: 103, evidence: String::new() };
        let mut ordinary = vec![cue(1500),cue(4600)];
        let mut recovery = Recovery::default();
        recovery.cues = vec![cue(2700),cue(2500),cue(0),cue(1300),cue(4600)];
        recovery.add_missing(&mut ordinary);
        assert_eq!(ordinary,vec![cue(0),cue(1500),cue(2500),cue(4600)]);
        let isolated: Vec<_> = bursts(&PATTERN,0.5,325.).into_iter()
            .map(|s| (s as f32 * 2.2) as i16).collect();
        assert!(detect(&isolated,701).iter().all(|c| !c.evidence.contains("partial clipping")));
    }

    #[test]
    fn truncated_oversized_or_cancelled_pcm_is_never_a_result() {
        let clock = AtomicU64::new(0);
        let stop = AtomicBool::new(false);
        assert!(pcm(&[0u8; 4097][..], 1000, &stop, &clock).is_err());
        assert!(pcm(&[0u8; 4096][..], 100, &stop, &clock).is_err());
        stop.store(true, Ordering::Relaxed);
        assert!(pcm(&[0u8; 4096][..], 1000, &stop, &clock).is_err());
    }

    #[test]
    fn delayed_track_stays_on_source_clock_and_respects_cancellation() {
        use std::io::Write;
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("delayed.mkv");
        let mut child = media_tools::command("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "color=black:s=32x32:d=4:r=10",
                   "-f", "s16le", "-ar", "8000", "-ac", "1", "-i", "pipe:0",
                   "-map", "0:v:0", "-map", "1:a:0", "-c:v", "ffv1",
                   "-af", "asetpts=PTS-STARTPTS+1/TB", "-c:a", "pcm_s16le"])
            .arg(&file)
            .stdin(Stdio::piped()).spawn().unwrap();
        let bytes: Vec<_> = bursts(&PATTERN, 0.25, 245.0).into_iter()
            .flat_map(i16::to_le_bytes).collect();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        assert!(child.wait().unwrap().success());
        let project = Project::new(&file, Vec::new()).unwrap();
        let stop = AtomicBool::new(false);
        let mut clock = Vec::new();
        let cues = scan(&project, 4_000, &stop, |ms| clock.push(ms)).unwrap();
        assert_eq!(clock[0], 0);
        assert!(clock.windows(2).all(|p| p[0] < p[1]));
        assert_eq!(clock.last(), Some(&2_600));
        assert_eq!(cues.len(), 1);
        assert!((1_200..1_350).contains(&cues[0].start_ms));
        let result = scan(&project, 4_000, &stop, |ms| {
            if ms > 0 { stop.store(true, Ordering::Relaxed); }
        });
        assert!(result.is_err());
        stop.store(false, Ordering::Relaxed);
        std::fs::write(&file, b"replacement source").unwrap();
        assert!(scan(&project, 4_000, &stop, |_| {}).is_err());
    }

    #[test]
    fn relative_contrast_and_brightness_can_outrank_a_long_speech_rhythm() {
        let score = |gain: f32, rise: f32, roughness: f32, count: u64| {
            let event = |i: u64| Pulse {
                start: i*200, peak:i*200+40, end:i*200+80, depth:14.0,
                db: gain-36.0+if i>=12 {rise} else {0.0}, roughness,
                pitch: 200.0, voice: 0.80, airy:true, limited:false,
            };
            let h = (0..12+count).map(event).collect();
            salience(&Train { first:event(12), last:event(11+count), strongest:event(12),
                count:count as usize, strength: 50+count as u32*6 }, &h).0
        };
        let bright = score(0.,15.,0.72,4);
        assert!(bright >= 96 && score(0.,2.,0.4,12)<96);
        assert_eq!(bright,score(-8.,15.,0.72,4));
        assert!(score(0.,15.,0.40,4) < bright);
    }

    #[test]
    fn high_priority_retains_chronology_and_does_not_drop_raw_data() {
        let raw: Vec<_> = [96, 67, 99, 110, 71].into_iter().enumerate().map(|(i, strength)| Cue {
            start_ms: i as u64 * 1000, end_ms: i as u64 * 1000 + 700, peak_ms: i as u64 * 1000 + 200,
            pulses: 6, strength, evidence: String::new(),
        }).collect();
        assert_eq!(priority(&raw, 2), raw[2..4]);
        assert_eq!(priority(&raw, 5).len(), 3);
        assert_eq!(raw.len(), 5);
    }
}
