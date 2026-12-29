//! First-play path. The player can read only the bounded, re-encoded selection.
//! Its input is a non-seekable pipe. The other tee output is a private MP4,
//! eligible for normal validation and reuse only after a successful encode.
use crate::media::process::{check, output_ms, progress_text};
use std::{
    io::{self, BufRead, BufReader, Read},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

// Own each child inside the reader scope so spawn errors, cancellation and
// early returns close both processes before the stderr threads are joined.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

// The MP4 and Matroska outputs need global H.264/AAC headers. A short cluster
// and bounded input analysis let FFplay decode before the file is complete.
const TEE: &str = "[f=matroska:cluster_time_limit=250]pipe:1|[f=mp4]selection.mp4";

fn diagnostics(pipe: impl Read, clock: Option<&AtomicU64>) -> io::Result<String> {
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    let mut detail = Vec::new();
    loop {
        // Drain even after the displayed diagnostic fills, without allocating
        // an unbounded line or blocking the encoder on a full stderr pipe.
        buf.clear();
        if reader.by_ref().take(4096).read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        if let Some(clock) = clock {
            let line = String::from_utf8_lossy(&buf);
            if let Some(ms) = output_ms(line.trim_end()) {
                clock.fetch_max(ms, Ordering::Relaxed);
            }
            // -progress pipe:2 shares stderr with error-level diagnostics.
            if line.split_once('=').is_some_and(|(key, _)| {
                !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            }) {
                continue;
            }
        }
        detail.extend_from_slice(&buf[..buf.len().min(1024 - detail.len())]);
    }
    // Some FFplay versions clear their terminal status line even at error level.
    Ok(String::from_utf8_lossy(&detail).replace("\x1b[2K", "").trim().to_owned())
}

/// True means both processes succeeded. A clean early player close discards
/// the unfinished MP4. The progress clock measures encoding, never play time.
pub(super) fn play(
    mut encoder: Command,
    mut player: Command,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
    duration_ms: u64,
) -> Result<bool, String> {
    check(stop)?;
    // Tee opens its child outputs directly and can bypass FFmpeg's -n.
    // Only the caller's fresh private directory may receive the replay.
    let path = encoder
        .get_current_dir()
        .ok_or("A private preview directory is required.")?
        .join("selection.mp4");
    match path.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("Check preview destination: {error}")),
        Ok(_) => return Err("A preview already exists in this folder.".into()),
    }
    encoder
        .args([
            "-nostats", "-progress", "pipe:2", "-flags", "+global_header", "-f", "tee", TEE,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    player
        .args([
            "-nostats", "-protocol_whitelist", "pipe", "-format_whitelist", "matroska,webm",
            "-analyzeduration", "150000", "-probesize", "131072", "-f", "matroska", "-i", "pipe:0",
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let clock = AtomicU64::new(0);
    let start = Instant::now();
    thread::scope(|scope| {
        let mut enc = Running(encoder.spawn().map_err(|e| format!("Start preview encoder: {e}"))?);
        let enc_err = enc.0.stderr.take().expect("piped stderr");
        let enc_log = scope.spawn(|| diagnostics(enc_err, Some(&clock)));
        player.stdin(enc.0.stdout.take().expect("piped stdout"));
        let mut view = Running(player.spawn().map_err(|e| format!("Start FFplay: {e}"))?);
        drop(player); // Close the parent's copy of the read end.
        let view_err = view.0.stderr.take().expect("piped stderr");
        let view_log = scope.spawn(|| diagnostics(view_err, None));

        let mut last = 0;
        let mut finished = false;
        let mut waiting_seconds = 0;
        let (encoded, played) = loop {
            check(stop)?;
            if !finished && last == 0 && start.elapsed() >= Duration::from_secs(90) {
                return Err("Preview encoding did not start within 90 seconds.".into());
            }
            if start.elapsed() >= Duration::from_secs(1800) {
                return Err("Preview timed out after 30 minutes.".into());
            }
            let encoded = enc.0.try_wait().map_err(|e| format!("Check preview encoder: {e}"))?;
            let played = view.0.try_wait().map_err(|e| format!("Check FFplay: {e}"))?;
            if played.is_some() || encoded.is_some_and(|status| !status.success()) {
                break (encoded, played);
            }
            if !finished {
                let done = clock.load(Ordering::Relaxed);
                if encoded.is_some() {
                    finished = true;
                    report("Preview encoded. Close the player or press Esc to finish.".into());
                } else if done == 0 && start.elapsed().as_secs() > waiting_seconds {
                    waiting_seconds = start.elapsed().as_secs();
                    report(format!("Waiting for preview data · {waiting_seconds} s elapsed"));
                } else if done > last {
                    last = done;
                    let phase = progress_text(done, duration_ms, start.elapsed());
                    report(format!("Encoding preview · {phase}"));
                }
            }
            thread::sleep(Duration::from_millis(25));
        };
        drop(view);
        drop(enc);
        let read = |result: thread::Result<io::Result<String>>| {
            result.map_err(|_| "Preview diagnostic worker stopped.")?
                .map_err(|e| format!("Read preview diagnostics: {e}"))
        };
        let encoder_error = read(enc_log.join())?;
        let player_error = read(view_log.join())?;
        check(stop)?;
        // FFplay can exit with status zero even when it could not open a
        // device or decode its input. Do not report such failures as closed.
        let pipe_closed = encoder_error.contains("Slave muxer #0 failed")
            || encoder_error.contains("Broken pipe");
        if played.is_some_and(|s| s.success()) && player_error.is_empty()
            && (encoded.is_none() || pipe_closed)
        {
            return Ok(false);
        }
        if encoded.is_some_and(|s| !s.success()) && !pipe_closed {
            return Err(format!("Preview encoding failed: {encoder_error}"));
        }
        if !player_error.is_empty() || played.is_some_and(|s| !s.success()) {
            return Err(format!("FFplay failed: {player_error}"));
        }
        if !encoder_error.is_empty() || !encoded.is_some_and(|s| s.success()) {
            return Err(format!("Preview encoding failed: {encoder_error}"));
        }
        Ok(true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media_tools::command;

    #[test]
    fn progress_has_one_monotonic_clock_and_bounded_diagnostics() {
        let log = b"frame=14\r\nout_time_us=1200999\nout_time_ms=9999999\nout_time_us=1\nprogress=end\nproblem\n";
        let clock = AtomicU64::new(0);
        assert_eq!(diagnostics(&log[..], Some(&clock)).unwrap(), "problem");
        assert_eq!(clock.load(Ordering::Relaxed), 1200);
        assert_eq!(diagnostics(&[b'X'; 8192][..], None).unwrap().len(), 1024);
        assert!(diagnostics(&b"\r\x1b[2K\r\n"[..], None).unwrap().is_empty());
    }

    fn fixture(dir: &std::path::Path, live: bool) -> (Command, Command) {
        let mut encoder = command("ffmpeg");
        encoder.current_dir(dir).args(["-v", "error", "-nostdin", "-n"]);
        if live {
            encoder.arg("-re");
        }
        encoder.args([
            "-f", "lavfi", "-i", "testsrc2=size=160x90:rate=25",
            "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
            "-t", if live { "8" } else { "0.8" },
            "-map", "0:v:0", "-map", "1:a:0",
            "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-c:a", "aac",
        ]);
        let mut player = command("ffplay");
        player
            .env("SDL_VIDEODRIVER", "dummy")
            .env("SDL_AUDIODRIVER", "dummy")
            .env("SDL_RENDER_DRIVER", "software")
            .args(["-hide_banner", "-loglevel", "error", "-autoexit", "-sync", "audio"]);
        (encoder, player)
    }

    #[test]
    fn linear_preview_leaves_a_bounded_replay_only_on_success() {
        let dir = tempfile::tempdir().unwrap();
        let stop = AtomicBool::new(false);
        let (encoder, player) = fixture(dir.path(), false);
        assert!(play(encoder, player, &stop, &mut |_| {}, 800).unwrap());
        let movie = dir.path().join("selection.mp4");
        let info = crate::media::probe(&movie).unwrap();
        assert!(info.duration_ms.abs_diff(800) <= 100);
        // Even a private result must not be overwritten by a second call.
        let before = std::fs::read(&movie).unwrap();
        let (encoder, player) = fixture(dir.path(), false);
        assert!(play(encoder, player, &stop, &mut |_| {}, 800).is_err());
        assert_eq!(before, std::fs::read(movie).unwrap());
    }

    #[test]
    fn cancel_during_encode_releases_both_processes() {
        let dir = tempfile::tempdir().unwrap();
        let (encoder, player) = fixture(dir.path(), true);
        let stop = AtomicBool::new(false);
        let result = play(encoder, player, &stop, &mut |status| {
            if status.contains('%') {
                stop.store(true, Ordering::Relaxed);
            }
        }, 8000);
        assert_eq!(result, Err("Cancelled.".into()));
        dir.close().unwrap();
    }

    #[test]
    fn player_setup_error_is_not_a_clean_early_close() {
        let stop = AtomicBool::new(false);
        let dir = tempfile::tempdir().unwrap();
        let (encoder, mut player) = fixture(dir.path(), false);
        player.args(["-vf", "no_such_preview_filter"]);
        let error = play(encoder, player, &stop, &mut |_| {}, 800).unwrap_err();
        assert!(error.contains("FFplay"), "{error}");
        dir.close().unwrap();

        let dir = tempfile::tempdir().unwrap();
        let (encoder, mut player) = fixture(dir.path(), true);
        player.arg("-version"); // exits cleanly without reading the stream
        assert!(!play(encoder, player, &stop, &mut |_| {}, 8000).unwrap());
        dir.close().unwrap();
    }
}
