//! Cancellable local FFmpeg / FFprobe work. Reader threads drain both pipes while
//! the owner polls the child. No process handles or callbacks escape this call.
use std::{
    io::{self, BufRead, BufReader, Read},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

pub(crate) fn check(stop: &AtomicBool) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        Err("Cancelled.".into())
    } else {
        Ok(())
    }
}

/// The estimate refers only to the current measured phase. Encoding can run
/// ahead of the requested range and still have muxing or verification to do.
pub fn progress_text(done: u64, total: u64, elapsed: Duration) -> String {
    if total == 0 || done == 0 {
        return "Estimating…".into();
    }
    if done >= total {
        return "Finishing…".into();
    }
    let percent = (100 * u128::from(done) / u128::from(total)).min(99);
    if elapsed < Duration::from_secs(1) || percent < 2 {
        return format!("{percent}% · estimating…");
    }
    let seconds = (elapsed.as_secs_f64() * (total - done) as f64 / done as f64).ceil() as u64;
    if seconds >= 120 {
        format!("{percent}% · about {} min left", seconds.div_ceil(60))
    } else {
        format!("{percent}% · about {seconds} s left")
    }
}

// FFmpeg's legacy out_time_ms field is also in microseconds. Use only
// out_time_us, excluding N/A, negative pre-roll, and diagnostic lines.
pub(crate) fn output_ms(line: &str) -> Option<u64> {
    Some(line.strip_prefix("out_time_us=")?.parse::<u64>().ok()? / 1000)
}

fn read_pipe(pipe: impl Read, limit: u64, clock: Option<&AtomicU64>) -> io::Result<Vec<u8>> {
    let mut reader = BufReader::new(pipe.take(limit + 1));
    let mut data = Vec::new();
    if let Some(clock) = clock {
        for line in reader.by_ref().lines() {
            if let Some(ms) = output_ms(&line?) {
                clock.fetch_max(ms, Ordering::Relaxed);
            }
        }
    } else {
        reader.read_to_end(&mut data)?;
    }
    if reader.get_ref().limit() == 0 {
        return Err(io::Error::other("Tool output exceeded the size limit"));
    }
    Ok(data)
}

/// For binary/JSON output pass None. For a file encode add "-progress pipe:1"
/// and pass a callback receiving strictly increasing media times in milliseconds.
pub fn capture(
    command: &mut Command,
    program: &str,
    stop: &AtomicBool,
    timeout: Duration,
    mut progress: Option<&mut dyn FnMut(u64)>,
) -> Result<Vec<u8>, String> {
    check(stop)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Cannot start {program}: {e}"))?;
    let out = child.stdout.take().expect("piped stdout");
    let err = child.stderr.take().expect("piped stderr");
    let clock = AtomicU64::new(0);
    let timer = progress.is_some().then_some(&clock);
    let began = Instant::now();
    thread::scope(|scope| {
        // FFprobe may report a million frame timestamps for an OTIO export.
        let limit = if timer.is_some() { 4 } else { 128 } * 1024 * 1024;
        let stdout = scope.spawn(move || read_pipe(out, limit, timer));
        let stderr = scope.spawn(move || read_pipe(err, 4 * 1024 * 1024, None));
        let mut last = 0;
        let mut update = || {
            let ms = clock.load(Ordering::Relaxed);
            if ms > last {
                last = ms;
                if let Some(report) = progress.as_mut() {
                    report(ms);
                }
            }
        };
        let result = loop {
            update();
            if let Err(e) = check(stop) {
                break Err(e);
            }
            if began.elapsed() >= timeout {
                break Err(format!("{program} timed out after {} s.", timeout.as_secs()));
            }
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => thread::sleep(Duration::from_millis(25)),
                Err(e) => break Err(format!("Cannot check {program}: {e}")),
            }
        };
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let status = result?;
        let out = stdout.join().map_err(|_| "Reading tool output failed.")?
            .map_err(|e| format!("Read {program} output: {e}"))?;
        let err = stderr.join().map_err(|_| "Reading tool diagnostics failed.")?
            .map_err(|e| format!("Read {program} diagnostics: {e}"))?;
        update();
        check(stop)?;
        // FFplay sometimes returns success after decoder/device errors, even
        // at -loglevel error. Its terminal clear sequence is not a diagnostic.
        let log = String::from_utf8_lossy(&err).replace("\x1b[2K", "");
        if !status.success() || (program == "ffplay" && !log.trim().is_empty()) {
            let detail: String = log.trim().chars().take(800).collect();
            return Err(format!("{program} failed ({status}): {detail}"));
        }
        Ok(out)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_measured_bounded_and_monotonic() {
        let clock = AtomicU64::new(0);
        let log = b"out_time_us=N/A\r\nout_time_us=-5\nout_time_ms=5000000\nout_time_us=4567999\r\nout_time_us=3\nprogress=end\n";
        read_pipe(&log[..], 1000, Some(&clock)).unwrap();
        assert_eq!(clock.load(Ordering::Relaxed), 4567);
        assert!(read_pipe(&log[..], 10, None).is_err());
        let elapsed = Duration::from_secs(3);
        assert_eq!(progress_text(25, 100, elapsed), "25% · about 9 s left");
        assert!(progress_text(25, 100, Duration::ZERO).contains("estimating"));
        assert!(!progress_text(500, 100, elapsed).contains("100%"));
        assert!(!progress_text(0, 0, elapsed).contains("left"));
    }

    #[test]
    fn cancel_real_encoder_during_progress_and_release_file() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("render.mp4");
        let mut command = crate::media_tools::command("ffmpeg");
        command.args([
            "-v", "error", "-nostdin", "-nostats", "-progress", "pipe:1", "-re",
            "-f", "lavfi", "-i", "color=black:s=64x64:r=10:d=30",
            "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency",
        ]).arg(&file);
        let stop = AtomicBool::new(false);
        let mut received = false;
        let result = capture(&mut command, "ffmpeg", &stop, Duration::from_secs(12), Some(&mut |ms| {
            received = ms > 0 && ms < 30_000;
            stop.store(true, Ordering::Relaxed);
        }));
        assert_eq!(result.unwrap_err(), "Cancelled.");
        assert!(received);
        std::fs::remove_file(file).unwrap();
    }
}
