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

To use an existing setup on Windows or macOS, choose **Setup → Reuse
local Whisper setup** and open your own trusted `whisper-setup.json`.
Check the decoder, model and cache paths before running analysis. Loading
this file sets the options for the current session without downloading
anything and clears queued analysis. For footage already open without a
transcript, use **Moments → Analyze / resume**. Use **Verify and remember
local setup** to check and save the configuration for later sessions.

## Editing

Drop a local video, choose **Browse video**, or paste its path and press
**Import**. The app checks the source, displays a frame and queues local
analysis. Analysis starts once the media tools, hardware check and local
speech files are ready. If anything is missing, the import waits for
setup or a media-tool recheck. Dropping a video starts no
downloads. Cancelling the queue prevents automatic starts. Completed
chunks can still be resumed manually. Reopening or relinking a snapshot
does not automatically analyze, even if it has no words. A second drop
of the same source is a no-op, and a differing drop preserves the
current project until the user chooses New project. Editing or saving
a waiting project cancels the automatic intent. The full-duration source
overview marks up to 24 speech proposals at their actual positions.
Click a marker to review its range. Drag the in/out handles or release
the playhead to preview a frame. Enter times in seconds with millisecond
precision for exact adjustments. Set the range, role and label, then
add or update the clip. Reorder or remove it in **Clips**.
Edit caption words and start/end times independently. Save a new project
snapshot and reopen it to restore selects and timed words. Exports render
local MP4 media with FFmpeg; clip-relative corrected caption sidecars
are retimed from the unchanged recording. A/B/Clip are labeled select
roles, not independent compositing layers. OTIO remains an ordered
hard-cut, synchronized video/audio handoff with its existing strict
input limitations.

**Play** sends a bounded, low-resolution excerpt to local FFplay as it
encodes. **Play from cursor** requests only the tail from that time.
Both linear and seekable cursor requests use a separate cache entry for
that tail. A new cursor may need preparation even after full-range playback.
Choose the full range to seek earlier than the cursor.
The first play uses a linear stream. For seeking with arrows or the mouse
use **Seekable play**, which waits for a validated file. FFplay seeks can
land at keyframes. Space pauses or resumes playback and Escape closes the
player. **Stop preview** also interrupts preparation. Playback audio modes
are independent of the export settings. The ruler shows the last requested
position and does not follow the separate player.

The app verifies the source hash on import or relink, then checks the
canonical path and metadata stamp around each preview. Relink after a
change. Recent frames and completed, validated excerpts share a
session-local memory cache of up to eight items and 32 MiB. Private
temporary files are removed on normal completion or cancellation. The
three-minute range limit still applies. Export checks the full source
digest independently.

The Transcript inspector shows the entire range with up to eight seconds
of context on either side. IN and OUT flag overlap with a timed word.
Speech recognition can shift the words across a cut. In Transcript,
**First 6 s** and **Last 6 s** stay inside the draft. **Across In** and
**Across Out** play up to four seconds on both sides by default. Use Context to change that margin. These source
checks leave all clocks untouched. Check rendered files separately. Click a word to hear up to eight seconds from its original
clock, including audio beyond OUT. The cut stays in place. Use **Edit
words** for timed corrections and still frames. Wide windows offer a
width slider. **Expand transcript** dedicates the workspace to reading.
Scroll through the selected passage continuously. Search results and
moment lists use separate pages.

In **Edit words**, use **In** or **Out** on a word to set a draft edge.
An estimate can be early or late. Check the source by ear before applying.
To restore missing speech, edit a neighboring word, include that word in
the corrected phrase, and set the entire interval. **Apply** retains a
single cue. **Split phrase** divides the interval evenly into editable
words with unknown confidence. It refuses overlap with adjacent words.
Check the new timing. Save a new project snapshot to keep corrections.

## Discovering moments

Open **Moments → Explore** for a listening queue across the recording.
It uses speech boundaries, pauses, question and response cues, vocabulary
and repetition. It groups similar proposals and gives other parts of the
recording a chance to appear early. Use **All** to find every speech
proposal, including grouped alternatives. Choose **Any rating** to include
rated proposals. Sort by speech weight or check **Chronological**.
Lists show up to 12 items at a time. A high rank does
not establish that a moment is funny, complete or worth publishing.

**Play context** loads a range and may play extra speech on either side.
**Wider** adds up to 30 seconds per side within the three-minute playback
limit. **End** checks the final nine seconds and up to five seconds after
the cut. **Read** opens the transcript. Use **Next + play** to keep
listening. The extra audio leaves the cut points intact. Check whether
the range header shows a draft or an existing clip. Choose a role and
use **Add** or **Apply** to keep your edit.

