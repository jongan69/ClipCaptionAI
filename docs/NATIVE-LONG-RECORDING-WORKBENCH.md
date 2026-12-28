# Native long-recording workbench

The Rust desktop app imports an existing local recording without modifying
it. First-run setup detects CPU/RAM, NVIDIA VRAM where the local tool can
report it, available storage, FFmpeg/FFprobe and supported whisper.cpp
files. It recommends a bounded pinned English speech model based on the
hardware. A GPU recommendation is not a guarantee that CUDA will run.
Confirm the displayed one-time static download before installing missing
Windows x64 decoder or model files. It does not install GPU drivers,
invoke a third-party AI service, enable external inference, or alter
system settings. Existing model/executable paths can be selected instead.

The pinned Windows whisper.cpp runtime is release b5907 (MIT); CPU archive
9,168,428 bytes and CUDA 12.4 archive 735,571,214 bytes. The NVIDIA quality
recommendation is ggml-large-v3-turbo-q5_0.bin (MIT), 574,041,195 bytes,
SHA-256 394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2.
The displayed CPU alternatives are Base.en or Small.en quantized with
separate exact pinned checksums. The code contains the allowlisted official
release and immutable model URLs. Download checks require expected bytes,
SHA-256 and regular safe archive paths before final placement. The runtime
must report the required full-JSON and split-on-word CLI options. Existing
files are not overwritten on mismatch. On systems not covered by the
Windows automatic-runtime installer select a supported local runtime.

## Editing

Drop a local video (or choose Open footage) and wait. The new import
queues local analysis, hashes/probes the source, displays a frame, and
automatically starts once media tools, hardware detection and local
speech paths are ready. If tools/model are missing, the exact import
waits for the explicit setup action or media-tool recheck; it continues
without needing a second drop. No downloads take place from dropping a
video. Cancel queued analysis prevents future automatic starts; completed
chunks can still be resumed manually. Reopening or relinking a snapshot
does not automatically analyze, even if it has no words. A second drop
of the same source is a no-op, and a differing drop preserves the
current project until the user chooses New project. Editing or saving
a waiting project cancels the automatic intent. The full-duration source
overview marks suggested moments at their actual positions. Click a marker
or named suggestion to open its editable select; all ranked candidates remain available in 12-item pages ordered by score or chronology.
The zoomed ruler supports
draggable in/out handles and a playhead that previews an actual frame on
release. Numeric millisecond fields provide precise fallback. Adjust the
range, role, and label; commit changes to the select, reorder or remove it.
Edit caption words and start/end times independently. Save a new project
snapshot and reopen it to restore selects and timed words. Exports render
local MP4 media with FFmpeg; clip-relative corrected caption sidecars
are retimed from the unchanged recording. A/B/Clip are labeled select
roles, not independent compositing layers. OTIO remains an ordered
hard-cut, synchronized video/audio handoff with its existing strict
input limitations. In addition to still-frame scrubbing, **Play selected range (A/V)**
prepares a private low-resolution excerpt of the selected source interval
and opens the existing local FFplay player. Play from playhead starts at
the corresponding offset in that excerpt; Space pauses/resumes, arrows
seek, mouse seeking operates on the excerpt, and Escape closes the
player. A source hash is verified on import/relink; the process-local canonical path/metadata stamp is checked around each frame/excerpt preview to avoid rehashing an entire multi-hour recording on scrub. Metadata drift requires explicit relink. Final media export still requires authoritative source SHA-256 verification.
The excerpt is capped to three minutes and removed on normal close or
cancellation; Stop player also stops a pending preview preparation.
The player uses its own audio-master clock. This is not an embedded
Iced video surface; its playback playhead does not synchronously update
the main ruler, which remains an exact frame scrub. FFplay must be
installed separately with the matching FFmpeg suite. There is no full
recording transcode or timeline conform proxy.

### Podcast review mode and vertical two-guest framing

