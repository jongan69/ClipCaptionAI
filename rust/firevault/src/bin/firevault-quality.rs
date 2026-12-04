use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    path::PathBuf,
    process::Command,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Correction {
    brightness: f64,
    contrast: f64,
    saturation: f64,
    gamma: f64,
    input_profile: String,
    decision: String,
    notes: String,
}
impl Correction {
    fn validate(&self) -> Result<()> {
        for (v, min, max) in [
            (self.brightness, -0.2, 0.2),
            (self.contrast, 0.5, 1.5),
            (self.saturation, 0., 2.),
            (self.gamma, 0.5, 2.),
        ] {
            if !v.is_finite() || v < min || v > max {
                return Err("Correction outside supported range".into());
            }
        }
        if self.input_profile != "rec709" {
            return Err(
                "Confirm SDR Rec.709 first; log/HDR normalization is not implemented".into(),
            );
        }
        if !["draft", "needs-work", "accepted"].contains(&self.decision.as_str())
            || self.notes.len() > 1000
        {
            return Err("Invalid review decision or notes".into());
        }
        if self.decision == "accepted" && self.notes.trim().is_empty() {
            return Err("Explain what was visually checked before accepting".into());
        }
        Ok(())
    }
    fn filter(&self) -> String {
        format!(
            "eq=brightness={}:contrast={}:saturation={}:gamma={}",
            self.brightness, self.contrast, self.saturation, self.gamma
        )
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    action: String,
    source: Option<PathBuf>,
    output: Option<PathBuf>,
    seconds: Option<f64>,
    correction: Option<Correction>,
}
#[derive(Deserialize, Serialize)]
struct Video {
    width: Option<u32>,
    height: Option<u32>,
    codec_name: Option<String>,
    pix_fmt: Option<String>,
    color_space: Option<String>,
    color_transfer: Option<String>,
    color_primaries: Option<String>,
    color_range: Option<String>,
}
#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
}
#[derive(Deserialize)]
struct Probe {
    streams: Vec<Video>,
    format: Option<Format>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    seconds: f64,
    dark_fraction: f64,
    bright_fraction: f64,
    mean_luma: f64,
}
fn command(program: &str, args: &[String]) -> Result<Vec<u8>> {
    let output = Command::new(program).args(args).output()?;
    if !output.status.success() {
        return Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr)
                .chars()
                .take(700)
                .collect::<String>()
        )
        .into());
    }
    Ok(output.stdout)
}
fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}
fn frame(source: &str, seconds: f64, filter: &str, output: &[&str]) -> Result<Vec<u8>> {
    let mut a = args(&[
        "-nostdin",
        "-v",
        "error",
        "-threads",
        "1",
        "-filter_threads",
        "1",
        "-ss",
        &seconds.to_string(),
        "-i",
        source,
        "-frames:v",
        "1",
        "-an",
        "-vf",
        filter,
        "-threads",
        "1",
    ]);
    a.extend(args(output));
    command("ffmpeg", &a)
}
fn analyze(source: &str) -> Result<serde_json::Value> {
    let bytes = command(
        "ffprobe",
        &args(&[
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,codec_name,pix_fmt,color_space,color_transfer,color_primaries,color_range:format=duration",
            "-of",
            "json",
            source,
        ]),
    )?;
    let p: Probe = serde_json::from_slice(&bytes)?;
    let video = p.streams.first().ok_or("No video stream")?;
    let duration: f64 = p
        .format
        .and_then(|f| f.duration)
        .ok_or("Missing duration")?
        .parse()?;
    if !duration.is_finite() || duration <= 0. {
        return Err("Invalid duration".into());
    }
    let mut samples = Vec::new();
    for fraction in [0.1, 0.5, 0.9] {
        let seconds = (duration * fraction).min((duration - 1.).max(0.));
        let rgb = frame(
            source,
            seconds,
            "scale=320:180",
            &["-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"],
        )?;
        if rgb.len() != 320 * 180 * 3 {
            return Err("Incomplete sampled frame".into());
        }
        let mut dark = 0.;
        let mut bright = 0.;
        let mut total = 0.;
        for pixel in rgb.as_chunks::<3>().0 {
            let luma = 0.2126 * f64::from(pixel[0])
                + 0.7152 * f64::from(pixel[1])
                + 0.0722 * f64::from(pixel[2]);
            total += luma;
            if luma < 8. {
                dark += 1.;
            }
            if luma > 247. {
                bright += 1.;
            }
        }
        samples.push(Sample {
            seconds,
            dark_fraction: dark / 57600.,
            bright_fraction: bright / 57600.,
            mean_luma: total / 57600.,
        });
    }
    let mut flags = vec!["human-review-required"];
    if samples.iter().any(|s| s.dark_fraction > 0.25) {
        flags.push("large-dark-areas");
    }
    if samples.iter().any(|s| s.bright_fraction > 0.10) {
        flags.push("large-bright-areas");
    }
    match video.color_transfer.as_deref() {
        Some("smpte2084" | "arib-std-b67") => flags.push("hdr-transform-required"),
        Some("bt709") => flags.push("verify-picture-profile-even-with-bt709-tags"),
        _ => flags.push("input-profile-unverified"),
    }
    Ok(
        serde_json::json!({"video":video,"duration":duration,"samples":samples,"flags":flags,
        "coverage":"Three sampled frames only; not a whole-clip approval or a sensor-clipping diagnosis","algorithmVersion":1}),
    )
}
fn run() -> Result<()> {
    let mut input = String::new();
    io::stdin().take(16385).read_to_string(&mut input)?;
    if input.len() > 16384 {
        return Err("Request too large".into());
    }
    let r: Request = serde_json::from_str(&input)?;
    if let Some(c) = &r.correction {
        c.validate()?;
    }
    let result = if r.action == "validate" {
        serde_json::to_value(r.correction.ok_or("Missing correction")?)?
    } else {
        let source = r.source.ok_or("Missing source")?;
        let before = fs::metadata(&source)?;
        let name = source.to_str().ok_or("Invalid source path")?;
        let result = match r.action.as_str() {
            "analyze" => analyze(name)?,
            "preview" => {
                let seconds = r.seconds.ok_or("Missing frame time")?;
                if !seconds.is_finite() || seconds < 0. {
                    return Err("Invalid frame time".into());
                }
                let output = r.output.ok_or("Missing output")?;
                let mut filter = "scale=960:-2".to_string();
                if let Some(c) = r.correction {
                    filter.push(',');
                    filter.push_str(&c.filter());
                }
                frame(
                    name,
                    seconds,
                    &filter,
                    &[
                        "-q:v",
                        "3",
                        "-n",
                        output.to_str().ok_or("Invalid output path")?,
                    ],
                )?;
                if fs::metadata(&output)?.len() == 0 {
                    return Err("Empty preview".into());
                }
                serde_json::json!({"preview":true})
            }
            _ => return Err("Unsupported action".into()),
        };
        let after = fs::metadata(&source)?;
        if before.len() != after.len() || before.modified()? != after.modified()? {
            return Err("Source changed during quality processing".into());
        }
        result
    };
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn correction() -> Correction {
        Correction {
            brightness: 0.,
            contrast: 1.,
            saturation: 1.,
            gamma: 1.,
            input_profile: "rec709".into(),
            decision: "draft".into(),
            notes: String::new(),
        }
    }
    #[test]
    fn rejects_guessed_transforms_and_invalid_controls() {
        let mut c = correction();
        c.input_profile = "dlog".into();
        assert!(c.validate().is_err());
        c = correction();
        c.gamma = f64::NAN;
        assert!(c.validate().is_err());
        c = correction();
        c.saturation = 3.;
        assert!(c.validate().is_err());
    }
    #[test]
    fn accepting_requires_review_evidence() {
        let mut c = correction();
        c.decision = "accepted".into();
        assert!(c.validate().is_err());
        c.notes = "Checked selected frames, shadows and skin".into();
        assert!(c.validate().is_ok());
        assert!(c.filter().contains("saturation=1"));
    }
}