**Scan for laughter** works without a transcript. Local FFmpeg reads
the first audio track of recordings up to 12 hours long. The header
shows decoded progress and **Cancel scan**. The decoder times out after
an hour. **Reactions** groups nearby runs of breathy, voiced pulses into
scenes and uses speech boundaries when available. **Cue** replays a short
window around the sound. Listen to both sides in context. Speech and
beats can trigger a match, and quiet laughs can be missed. **Include
weaker audio cues** broadens the search. These are listening prompts
with no calibrated confidence or automatic judgment.

A loud reaction may have a few samples near full scale. During the scan,
an extra check looks for five or more irregular pulses with voicing,
partial clipping, brightness and a rise of at least 10 dB above recent
peaks. Near full scale it also checks windows shifted by 10 ms to catch
bursts that straddle frame boundaries. It skips heavily saturated peaks, requires previous sound for
comparison and leaves overlapping ordinary cues alone. **Partial clipping**
can also indicate a shout or distortion. Use **Cue** to hear it and **Play
context** to judge the setup and follow-through. The detector never changes
the audio or chooses a cut at the peak.

After a successful scan, **All** uses a priority audio cue inside a
candidate to break equal speech scores. Chronological order stays in
source order. The evidence on each card distinguishes an audio cue from
transcript reaction words. Audio scanning leaves all proposed cuts in place.
**Reactions** builds a separate list around the sounds, with context before
and after each cue.

In podcast mode, the zoomed timeline marks the estimated question in blue
and the possible reply in green. **Play Q&A** plays the whole proposed
exchange with context. After a trim, **Play proposal** still uses the
original clocks. In a manual range the editor can suggest a matching
proposal when both turns fall inside. Check the source before deciding
where the answer ends. The **Moments** panel shows ASR excerpts, the
reason for the proposed turn and the playback interval. The transcript
can miss speakers, context and reactions.

After a scan, pink marks indicate peaks inside the current cut, excluding
the Out point. Use the timestamp to play the pulse run with both sides.
**Moments** shows measured evidence and offers **Play scene** on a scene's
main peak, even while editing a different proposal. This can recover setup
outside a short answer. **Transcript** context controls adjust Q&A and
peak padding. Auto adds up to eight seconds per side for Q&A and five
for a peak. Playback respects recording limits and the three-minute cap.
These checks leave your selection, trim, playhead and ratings alone.

For a separate review list, open the matching recording or project first.
Drop the picks JSON into the editor or use **Load picks** on Windows or
macOS. **Picks** preserves list order. Loading it leaves clips and ratings
unchanged. Use **Open project** to load a project snapshot instead.
The local list must be at most 128 KiB with `version` 1, the recording's
lowercase `source_sha256` and a `picks` array of 1–100 distinct ranges.
Each entry has only a short plain `title` without links or paths, integer
`start_ms` and `end_ms` on the source clock. Each range must fit within
three minutes. Reload the list after reopening the project.

### Podcast review mode and vertical two-guest framing

Before dragging in a podcast, enable **Podcast Q&A (question and answer)**
in Moments. Leave **Full exchange** on for interviews or turn it off
for tighter suggestions. With Full exchange on, new podcast drafts
default to A-roll. In Clips and captions, By role keeps those drafts
at source aspect. Source aspect is also available explicitly. Manual
stacked portrait stays optional. A profile change preserves existing
clips, edited draft fields and explicit framing choices. The choice
applies within the editor session and does not change the project format.

Once local transcription completes, the mode uses the same
source-bound timed words to propose a question, plausible reply, and sentence,
turn, pause or topic-boundary payoff. Selecting the mode after reopening an
existing transcript does not rerun Whisper. The existing speech-density mode
remains available by unchecking it. Podcast mode excludes near-overlaps with
saved selects before deduplicating. Boundary alternatives offer a different
edit of the same exchange. An explicit personal question adds weight.
Substantial repetition or sound descriptions reduce weight and prompt an
audio check. A possible short answer followed by a transcript reaction can
be worth hearing. Question cues alone cannot establish speaker identity,
humor, consent or a complete thought.

Full exchange looks up to eight seconds back for an identifiable
lead-in and up to 30 seconds forward for stronger evidence of closure.
It checks for follow-on words, pauses, punctuation and possible topic
changes. A story setup plus a quoted question or an interrupted continuation
and reply can propose a longer alternative. This search allows up to 45 more
seconds and caps the story at two minutes before handles. One short follow-up
across missing ASR requires a repeated pair of content words. It can still
join unrelated dialogue. A transcript gap can hide speech. Check both edges
and listen past the proposed ending. Timing alternatives remain available
with a lower rank. The audio scan runs separately. A transcript reaction
marker cannot verify laughter.