Before dragging in a podcast, enable **Podcast Q&A (question and answer)**
in Moments. Once local transcription completes, the mode uses the same
source-bound timed words to propose a question, plausible reply, and sentence,
turn, pause or topic-boundary payoff. Selecting the mode after reopening an
existing transcript does not rerun Whisper. The existing speech-density mode
remains available by unchecking it. Podcast mode excludes near-overlaps with
saved selects without removing any existing clip or changing any word timing;
materially different boundaries are explicitly labeled as alternatives, not
additional topics. A gap, punctuation, reply word, or transcript reaction word
is a cue, not verified speaker identity, laughter, narrative quality or consent.
Review the full question, answer and any joke; adjust the editable in/out
handles before recording feedback or saving a selection. A podcast with weak
or incomplete transcript cues may still require transcript search or manual
selection. This is not automatic publishing or a semantic-quality guarantee.

For two people recorded in one landscape frame, choose **Vertical 9:16
(manual two-guest stack)** in Export. Independent top and bottom X/Y controls
and a shared crop-size slider place each guest in their own full-width panel;
lower crop size zooms in. The middle black band reserves space for editable
timed-word captions; enabling burn-in confines those captions to that band.
The stack keeps the original audio stream and optional whole-track loudness
normalization. It does not identify or switch speakers and cannot follow a
moving camera; review each clip's beginning, middle, end and any camera shift.
Preview the exact export framing before rendering. Manual stack and manual
single-crop package exports require one selection at a time, with no reuse of
stale framing proof. Existing Source, Vertical Fit and Vertical Crop options
remain unchanged. Use Source aspect for a horizontal edit; use Vertical Fit
if neither crop is safe. A caption-free output can retain the matching
editable timed SRT sidecar for later editing.

A local integration can run `--suggest-podcast PROJECT` on an existing
source-verified snapshot to output review proposals as JSON, excluding the
snapshot's current selects. It does not rerun speech recognition or write media.

The source-verified command `--preview-export-frame PROJECT OUTPUT.png START
END AT --framing=stack-TOPX-TOPY-BOTTOMX-BOTTOMY-SIZE --burn-captions` previews
the stack; choose all coordinates 0–100 and crop size 40–100. CLI package
exports still reject manual framing without editor review. The exact synthetic
stack preview/export proof checks both panel colors and caption band; it does
not prove speaker tracking or physical-machine performance for arbitrary VODs.

## Recovery and privacy

Analysis extracts bounded 60-second mono PCM chunks with 1.5-second context
on interior boundaries, owns tokens by midpoint, and validates ordered
bounded millisecond clocks. Each completed chunk is immutable and bound to
the exact source bytes, model/engine bytes, FFmpeg identity, recipe and
settings. The cache validates before reuse and fails closed on corruption.
Cancel stops the active local child; restart reuses completed chunks.
Before the final result the source/model/runtime are checked again. The
project stores editable word clocks bound to source identity. For English
recordings up to 12 hours, at most 200,000 words are admitted; settings and
private cache paths are local. No external speech transport is implemented.
The default candidate ranking is a transparent speech-word/punctuation heuristic that
suggests context-bearing moments for human review; it does not infer
laughter, virality, or story quality. There is no hidden top-30 cutoff:
all candidates from the bounded transcript remain reviewable.
The orange timeline ticks and optional seam-review word panel identify
conservative adjacent equal-word overlaps across minute boundaries when
both decoder confidences, timing proximity and overlap agree and nearby
words do not conflict. These are possible duplicates, not automatic
corrections; the original words, cache and speech recipe are unchanged.
Review frames and words manually; a natural spoken repetition can still
look similar. The panel only filters the displayed words.

## Qualification and remaining work

