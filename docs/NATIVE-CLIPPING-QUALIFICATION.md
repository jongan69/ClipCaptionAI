# Native clipping qualification

The first native desktop slice covers a local source, a still-frame preview,
a manual range, and a vertical MP4. It uses Rust and Iced with local FFmpeg and
FFprobe. The Electron compatibility app and the private Cloud service remain
separate. Report evidence per build, operating system, and workflow.

## Run the prototype

From the repository root, build and run with Rust and with FFmpeg and FFprobe
on PATH. Build-time dependency download may be necessary. The application
uses only local media after launch.

```sh
cargo build --locked --manifest-path rust/native-desktop/Cargo.toml
cargo run --locked --manifest-path rust/native-desktop/Cargo.toml
```

The same manual export is available from the executable for machine-readable
timing and media inspection. Supply a new output path for each clip. To export
part of an existing UTF-8 SRT, give the same start and end in seconds. Cues
that overlap the cut are clipped and shifted to the new zero. The sidecar
command takes existing captions as input.

```sh
clipcaptionai-native --export source.mp4 clip.mp4 0.5 2.5
clipcaptionai-native --trim-srt source.srt clip.srt 0.5 2.5
```

## Manual fixture

Create a new directory and run the following in a shell with the tools on PATH.
The test pattern and tone contain no third-party media. The directory and source
are disposable. Pass an absolute binary path to the export command.

```sh
ffmpeg -n -f lavfi -i "testsrc2=size=640x360:rate=30:duration=12" \
  -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=12" \
  -c:v libx264 -threads 2 -pix_fmt yuv420p -c:a aac source.mp4
sha256sum source.mp4
```

Open that same source in the desktop app, preview at two points, and export
three ranges in separate files. Use 0.5–2.5, 4.0–6.0, and 8.5–10.5 seconds.
Probe each output with FFprobe and record its size, video and audio codecs,
frame count, and audio/video duration. Check that each clip decodes and that
the source digest is unchanged. Repeat one export to the same destination
and verify the existing output is preserved. Try a missing source and an
invalid range and record the visible errors. Record wall time separately for
opening the source, previewing, and exporting.

This fixture qualifies mechanical behavior only. Follow it with rights-cleared
long dialogue containing three independently annotated story moments. Run the
same build and footage on the same machine for each comparison. Report time
to first accepted clip and three finished clips, suggestions accepted, manual
corrections, caption timing and word accuracy, frame error, A/V sync, and peak
memory. Add phone VFR and OBS MKV inputs, and document unsupported competitor
steps. Record tool versions, fixture digests, and raw timings.

## Release gates

- Confirm clean offline first run as a standard user on each advertised OS.
- Reopen the project after interruption. Relink a moved source with the same
  digest, preserve edited cuts and captions, and keep partial exports out of
  completed results.
- Import a reference handoff in a pinned Resolve version and compare source
  ranges, frame positions, and the relinked source. Verify captions separately.
- Qualify signed or checkable packages, safe upgrade and rollback, and the
  redistribution terms for the chosen FFmpeg build and codec configuration.
- Verify cloud publishing separately using exact provider receipts and
  independent destination readback.
