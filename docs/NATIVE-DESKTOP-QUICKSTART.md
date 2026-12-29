# ClipCaptionAI native desktop quickstart

ClipCaptionAI is a local clipping workbench for turning a recording into
selects and portable media for a deeper edit. It uses FFmpeg and FFprobe
for media processing. Install those tools separately and make both commands
available on PATH or place matching FFmpeg, FFprobe and FFplay executables in the app's bin folder before opening the app. Use a build with H.264 encoding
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

### Windows one-install candidate

To build a per-user setup executable with the media tools included, provide
the same media distribution and an NSIS 3 compiler:

~~~powershell
./scripts/package-native-windows.ps1 -MediaToolsDirectory "C:/path/to/media-tools" -InstallerCompiler makensis.exe
~~~

The output includes the setup executable, portable ZIP, and checksums. Setup
uses a fresh installation folder and creates a Start menu entry during
interactive installation. Run the included uninstaller before reusing that
folder for an upgrade. The uninstaller removes packaged files and leaves
other files in place. The media bundle and installer need signing, applicable
third-party distribution notices and clean-machine qualification before a
public release.

## macOS one-install candidate

On a Mac with the Rust toolchain and Xcode Command Line Tools, run:

```sh
./scripts/package-native-macos.sh ./artifacts /path/to/qualified-media-tools
```

Provide standalone FFmpeg, FFprobe and FFplay for the Mac's architecture in
`bin/` under that directory, alongside `LICENSE` and `README.txt`. The script
builds for the current Mac, or accepts a qualified executable as a third
argument. Open the generated DMG and drag ClipCaptionAI into Applications.
The build mounts the image read-only, copies the app into a temporary
Applications folder, and ejects the image. It verifies the copied app and
runs the bundled media doctor, FFplay version check and demo export with
an empty PATH. Use the SHA-256
manifest to check the DMG or the separate local qualification ZIP.

