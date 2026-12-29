//! Opt-in normalized export QA. Measure the decoded AAC output, not the
//! pre-encoder filter target. Keep creative dialogue dynamics; flag misses.
use super::{seconds, LOCAL_INPUT};
use crate::{analysis::bounded_capture, media_tools};
use serde_json::{json, Value};
use std::{path::Path, sync::atomic::AtomicBool, time::Duration};

const TARGET_I: f64 = -16.0;
const FILTER_TP: f64 = -3.0; // one dB initial AAC overshoot allowance
const MAX_OUTPUT_TP: f64 = -2.0;
const MIN_ACCEPTABLE_I: f64 = -19.0;
const MAX_ACCEPTABLE_I: f64 = -13.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioStatus {
    WithinTarget,
    NeedsLoudnessReview,
    Silent,
    NoAudio,
}
#[derive(Clone, Debug, PartialEq)]
pub struct AudioReview {
    pub status: AudioStatus,
    pub integrated_lufs: Option<f64>,
    pub true_peak_dbtp: Option<f64>,
    pub loudness_range_lu: Option<f64>,
    pub corrected_aac_overshoot: bool,
    pub processing: &'static str,
}
impl AudioReview {
    pub fn value(&self) -> Value {
        let status = match self.status {
            AudioStatus::WithinTarget => "within_target",
            AudioStatus::NeedsLoudnessReview => "needs_loudness_review",
            AudioStatus::Silent => "silent",
            AudioStatus::NoAudio => "no_audio",
        };
        json!({
            "status":status,
            "integrated_lufs": self.integrated_lufs,
            "true_peak_dbtp": self.true_peak_dbtp,
            "loudness_range_lu":self.loudness_range_lu,
            "target_integrated_lufs": TARGET_I,
            "accepted_integrated_lufs":[MIN_ACCEPTABLE_I,MAX_ACCEPTABLE_I],
            "max_true_peak_dbtp":MAX_OUTPUT_TP,
            "corrected_aac_overshoot":self.corrected_aac_overshoot,
            "processing":self.processing,
            "review_dynamics":self.loudness_range_lu.is_some_and(|v|v>12.0),
        })
    }
    pub(super) fn peak_over_limit(&self) -> bool {
        self.true_peak_dbtp.is_some_and(|v| v > MAX_OUTPUT_TP)
    }
}

/// Initial conservative filter. Additional gain reduction is only used after
/// measuring a genuine encoded overshoot. It does not alter the LRA target.
pub(super) fn normalize_filter(attenuation_db: f64) -> String {
    let base = format!("loudnorm=I={TARGET_I}:TP={FILTER_TP}:LRA=11");
    if attenuation_db > 0.0 {
        format!("{base},volume=-{attenuation_db:.2}dB")
    } else {
        base
    }
}

#[derive(Clone, Debug)]
pub(super) struct AudioPlan {
    pub filter: Option<String>,
    pub processing: &'static str,
}
fn plan_from_measurement(review: &AudioReview) -> AudioPlan {
    if review.integrated_lufs.is_some() {
        AudioPlan {
            filter: Some(normalize_filter(0.0)),
            processing: "loudnorm",
        }
    } else if let Some(peak) = review.true_peak_dbtp.filter(|v| *v > FILTER_TP) {
        AudioPlan {
            filter: Some(format!("volume=-{:.2}dB", peak - FILTER_TP)),
            processing: "peak_only",
        }
    } else {
        AudioPlan {
            filter: None,
            processing: "preserved_unmeasurable",
        }
    }
}
/// Analyze only the selected source audio range. Silence and gated/unmeasurable
/// LUFS cannot safely enter loudnorm (short silent inputs may produce NaN).
pub(super) fn plan_source(
    source: &Path,
    start_ms: u64,
    end_ms: u64,
    stop: &AtomicBool,
) -> Result<AudioPlan, String> {
    if start_ms >= end_ms || end_ms - start_ms > crate::project::MAX_CLIP_MS {
        return Err("Invalid audio source range".into());
    }
    let review = measure_interval(source, Some((start_ms, end_ms)), stop)?;
    Ok(plan_from_measurement(&review))
}

