use crate::{
    media::{source_path, LOCAL_INPUT},
    project::{Role, Select},
};
use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
};

const SAMPLE_RATE: u32 = 8_000;
const WINDOW_MS: u64 = 500;
const BEFORE_MS: u64 = 8_000;
const AFTER_MS: u64 = 14_000;
const MAX_MOMENTS: usize = 12;

/// Find editable review ranges around local audio activity changes.
/// Audio energy alone cannot establish that a moment is worth publishing.
pub fn suggest(path: &Path, duration_ms: u64) -> Result<Vec<Select>, String> {
    if !(1..=604_800_000).contains(&duration_ms) {
        return Err("Audio analysis requires a source duration of up to seven days.".into());
    }
    let path = source_path(path)?;
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin"])
        .args(LOCAL_INPUT)
        .arg("-i")
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-af",
            "aresample=8000:async=1:first_pts=0",
            "-ac",
            "1",
            "-ar",
            "8000",
            "-f",
            "s16le",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Start audio analysis: {error}"))?;

    let mut audio = child.stdout.take().expect("piped audio");
    let result = audio_peaks(&mut audio, duration_ms);
    drop(audio);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child
        .wait()
        .map_err(|error| format!("Wait for audio analysis: {error}"))?;
    let mut peaks = result.map_err(|error| format!("Read audio: {error}"))?;
    if !status.success() {
        return Err("Could not decode the first audio track. Choose footage with readable audio, or add selects manually.".into());
    }

    peaks.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut ranges = Vec::new();
    for (_, at) in peaks {
        let start = at.saturating_sub(BEFORE_MS);
        let end = (at + AFTER_MS).min(duration_ms);
        if ranges.iter().any(|&(from, to)| start < to && end > from) {
            continue;
        }
        ranges.push((start, end));
        if ranges.len() == MAX_MOMENTS {
            break;
        }
    }
    ranges.sort_unstable();
    ranges
        .into_iter()
        .enumerate()
        .map(|(index, (start, end))| {
            Select::new(
                format!("Audio moment {}", index + 1),
                Role::Clip,
                start,
                end,
            )
        })
        .collect()
}

fn audio_peaks(input: &mut impl Read, duration_ms: u64) -> std::io::Result<Vec<(f64, u64)>> {
    let mut bytes = [0; SAMPLE_RATE as usize];
    let mut at = 0;
    let mut baseline = None;
    let mut peaks = Vec::new();
    loop {
        let mut used = 0;
        while used < bytes.len() {
            match input.read(&mut bytes[used..]) {
                Ok(0) => break,
                Ok(count) => used += count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
        if used < 2 {
            break;
        }
        if at < duration_ms {
            let sum: f64 = bytes[..used]
                .chunks_exact(2)
                .map(|sample| {
                    let value = f64::from(i16::from_le_bytes([sample[0], sample[1]])) / 32768.0;
                    value * value
                })
                .sum();
            let level = (sum / (used / 2) as f64).sqrt();
            let nearby: f64 = baseline.unwrap_or(level);
            // Ignore quiet noise and require meaningful contrast to the preceding audio.
            if level > 0.018 && level - nearby > 0.012 && level > nearby * 1.35 {
                let score = (level - nearby) * (level / nearby.max(0.018)).min(4.0);
                peaks.push((score, at));
            }
            baseline = Some(nearby * 0.92 + level * 0.08);
            at += WINDOW_MS;
        }
    }
    Ok(peaks)
}