The default uses ad hoc signing for local qualification. Set
`CCA_MAC_SIGN_IDENTITY` to a Developer ID Application signing identity.
To submit and staple the signed disk image, also set
`CCA_MAC_NOTARY_PROFILE` to a profile already stored by `xcrun notarytool`.
Use the notarized DMG for distribution after licensing and clean-machine
verification. Verify Apple silicon and Intel separately before advertising
both. For a candidate with local speech, set
`CCA_MAC_WHISPER_DIR` to a directory with standalone `bin/whisper-cli`
and its `LICENSE`. The app discovers the bundled decoder automatically.
In Local setup, choose **Download verified model** to approve the
one-time model download. The package does not install a speech model.
[Apple packaging guidance](https://developer.apple.com/documentation/xcode/packaging-mac-software-for-distribution)

## Podcast clipping

Enable **Podcast Q&A** in Moments before dropping a long podcast video. Existing
local transcripts can be re-ranked without re-transcription; review each question,
complete answer and payoff on the editable time ruler. In Export, choose **Vertical
9:16 (manual two-guest stack)** to place two independent manually adjusted crops
above and below a central caption band. Preview each selection, verify both guests
and enable timed-word captions. The Source aspect option remains available for
landscape edits. This mode offers timing proposals, not automated speaker tracking
or a guarantee of funny or publishable clips.

## Local speech setup

The first window detects hardware and looks for FFmpeg, FFprobe, whisper.cpp
and a local model. Before dropping footage, check the selected filename.
With no saved choice the app looks for the suggested tier first, then
smaller models (Turbo → Small English → Base English). If none match,
it leaves the suggested tier selected with an empty model path. It never
steps up automatically. The current transcription pipeline requests
English. Use **Setup** to change the selection or reuse a trusted
`whisper-setup.json`. Missing saved paths need your attention.

For portable use, put an existing supported model in `models` beside the
executable or in `../Whisper/models`. Run `clipcaptionai-native --local-setup`
to inspect the selection. File discovery does not verify contents or run
the decoder. The model SHA-256 is checked before transcription. Check your
decoder path and choose **Verify and remember local setup** to save it.
On Windows, guided setup can fetch missing official files only after you
approve the download. No speech or footage is uploaded. See [the recording workbench guide](NATIVE-LONG-RECORDING-WORKBENCH.md)
for recovery, dimensions, and qualification limits.

For a private qualification bundle of a previously tested Windows binary,
pass its explicit path via -PrebuiltBinary and the existing local FFmpeg
distribution root via -MediaToolsDirectory (containing bin/ffmpeg.exe,
ffprobe.exe, ffplay.exe, LICENSE and README.txt). The archive includes
the matching tools and notices. This optional package is for private qualification only. Before public
redistribution of GPL binaries, provide the exact corresponding source
and review all third-party license/codec requirements. The public release
also needs target-specific dependency notices and signing/clean-host
qualification. No model is silently bundled.

## First project

1. Open the executable. Drop footage into the window or paste its local
   path. With a compatible local speech engine configured, the app scans
   the recording in the background and presents potential ranges on the
   source overview. Open a suggested moment, drag its gold in/out handles
   on the zoomed ruler, or enter exact times. Scrub to preview a frame.
   Suggestions are local speech heuristics, not validated humor scores.
2. Name a select and mark it A-roll or B-roll for source aspect, or Clip for explicit vertical framing. Add it to the
   project. Edit a row or move it up to set the handoff order.
3. Save a JSON snapshot; the desktop chooses a new revision automatically if the current filename already exists. Use Relink if the original
   moves. It checks the recording's SHA-256 before accepting a new path.
4. Choose a new output folder and export selects. A-roll and B-roll keep
   source framing. Clip uses a 720Ã—1280 canvas. Add an existing source
   SRT to get trimmed, retimed sidecars wherever its cues overlap; otherwise
   the project’s edited timed words provide the source-bound sidecars.
   The manifest is created after all outputs complete.

For Resolve, use an output path ending in .otio and select Export Resolve
timeline. Import that timeline in Resolve. The ordered hard cuts reference
the original footage directly. The exporter accepts frame-aligned,
zero-start, constant-frame-rate footage with one video and up to one audio
stream. Keep the original accessible to Resolve and use a separate SRT for
captions. [Resolve import guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_18.5_New_Features_Guide.pdf#page=10)

For CapCut Desktop, import the exported MP4 and add its matching UTF-8 SRT
through the caption import menu.
[CapCut subtitle help](https://www.capcut.com/help/how-to-import-subtitles)

For the supported APIs, timeline-conform requirements, and local AI roadmap,
see the [Resolve and CapCut integration spike](EDITOR-INTEGRATION-SPIKE.md).

## Companion timeline interchange

Open the **Companion** panel for file-based handoff. Choose a new bundle
folder, prepare its media and timeline, then select the returned timeline
JSON to apply it to the same native project. Review and save a new snapshot.

The local interchange commands export ordered ranges and timed words from a
saved project, then apply returned edits to a new desktop snapshot:

~~~sh
clipcaptionai-native --export-companion project.json timeline.json
clipcaptionai-native --apply-companion project.json timeline-edited.json project-returned.json
~~~

The assembled ranges may total up to 120 seconds. The interchange uses
source-clock milliseconds and carries the original source SHA-256 and base
revision. A phone editor can reorder or trim clips and correct exported
words while preserving their IDs. The desktop verifies the original source,
rejects stale revisions, and preserves words outside the exported ranges.
The interchange JSON carries no local path or media bytes. Use the existing
desktop project and original media to apply it. To prepare a folder with
phone-sized source-range previews, run:

~~~sh
clipcaptionai-native --export-companion-media project.json new-handoff-folder
~~~

Each preview is a source-framed H.264 MP4 with AAC when the source has
audio. The timeline retains source-clock ranges and records each proxy's
mapping, byte count and SHA-256. The manifest is written last. A folder
without `timeline.json` is an incomplete export. Use a fresh folder to
retry. Relink the original desktop source for final rendering.

Open `edit-timeline.html` from the bundle in a browser that permits local
scripts and file verification, then select `timeline.json` and the MP4
previews. Apply trims within the included ranges, reorder clips, or correct
caption words. Download the revised JSON and apply it to the original
desktop project with `--apply-companion`. Some mobile file previews cannot
run local HTML. This file-based editor is a prototype for the Companion
workflow and still needs physical phone and nearby-transfer verification. The native phone client and physical pairing qualification are tracked in the
[Studio roadmap](STUDIO-END-TO-END-ROADMAP.md).

### Nearby transfer development preview

In the desktop **Companion** panel, choose this computer's address on the
local network and select **Show pairing QR**. ClipCaptionAI fills in the
address when it finds one private IPv4 candidate. Refresh the list or enter
an address manually if needed. Keep the app open while Companion
connects. **Stop nearby** hides the QR and closes the session. An accepted
return is stored as a separate snapshot in the project folder, or beside the
original source if no project folder is set.

The native CLI can also share a single bundle over local HTTPS and accept one
validated return. Use an IPv4 address assigned to the desktop's private
network interface and a new desktop snapshot path. Loopback is available
for local integration checks.

~~~sh
clipcaptionai-native --pair-companion project.json returned-project.json 192.168.1.25
~~~

The [Android development client](../apps/companion-android/README.md) supports the nearby session.

The command prints a private QR invitation containing the session endpoint,
certificate SHA-256 pin and a short-lived bearer credential. Scan the
invitation from a compatible Companion client. The receiver must verify the
certificate against the invitation before sending the credential. The service
offers the editable timeline and its numbered previews, and closes after an
accepted return or ten minutes. Keep the QR or its terminal output private.
The current offline HTML editor still uses file import; it cannot open
this pinned session. No public relay or certificate installation is required
by the protocol.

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

For export, choose source aspect, safe vertical letterbox or manually
positioned crop. Preview the exact export framing before manual crop.
Enable Burn editable timed words to render short caption phrases with
an active-word highlight, while keeping the editable SRT. Windows
provides Browse video, Browse project, Save As and Choose destination
dialogs; direct local path input also remains available.