**Play context** includes at least eight seconds on either side of an
unchanged podcast proposal where available. **Wider** gives up to 30
seconds per side. **Across In** and **Across Out** play up to five seconds
outside the current cut and nine seconds inside. These controls leave the
actual draft and saved clips untouched. Review the full question, answer and any joke. Adjust the handles
before recording feedback or saving a selection. A podcast with weak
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

Use `--suggest-exchanges PROJECT` for the Full exchange queue.
A local integration can run `--suggest-podcast PROJECT` on an existing
source-verified snapshot to output review proposals as JSON, excluding the
snapshot's current selects. It does not rerun speech recognition or write media.

For offline comparison with time-labeled examples, use the
`evaluate_discovery` example in `rust/native-desktop`. The report
includes both profiles, each with and without saved selections excluded.
The comparison excludes optional audio tie-breaks. The independent
synthetic dialogue fixture includes four positives and four negatives.
Run the example tests to score those labels. Treat temporal matches as
retrieval evidence. Unlabeled results remain unjudged, and a 50% overlap
can still miss an important line. Separate one-to-one coverage checks report
how many references have at least 80% or 100% of their duration inside a
proposal. Extra context is allowed for both. Containment alone cannot
verify a clean in/out, a complete thought or a good performance.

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

The **All** list weights timed words and question or exclamation marks.
Orange transcript highlights prompt listening for short repeated phrases
and starred sound descriptions. This weight skips flagged words and their
punctuation only when at least seven flagged words cover at least a third
of a proposal. Genuine repetition can match. The app keeps the words,
timestamps and candidate boundaries available for manual review.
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

The editor presents one inspector at a time. On wide windows the player
and inspector share the top area, with the source overview and trim
ruler visible below.
Compact windows switch to a workspace selector and stacked editor.
The overview uses the Explore ranking in Explore and the speech ranking
elsewhere. Opening a candidate leaves the saved clips unchanged.
The range heading identifies a new draft or an existing selection by
number and role. **New at cursor** starts a Clip. **Duplicate** copies a
selection into a draft. If the fields have already changed, **Use as new**
keeps those changes as a draft and leaves the original intact. Choose the
role before pressing **Add**. **Apply** changes a selected clip, and
**Revert** restores the fields without decoding. Use **Frame** for a
fresh still. Resolve pending edits before saving or exporting.
Times accept seconds or HH:MM:SS.mmm. Choose framing and destination
independently.

Preview and export run separately. Selects, vertical video and OTIO use
the edits present at export start. The header reports the active step and
clip when available. Estimates use measured bytes or encoded media time
and cover the current step only. **Cancel export** stops work before
the final save. A save already in progress can complete. Select packages
are staged, checked against the source and saved without replacing
existing files. The manifest is written last. If a final filesystem error
leaves an incomplete folder, choose a fresh destination for a retry.

In **Export → Clips and captions**, **Use clip names in filenames** gives
packages and single revisions matching names such as `004-heating-ideas.mp4`
and `004-heating-ideas.srt` when captions overlap. The number keeps duplicate
names distinct. The app uses up to 56 lowercase ASCII letters, digits and
hyphens from the applied name. It falls back to the role if none remain.
The full name stays in `selects.json`. Leave this option off for the default
`004-clip.mp4` naming used by the CLI.

### Export one revised clip

1. In **Clips**, choose **Edit** on the clip you want. Apply pending
   trims and word changes. Save a project snapshot to record its filename
   with the revision.
2. Choose **Export → Clips and captions**. On Windows or macOS, click
   **Use previous package** and choose the folder containing `selects.json`.
   The picker checks that the manifest belongs to the open recording.
   You can also paste the package folder path directly. **Choose parent
   for new package** is for a fresh full export. Check the clip number,
   role, framing, captions and audio. For a manual crop, use **Preview
   export framing** on that cut first.
3. Choose **Export revision of #004** for the fourth clip, for example.
   With `Cut` as the package folder, the app creates a sibling such as
   `Cut-clip-004-v001`. It keeps the timeline number in `004-clip.mp4`
   for the Clip role, writes a matching SRT if captions overlap and
   records source times, digest, selection number and revision metadata
   in `selects.json`. The project filename omits private directories
   and is null for unsaved changes. It follows the last successful save or
   open even if the project path field has been edited or a reopen failed.
   Later revisions take a new number.
   If another process takes the destination during export, retry to
   choose a free number. Earlier packages stay intact.

### Media tools

Media commands resolve the complete known portable bin/ FFmpeg toolset
without PATH configuration, or installed absolute PATH entries. The
same resolver powers preview, speech extraction and export. Windows
packaging can optionally include a locally supplied toolset and notices.
Public binary redistribution, clean-machine provisioning/driver
qualification, embedded playback and semantic ranking remain release gates.