On an actual Windows Intel i7-8700K (32 GiB RAM, RTX 2070 8 GiB),
the pinned local CUDA decoder reported CUDA0 and correctly transcribed
34 words from an owned 17.6-second synthetic video. The native desktop CLI
wrote a project and suggested the exact spoken range; its warmed first pass
to a saved project took 6.252 seconds. A second pass resumed 1/1 cached
chunk in 4.744 seconds and produced a byte-identical snapshot. A separate
cold direct decoder test took 93.39 seconds, so these measurements must not
be extrapolated to a full stream. Native locked tests cover cache resume,
corruption and cancellation, exact model mismatch, pointer dispatch to the
timeline and editing/export state. An isolated Windows qualification additionally exercised a long local
recording (about 101 minutes): 101/101 chunks completed, 18,030 timed
words, and source bytes retained the same SHA-256. Interactive tests on
separate project snapshots exercised native file selection, preview,
timeline trim, caption edit, versioned save, and MP4/SRT export with
full decode. These are single-host results, not a general hardware or
speech-quality guarantee. Human-directed search and editing have real
utility; semantic moment ranking remains unqualified. Clean-machine
provisioning/driver variants, embedded continuous playback, true
multilayer compositing, and persistent native inference across chunks
remain explicit next qualifications. The Windows preview is unsigned
and not a public release.

## Editor workspace and portability

The editor presents one inspector at a time (Moments, Clips, Transcript,
Export, Project, Setup). On wide windows the player and inspector share
the top area, with the source overview and trim ruler visible below.
Compact windows switch to a workspace selector and stacked editor.
The overview shows the highest-ranked 24 review candidates to avoid
opaque coverage; all candidates remain reachable through paginated
Moments. Opening a candidate loads its draft range without accepting it.
Add clip creates the saved selection; Apply changes updates a saved
selection; Revert restores it. Save/export refuses to silently lose an
unapplied saved-range edit. Source-framed A-roll is the default new
selection; vertical framing is explicit. Times accept seconds or
HH:MM:SS.mmm. Export format is chosen separately from destination.

Media commands resolve the complete known portable bin/ FFmpeg toolset
without PATH configuration, or installed absolute PATH entries. The
same resolver powers preview, speech extraction and export. Windows
packaging can optionally include a locally supplied toolset and notices.
Public binary redistribution, clean-machine provisioning/driver
qualification, embedded playback and semantic ranking remain release gates.

## Optional output loudness

Source audio is the default and is not normalized. In Export, explicitly
enable Normalize audio to apply local selected-range FFmpeg loudnorm (integrated target -16 LUFS, initial
filter ceiling -3 dBTP, LRA 11; output 48 kHz). The encoded AAC is
measured independently; one bounded audio-only correction is permitted
if the decoded true peak exceeds -2 dBTP. Silent/unmeasurable audio is
not sent through an unsafe normalization filter. Genuine loudness
misses are flagged instead of promising a target or flattening dialogue
dynamics. Listening review remains necessary, especially for quiet or
noisy environments.
CLI package export supports --normalize-audio, and vertical CLI export
supports --export-normalized. The package manifest records the mode and, for normalized exports,
per-selection encoded loudness/true peak, status and correction details.
The final manifest is emitted only after authoritative source SHA-256
verification before and after rendering. The synthetic local signal
qualification measured -43.05 LUFS original and -16.05 LUFS normalized,
-12.07 dBTP on the decoded output. Windows actual Iced layout tests
exercise 560x600 and 1200x800 without opening a user window;
interactive visual qualification remains explicitly separate.

## Framing, burned captions, and native path selection

The Export inspector provides role-compatible framing, source aspect,
safe vertical letterbox, and explicit manual vertical crop. Source aspect
does not zoom. Letterbox retains the complete source picture inside
720x1280; manual crop has horizontal and vertical focus percentages and
requires a fresh preview of the exact range/style before export, one
reviewed selection at a time. Preview export framing and video export
share one deterministic FFmpeg filter plan. Source frame scrub and the
separate A/V player remain unstyled review surfaces.

