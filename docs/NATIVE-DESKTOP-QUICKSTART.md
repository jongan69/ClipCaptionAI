# ClipCaptionAI native desktop quickstart

ClipCaptionAI is a local clipping workbench for turning a recording into
selects and portable media for a deeper edit. It uses FFmpeg and FFprobe
for media processing. Install those tools separately and make both commands
available on PATH before opening the app. Use a build with H.264 encoding
via libx264 and AAC encoding enabled.

## Windows x64 portable build

From a source checkout on Windows, install Rust and the Visual Studio Build
Tools with the C++ desktop workload and Windows SDK. Then run:

```powershell
rustup target add x86_64-pc-windows-msvc
./scripts/package-native-windows.ps1
```

Open the reported archive and extract the full folder. The archive includes
the executable, license, dependency lockfile and this quickstart. The script
leaves an SHA-256 manifest next to the archive. Compute the hash with
`Get-FileHash -Algorithm SHA256 <archive>` and compare it with the manifest
from the package publisher before extracting a downloaded copy.

## First project

1. Open the executable. Drop a local recording into the window or enter its
   path. For a Kick or YouTube VOD, use a local copy you have access to.
2. Choose **Find audio moments** to scan the first audio track locally. It
   suggests up to 12 non-overlapping ranges around peaks relative to nearby
   audio. Quiet or steady footage may produce no suggestions. Speech meaning,
   visual action and editorial value require review.
3. Use the whole-source scrubber, fine seek and 10-second step controls to
   locate frames. The scrubber updates the frame on release. Set In and Out
   from the playhead or enter them directly. Install FFplay on PATH to hear
   and watch the current range in a separate playback window. Choose A-roll, B-roll or Clip and
   reorder the rows for handoff.
4. Save a JSON snapshot under a new filename. If the original moves, use
   **Relink** to verify the recording's SHA-256 before accepting its new path.
5. Choose an export preset and export to a new folder for a batch of MP4s.
   Source framing keeps the picture geometry and re-encodes to high-quality H.264.
   Lossless video preserves decoded video samples on compatible progressive
   8-bit 4:2:0 footage and encodes any audio as AAC. Files can be large and
   playback support varies. Use a compatible MP4 preset for phone transfer.
   Add an existing source SRT for
   trimmed, retimed sidecars wherever cues overlap. The package also contains
   an offline video and SRT editor. See the [caption handoff guide](CAPTION-HANDOFF.md)
   for transferring the files and mobile browser limitations.

Device pairing uses a future native companion. This version transfers a folder
through the user's existing file-sharing tools.

Run audio candidate discovery from a terminal with `--find-moments INPUT`.
The JSON result lists labels and source-clock ranges in milliseconds.

For Resolve, use an output path ending in .otio and select Export Resolve
timeline. Import that timeline in Resolve. The ordered hard cuts reference
the original footage directly. The exporter accepts frame-aligned,
zero-start, constant-frame-rate footage with one video and up to one audio
stream. Keep the original accessible to Resolve and use a separate SRT for
captions. [Resolve import guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_18.5_New_Features_Guide.pdf#page=10)

For CapCut Desktop, import the exported MP4 and add its matching UTF-8 SRT
through the caption import menu.
[CapCut subtitle help](https://www.capcut.com/help/how-to-import-subtitles)

## Other systems and release status

Build from source with `cargo build --locked --release --manifest-path
rust/native-desktop/Cargo.toml` on a system with the required native windowing
libraries. See the native clipping qualification guide in the repository for
what has been verified. The Windows script stages an unsigned portable build
and does not establish clean-machine compatibility or public release readiness.

FFmpeg binaries and codecs are supplied separately. The applicable terms
depend on the FFmpeg build and enabled components. The archive includes a
Cargo lockfile for dependency inspection. Review third-party notices,
codec redistribution terms, signing and clean-machine startup before
publishing a package. [FFmpeg legal guidance](https://ffmpeg.org/legal.html)

## Browser preview

The same Rust export engine can also serve a small browser workbench.
Build with the browser feature and without the desktop toolkit:

~~~sh
cargo run --locked --manifest-path rust/native-desktop/Cargo.toml \
  --no-default-features --features web -- --serve-web
~~~

On the machine running the command, open http://127.0.0.1:3498/. Choose
an MP4, preview it, mark a range, and export. The preview reads the local
file in the browser. Export sends the file to the process on that same
machine for FFmpeg rendering. Desktop imports currently cover MP4, MOV,
MKV, and WebM. The browser entry point supports a single MP4 up to 128 MiB
and a range up to three minutes.

The workbench layout supports narrow and touch screens. This server listens
only on loopback. Access from a second device needs an authenticated HTTPS
hosting setup and a physical-device check. Desktop project snapshots, batch
exports, and timeline handoff remain available in the native application
and its CLI. Browser parity is a separate qualification step.