## Building the editor

From `rust/native-desktop`, run `cargo test --locked` and
`cargo build --locked --release` for the standard desktop with nearby
pairing. For a local editor with file-based handoff only, add
`--no-default-features --features editor` to either command. Use the
native Rust target and a compatible FFmpeg, FFprobe and FFplay suite.
The editor uses the same subprocess and progress code on Windows and
macOS. Windows hides console windows for child tools. Run playback,
audio-device, folder-permission and cancellation checks on each target
before distribution.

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

**Burn editable timed words into video** is optional. For the active range,
Export shows the first and last nearby transcript words. **Check In** or
**Check Out** flags timing within 120 ms of an edge or crossing it. This
hint uses the project transcript even with a separate SRT override. Use
**Across In** and **Across Out** to hear adjacent speech. The hint covers
one active range only. Verify every clip in a batch.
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

For CLI frame previews, `--framing=role` uses the role at matching
saved clocks and source framing for arbitrary ranges. If matching roles
disagree on the layout, choose an explicit
layout. An edit to the caption clock, range or resolved layout invalidates
the editor's styled preview.

CLI package flags include --framing=source or --framing=fit (default role),
--burn-captions, and optional --normalize-audio. The preview command
--preview-export-frame PROJECT OUTPUT.png START END AT accepts the same
framing/burn flags and crop-X-Y (0-100) for preview. Manual crop export
requires the editor's current reviewed preview.

Windows uses native common file and folder dialogs. macOS uses system
choosers through `osascript` and still needs on-device qualification.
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
word clocks. Review a match to load nearby context at exact timestamps.
Use **Add** to keep the draft. Search is bounded to 100 displayed
matches and invalidated by a changed source or edited word. The native
CLI --acoustic-review PROJECT CACHE generates the same source-bound
waveform cache and prints aggregate counts only. The optional reaction
scan runs separately from the waveform.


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


## Local review decisions

Open **Moments** and choose **Explore** or **All**. Use **Play** for the
original context, check both edges, and adjust In and Out if the question,
answer or reaction needs more room. Choose an optional reason and press
**Keep**, **Not a clip**, **Wrong boundary** or **Abstain**. A decision
records the proposed and currently edited times. It leaves the selections,
framing, caption edits and media exports alone. Adding a clip, opening a
candidate, hearing an apparent laugh or loading a listening list never
records a judgment. **Picks** and **Reactions** keep their separate
session-only marks. Approval to publish always remains separate.

**Play next** defaults on. The editor saves the decision locally before
starting the next unrated candidate in the current queue. Switch it off
to stay on the proposal. Unsaved name, role, selected-clip or caption edits
hold the current item open. A failed save leaves the item and decision
unchanged. **Clear** removes one judgment. **Undo** can reverse the last
20 saved decisions or clears, including after restart. **Shortlist** shows
Keep and Wrong boundary. **Unreviewed** skips rated proposals. Progress
counts cover current proposals, including ones hidden by the rating filter.
The totals below include all ratings for this source and transcript,
including older ones no longer proposed. Neither count measures listening
time or verifies speech recognition.

Open the matching project again and press **Resume** in Moments to return
to the saved proposal and review mode. It starts playback. If a proposal
has disappeared, choose a new item. The app never substitutes the new
occupant of the old row. Save a project revision as usual to keep other
work such as caption and timeline edits. Corrected transcript words or times
start a separate review history. Reopen the earlier transcript to access its
old decisions. Confidence-only changes leave history intact.

The local review store lives under **ClipCaptionAI/reviews** in Windows
Local AppData, macOS Application Support or the Linux XDG data directory.
It binds the verified recording SHA-256 to a digest of its timed words.
The per-candidate ID uses the source digest and original millisecond interval,
independent of queue position and corrections. Local writes use a locked,
synced temporary file and atomic replacement. A stale writer must reload.
The first use can seed v1 project judgments, marked **legacy_unverified**.
Existing snapshots are never rewritten. The local history takes precedence
once committed, so a cleared old label stays cleared.

**Export JSON** creates a separate version 2 file in the local review
folder's **exports** subfolder. The status shows its path. It contains
source and transcript fingerprints, proposed and edited clocks, stable IDs,
recipe, controlled reason, decision and origin. The model fingerprint can be
unknown for previously saved transcripts. Audio, captions, project paths,
media names, undo history and cursor are omitted. The stable decision keys
are **good**, **reject**, **needs_trim** and **abstain**. **explicit_operator**
means the decision control was used. It does not authenticate the person.
Keep test sessions, editorial proposals, listening annotations and legacy
judgments out of human evaluation sets. Hold out whole sources for future
testing. No automatic training, re-ranking or upload occurs.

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