fn read_metric(v: &Value, key: &str, allow_silence: bool) -> Result<Option<f64>, String> {
    let s = v[key]
        .as_str()
        .ok_or_else(|| format!("Missing audio measurement {key}"))?;
    let n = s
        .parse::<f64>()
        .map_err(|_| format!("Invalid audio measurement {key}"))?;
    if n == f64::NEG_INFINITY && allow_silence {
        return Ok(None);
    }
    if !n.is_finite() {
        return Err(format!("Invalid audio measurement {key}"));
    }
    Ok(Some(n))
}
fn parse_measurement(log: &[u8]) -> Result<AudioReview, String> {
    let text = String::from_utf8_lossy(log);
    let end = text.rfind('}').ok_or("No encoded audio measurement")?;
    let start = text[..=end]
        .rfind('{')
        .ok_or("No encoded audio measurement")?;
    let v: Value = serde_json::from_str(&text[start..=end])
        .map_err(|_| "Invalid encoded audio measurement JSON")?;
    let i = read_metric(&v, "input_i", true)?;
    let tp = read_metric(&v, "input_tp", true)?;
    let lra = read_metric(&v, "input_lra", true)?;
    if i.is_some_and(|v| !(-200.0..=30.0).contains(&v))
        || tp.is_some_and(|v| !(-200.0..=30.0).contains(&v))
        || lra.is_some_and(|v| !(0.0..=200.0).contains(&v))
        || (i.is_some() && tp.is_none())
    {
        return Err("Inconsistent encoded audio measurement".into());
    }
    let status = if i.is_none() && tp.is_none() {
        AudioStatus::Silent
    } else if i.is_some_and(|v| (MIN_ACCEPTABLE_I..=MAX_ACCEPTABLE_I).contains(&v))
        && tp.is_some_and(|v| v <= MAX_OUTPUT_TP)
    {
        AudioStatus::WithinTarget
    } else {
        AudioStatus::NeedsLoudnessReview
    };
    Ok(AudioReview {
        status,
        integrated_lufs: i,
        true_peak_dbtp: tp,
        loudness_range_lu: lra,
        corrected_aac_overshoot: false,
        processing: "measurement_only",
    })
}

/// Local read-only measurement for an already encoded, short draft clip.
/// The loudnorm JSON input fields measure decoded output, not a newly normalized
/// file. No media is saved or played, and no network protocols are accepted.
pub fn measure(path: &Path) -> Result<AudioReview, String> {
    measure_controlled(path, &AtomicBool::new(false))
}

pub(super) fn measure_controlled(path: &Path, stop: &AtomicBool) -> Result<AudioReview, String> {
    let path = super::source_path(path)?;
    if !crate::analysis::is_local_path(&path)
        || super::probe_controlled(&path, stop)?.duration_ms > crate::project::MAX_CLIP_MS + 1000
    {
        return Err("Audio measurement requires a short local draft export.".into());
    }
    measure_interval(&path, None, stop)
}

fn measure_interval(
    path: &Path,
    interval: Option<(u64, u64)>,
    stop: &AtomicBool,
) -> Result<AudioReview, String> {
    let path = super::source_path(path)?;
    if !crate::analysis::is_local_path(&path) {
        return Err("Audio measurement requires a local file.".into());
    }
    let mut probe = media_tools::command("ffprobe");
    probe
        .args(["-v", "error"])
        .args(LOCAL_INPUT)
        .args([
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=index",
            "-of",
            "json",
            "-i",
        ])
        .arg(&path);
    let (out, _) = bounded_capture(&mut probe, Duration::from_secs(20), stop)?;
    let v: Value = serde_json::from_slice(&out).map_err(|_| "Invalid audio stream metadata")?;
    if v["streams"]
        .as_array()
        .ok_or("Missing audio stream metadata")?
        .is_empty()
    {
        return Ok(AudioReview {
            status: AudioStatus::NoAudio,
            integrated_lufs: None,
            true_peak_dbtp: None,
            loudness_range_lu: None,
            corrected_aac_overshoot: false,
            processing: "measurement_only",
        });
    }
    let mut scan = media_tools::command("ffmpeg");
    scan.args([
        "-hide_banner",
        "-nostats",
        "-nostdin",
        "-threads",
        "1",
        "-filter_threads",
        "1",
    ])
    .args(LOCAL_INPUT);
    if let Some((start, _)) = interval {
        scan.arg("-ss").arg(seconds(start));
    }
    scan.arg("-i")
        .arg(&path)
        .args(["-map", "0:a:0", "-vn", "-sn", "-dn"]);
    let measurement = "loudnorm=I=-16:TP=-2:LRA=11:print_format=json";
    let filter = if let Some((start, end)) = interval {
        let duration = seconds(end - start);
        scan.args(["-t", &duration]);
        format!("atrim=start=0:end={duration},asetpts=PTS-STARTPTS,{measurement}")
    } else {
        measurement.into()
    };
    scan.args(["-af", &filter, "-f", "null", "-"]);
    let (_, err) = bounded_capture(&mut scan, Duration::from_secs(180), stop)?;
    parse_measurement(&err)
}