Burn edited timed words is an explicit export choice, not a default.
Short context phrases show the active word in an accent color, bounded
to clip-relative time and safe margins. The private ASS file contains
only sanitized text and controlled presentation tags, is discarded after
rendering, and never replaces the editable source word clock or SRT
sidecar. Existing SRT overrides apply to the sidecar, not the burned
word rendering. If the selection contains no valid timed words or a word
is too long for safe rendering, burn export fails closed. ASS needs a
local FFmpeg build with libass and an available font (Arial requested;
fallback may differ outside Windows). Rotate/anamorphic sources still
need separate qualification, not automatic frame stretching.

CLI package flags: --framing=source or --framing=fit (default role),
--burn-captions, and optional --normalize-audio. The preview command
--preview-export-frame PROJECT OUTPUT.png START END AT accepts the same
framing/burn flags and crop-X-Y (0-100) for preview. Manual crop export
requires the editor's current reviewed preview.

On Windows Browse video / Browse project / Save As / Choose destination
use the native common file or folder dialogs only after a user click.
Other systems retain drag/drop and absolute path entry. A standard Save
uses a new atomic revision filename if the prior name exists
(Project.json, Project-v002.json, ...), preserving earlier snapshots.
Snapshot-only edits preserve the previously verified source SHA and
check the session source stamp before/after the write instead of
rehashing multi-hour media. Metadata drift requires relink; final media
export still verifies SHA before and after the render. Export uses the
chosen new path and exposes Open output folder only after success.
The native dialogs were compiled using the already pinned Windows
bindings and native open/save/folder selection were exercised on one
Windows host. Iced widget accessibility-tree exposure and cross-machine
qualification are still open. No public installer claim.

## Waveform and local transcript search

Build waveform is an explicit, cancellable local background audio review
that keeps the editor usable. Native FFmpeg extracts bounded source
acoustic statistics; Rust derives source-clock bins and relative-energy /
spectral-change hints. The cache identity includes the exact original
source SHA-256, byte size, duration, recipe and FFmpeg version identity.
A stale or cancelled operation cannot attach results to another source.
The display is precomputed into 512 peak-energy bins; click the green
waveform to seek the source clock. Sparse violet ticks represent
acoustic changes, not laughter, emotions, humor or a semantic ranking.
The Moments inspector exposes strongest acoustic hints as editable
review ranges with surrounding context. Audio stats are device-local
and do not send media or transcript anywhere.

Find in transcript matches a local word/phrase against current edited
word clocks. Review a match to load nearby context at exact timestamps;
Add clip explicitly accepts the draft. Search is bounded to 100 displayed
matches and invalidated by a changed source or edited word. The native
CLI --acoustic-review PROJECT CACHE generates the same source-bound
waveform cache and prints aggregate counts only. Existing ranking remains
an unqualified speech heuristic; no automatic laugh or story discovery
claim is made.


## Distribution and threat boundaries

The native desktop is a separate Rust target from the repository's legacy
Bun/Electron workflows. Existing CI is not native desktop qualification.
Release candidates should pin the exact source commit, Cargo lock and
toolchain/target, run the native test suite with real media tools, and
record artifact checksums and machine/driver details. An independently
installed media suite is the simplest initial distribution boundary.
The optional bundled FFmpeg package is private qualification only until
the exact corresponding source/build configuration and all dependency/
codec redistribution obligations have been reviewed. A Cargo lockfile
does not replace the compiled target's license texts, attribution,
NOTICE files or dependency inventory. Generate and retain a target-specific
SBOM/notices, verify installer and archive hashes on a separate clean
Windows x64 host, and sign only with an authorized signing identity.
No paid model, runtime or driver is silently installed; model provisioning
requires the explicit static download confirmation.

