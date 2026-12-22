use std::process::{Command, Stdio};

pub fn run() -> Result<(), String> {
    for program in ["ffmpeg", "ffprobe"] {
        let report = inspect(program, "-version")?;
        let prefix = format!("{program} version ");
        let version = report
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .and_then(|line| line.split_whitespace().next())
            .ok_or_else(|| format!("{program} did not report a recognizable version."))?;
        println!("{program} {version}");
    }

    let report = inspect("ffmpeg", "-encoders")?;
    for (kind, encoder) in [('V', "libx264"), ('A', "aac")] {
        let available = report.lines().any(|line| {
            let mut fields = line.split_whitespace();
            fields.next().is_some_and(|flags| flags.starts_with(kind))
                && fields.next() == Some(encoder)
        });
        if !available {
            return Err(format!(
                "FFmpeg is missing the {encoder} encoder. Install an FFmpeg build with libx264 and AAC, then put it on PATH."
            ));
        }
    }

    println!("Export encoders available: libx264 and AAC.");
    Ok(())
}

fn inspect(program: &str, argument: &str) -> Result<String, String> {
    let output = Command::new(program)
        .args(["-hide_banner", argument])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Run {program}: {error}. Install FFmpeg and check your PATH."))?;
    if !output.status.success() {
        return Err(format!(
            "{program} {argument} failed ({}). Check your FFmpeg installation.",
            output.status
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| format!("{program} returned an unreadable diagnostic report."))
}