/// One bounded retry from the original selected source audio, not the already
/// compressed AAC. Copy the previously rendered video stream byte-for-byte at
/// packet level. Existing output paths are never overwritten.
#[allow(clippy::too_many_arguments)]
pub(super) fn correct_overshoot(
    encoded: &Path,
    source: &Path,
    start_ms: u64,
    end_ms: u64,
    destination: &Path,
    first: &AudioReview,
    plan: &AudioPlan,
    stop: &AtomicBool,
) -> Result<AudioReview, String> {
    let peak = first
        .true_peak_dbtp
        .ok_or("No measurable encoded true peak")?;
    let attenuation = (peak - MAX_OUTPUT_TP + 0.5).max(0.0);
    if !(0.0..=6.0).contains(&attenuation) {
        return Err(
            "Encoded audio peak needs manual review; automatic correction would be excessive."
                .into(),
        );
    }
    let gain = format!("volume=-{attenuation:.2}dB");
    let filter = plan
        .filter
        .as_ref()
        .map(|f| format!("{f},{gain}"))
        .unwrap_or(gain);
    let mut command = media_tools::command("ffmpeg");
    command
        .args([
            "-v",
            "error",
            "-nostdin",
            "-threads",
            "1",
            "-filter_threads",
            "1",
        ])
        .args(LOCAL_INPUT)
        .arg("-i")
        .arg(encoded)
        .args(LOCAL_INPUT)
        .arg("-ss")
        .arg(seconds(start_ms))
        .arg("-i")
        .arg(source)
        .arg("-t")
        .arg(seconds(end_ms - start_ms))
        .args([
            "-map",
            "0:V:0",
            "-map",
            "1:a:0",
            "-sn",
            "-dn",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-af",
            &filter,
            "-ar",
            "48000",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
            "-y",
        ])
        .arg(destination);
    bounded_capture(&mut command, Duration::from_secs(180), stop)?;
    let mut final_review = measure_controlled(destination, stop)?;
    if final_review.peak_over_limit()
        || matches!(
            final_review.status,
            AudioStatus::NoAudio | AudioStatus::Silent
        )
    {
        return Err(format!("Encoded AAC still exceeds the -2 dBTP ceiling after one audio-only correction ({:?}); no export finalized.",final_review.true_peak_dbtp));
    }
    final_review.corrected_aac_overshoot = true;
    final_review.processing = if plan.filter.is_none() {
        "peak_only"
    } else {
        plan.processing
    };
    Ok(final_review)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(i: &str, tp: &str, lra: &str) -> Vec<u8> {
        format!("log\n{{\"input_i\":\"{i}\",\"input_tp\":\"{tp}\",\"input_lra\":\"{lra}\",\"output_i\":\"-16\"}}\n").into_bytes()
    }
    #[test]
    fn encoded_peak_and_loudness_acceptance_not_preencoder_target() {
        let good = parse_measurement(&response("-17.25", "-2.1", "15")).unwrap();
        assert_eq!(good.status, AudioStatus::WithinTarget);
        assert_eq!(good.value()["review_dynamics"], true);
        let overshoot = parse_measurement(&response("-17.25", "-1.51", "15")).unwrap();
        assert!(overshoot.peak_over_limit());
        assert_eq!(overshoot.status, AudioStatus::NeedsLoudnessReview);
        let quiet = parse_measurement(&response("-23.5", "-3.2", "16")).unwrap();
        assert_eq!(quiet.status, AudioStatus::NeedsLoudnessReview);
        assert!(!quiet.peak_over_limit());
        assert_eq!(normalize_filter(0.0), "loudnorm=I=-16:TP=-3:LRA=11");
        assert!(normalize_filter(0.99).ends_with("volume=-0.99dB"));
    }
    #[test]
    fn actual_audio_only_retry_preserves_video_and_measures_encoded_peak() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.mp4");
        let mut create = media_tools::command("ffmpeg");
        create
            .args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=64x64:r=25:d=4",
                "-f",
                "lavfi",
                "-i",
                "aevalsrc=0.95*sin(2*PI*997*t):s=48000:d=4",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-threads",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&source);
        bounded_capture(
            &mut create,
            Duration::from_secs(20),
            &AtomicBool::new(false),
        )
        .unwrap();
        let first = measure(&source).unwrap();
        assert!(first.peak_over_limit());
        let corrected = root.path().join("corrected.mp4");
        let qa = correct_overshoot(
            &source,
            &source,
            0,
            4000,
            &corrected,
            &first,
            &plan_from_measurement(&first),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(qa.corrected_aac_overshoot);
        assert!(qa.true_peak_dbtp.unwrap() <= MAX_OUTPUT_TP);
        let video_hash = |path: &Path| {
            let mut cmd = media_tools::command("ffmpeg");
            cmd.args(["-v", "error", "-nostdin"])
                .args(LOCAL_INPUT)
                .arg("-i")
                .arg(path)
                .args([
                    "-map", "0:V:0", "-c:v", "copy", "-an", "-f", "hash", "-hash", "sha256", "-",
                ]);
            bounded_capture(&mut cmd, Duration::from_secs(20), &AtomicBool::new(false))
                .unwrap()
                .0
        };
        assert_eq!(video_hash(&source), video_hash(&corrected));
        assert_eq!(
            super::super::probe(&source).unwrap().duration_ms,
            super::super::probe(&corrected).unwrap().duration_ms
        );
    }
    #[test]
    fn selected_interval_before_delayed_audio_remains_empty() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("delayed.mp4");
        let mut cmd = media_tools::command("ffmpeg");
        cmd.args([
            "-v",
            "error",
            "-nostdin",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=64x64:r=10:d=4",
            "-itsoffset",
            "2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=1.5",
            "-c:v",
            "libx264",
            "-c:a",
            "aac",
            "-threads",
            "1",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&source);
        bounded_capture(&mut cmd, Duration::from_secs(20), &AtomicBool::new(false)).unwrap();
        let plan = plan_source(&source, 0, 1000, &AtomicBool::new(false)).unwrap();
        assert!(
            plan.filter.is_none(),
            "later audio must not enter the selected-range preflight"
        );
        let export = root.path().join("before-audio.mp4");
        super::super::ExportSource::open(&source)
            .unwrap()
            .export_with_audio(&export, 0, 1000, false, super::super::AudioMode::Normalize)
            .unwrap();
        let inspected = measure(&export).unwrap();
        assert!(matches!(
            inspected.status,
            AudioStatus::NoAudio | AudioStatus::Silent
        ));
    }
    #[test]
    fn actual_no_audio_and_silent_tracks_report_distinct_states() {
        let root = tempfile::tempdir().unwrap();
        for (file, silent) in [("no-audio.mp4", false), ("silence.mp4", true)] {
            let path = root.path().join(file);
            let mut cmd = media_tools::command("ffmpeg");
            cmd.args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=64x64:r=10:d=1",
            ]);
            if silent {
                cmd.args([
                    "-f",
                    "lavfi",
                    "-i",
                    "anullsrc=r=48000:cl=mono:d=1",
                    "-c:a",
                    "aac",
                ]);
            }
            cmd.args(["-c:v", "libx264", "-threads", "1", "-pix_fmt", "yuv420p"])
                .arg(&path);
            bounded_capture(&mut cmd, Duration::from_secs(20), &AtomicBool::new(false)).unwrap();
            let review = measure(&path).unwrap();
            assert_eq!(
                review.status,
                if silent {
                    AudioStatus::Silent
                } else {
                    AudioStatus::NoAudio
                }
            );
            assert!(!review.peak_over_limit());
            let out = root.path().join(format!("normalized-{file}"));
            super::super::ExportSource::open(&path)
                .unwrap()
                .export_with_audio(&out, 0, 1000, false, super::super::AudioMode::Normalize)
                .unwrap();
            assert_eq!(measure(&out).unwrap().status, review.status);
        }
    }
    #[test]
    fn silence_and_unmeasurable_data_are_not_normalized_success() {
        let silent = parse_measurement(&response("-inf", "-inf", "0")).unwrap();
        assert_eq!(silent.status, AudioStatus::Silent);
        assert!(silent.integrated_lufs.is_none());
        assert!(plan_from_measurement(&silent).filter.is_none());
        let gated = parse_measurement(&response("-inf", "-40", "0")).unwrap();
        assert_eq!(gated.status, AudioStatus::NeedsLoudnessReview);
        assert!(plan_from_measurement(&gated).filter.is_none());
        let transient = parse_measurement(&response("-inf", "-0.5", "0")).unwrap();
        assert_eq!(
            plan_from_measurement(&transient).filter.as_deref(),
            Some("volume=-2.50dB")
        );
        assert!(parse_measurement(&response("nan", "-2", "0")).is_err());
        assert!(parse_measurement(&response("1e999", "-2", "0")).is_err());
        assert!(parse_measurement(&response("-16", "1e100", "0")).is_err());
        assert!(parse_measurement(&response("-16", "-2", "-1")).is_err());
        assert!(parse_measurement(&response("-16", "-inf", "0")).is_err());
    }
}