Native transcription uses local processes, not a remote speech API.
The app currently assumes trusted local source files, installed media
executables and user-selected decoder paths. FFmpeg inputs are restricted to file protocol and MOV/Matroska/WebM
demuxers, including renamed playlist rejection. Windows explicit UNC,
device and mapped remote drive paths are rejected. These checks do not
constitute untrusted-media sandboxing or identify all OS-level remote
mounts, cloud placeholders, or local reparse races. Before public release
qualify filesystem reference rejection and validate the actual media
tool binaries and decoder dependency files (not just the CLI executable).
Do not claim sandboxed untrusted-media isolation today.
Keep the prior known-good private preview available while these gates
are qualified; do not place recordings, transcript snapshots, model
weights, executable archives, or private evaluation fixtures in Git.


## Explicit human review feedback

Open a proposed moment, adjust its actual in/out range, then explicitly
select Good, Reject, Needs trim, or Abstain in Moments. No review is
recorded merely by viewing a candidate, trimming a range or adding
a clip. The current judgment is replaceable; Clear removes just that
proposal's judgment. Review counts and the optional Unreviewed only
filter help advance through candidates without requiring a quota.
Next unreviewed opens another draft; it never accepts a clip.

Save creates a new project revision containing the optional feedback
record. Older snapshots without review data still open. Each review
is bound to the source SHA-256, exact proposed interval and the edited
interval at the moment of explicit judgment; a later edit does not
silently change prior feedback. Record the revised judgment if you
change the cut. The explicit Export timing-only feedback command
writes a new local JSON next to the preferred project path: only the
source digest, proposal recipe, explicit-human provenance, proposed/edited
clocks and judgment, no transcript,
media, labels or filesystem source path. It never overwrites an
existing file. Nothing is uploaded, posted, used for model training
or automatically treated as ground truth. A Good judgment is not a
rights, privacy, safety, consent or publication approval. The optional candidate
review queue does not change the existing heuristic ranking.

## Variable-frame-rate source handoff: explicit conform (follow-up)

Direct source-referenced OTIO handoff deliberately refuses a non-zero video
start, variable frame cadence, embedded timecode, or an unproven audio
clock. Reviewing and exporting selected MP4s from a VFR stream still works.
Do not relax the direct handoff guard or reinterpret source-relative word
timestamps as frame numbers.

For a future explicit "Prepare CFR timeline media" action, use the existing
selection exporter rather than transcoding the entire recording:

1. Verify the project source digest and stream timing. Require a zero
   container origin and known single-video / optional single-audio clocks.
   Refuse ambiguous origins, embedded timecode, or unsupported streams.
2. Render each chosen source interval separately at an explicit target
   frame rate (30 or 60), retaining source-relative seek and relative audio
   timing. Record any duplicate/drop, first-frame gap policy, duration
   rounding, or audio padding; never silently snap the original selection.
   Use a new output directory and write each file atomically.
3. Re-probe every derivative with the existing strict handoff timing
   validator. Verify frame count, constant PTS cadence, zero start and
   A/V duration. Bind source digest, exact requested source start/end,
   derivative digest, target FPS, frame count, and offset/rounding policy
   in a private manifest. Emit per-clip external-reference OTIO ranges
   starting at derivative frame zero only once validation passes.
4. Translate the original corrected word clocks by the requested source
   start, clipping only at verified derivative bounds. Keep the source
   project and original word times intact; disclose any truncation.
   Preserve short words by joining adjacent caption cues instead of
   dropping them, and offer optional local re-transcription of a selected
   interval when the original transcript has missed dialogue. Do not
   silently replace reviewed captions or claim better accuracy without QA.

Qualification: generate a synthetic VFR clip with non-zero video start,
aligned audible/visible pulses and irregular frame gaps; verify strict
direct-handoff rejection, then verify explicit derivative timing, pulse
alignment to one output frame, exact source identity before/after, short
word preservation, cancellation and rollback, and no overwrite. Repeat on
a short authorized VOD range before a large project; do not claim
full-source or native timeline support until those tests and an NLE
import pass. This is a follow-up design, not a shipped conform feature.
