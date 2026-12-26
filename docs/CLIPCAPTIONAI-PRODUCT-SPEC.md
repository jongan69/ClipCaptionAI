# ClipCaptionAI product and implementation specification

Status: proposed product contract, December 21, 2026. The [editor integration spike](EDITOR-INTEGRATION-SPIKE.md) is the evidence companion. Success means a new contributor can pick a work package, build it against the same data model, and show exactly how it qualified. Release claims require the corresponding evidence.

## What we are building

One application with two starting points and one Rust media, project, analysis, caption and export pipeline.

| Start | User brings | User gets |
| --- | --- | --- |
| **Sort footage** | A folder, multiple volumes, or a large shoot | A searchable index, local transcripts, suggested A-roll and B-roll, reviewed trimmed selects, and either a native Resolve project or an organized export folder |
| **Make a short** | A handful of originals or selects from a shoot | An ordered short timeline, generated and editable captions, original caption styles and animation, and final video with captions burned in when selected |

The first screen shows only these choices and **Open project**. Both workflows should feel like a small editing bench. The large project starts with a sorting queue and source preview. The short starts with a sequence and caption controls. The app uses explicit source ranges and preserves originals. It does not need accounts or cloud inference for local work.

### Product vocabulary

- **A-roll** is a range with usable primary dialogue for this project. A clean interview answer qualifies. Chatter, bleed, applause, or a line from an unrelated scene does not automatically qualify.
- **B-roll** is visually usable footage without usable primary dialogue. It can include ambience, music, room tone, or irrelevant speech. A silent but unusable frame does not qualify.
- **Review** is a provisional state for overlap, ambiguous language or speaker, off-camera narration, dual-system audio, low confidence or decode issues. **Excluded** omits a range from deliverables. Preserve the source and allow users to recover any range.
- A **select** references one source with explicit in/out and optional handles. A **sequence** orders selects at record positions. AI suggests. The user's decision wins.

## Where the repo is now

Public main contains a Rust desktop workbench, headless CLI, and a local browser single-clip view. The native project currently binds to one original, supports up to 200 selects with a three-minute range limit, and has still-frame preview, batch MP4/SRT sidecars, and restricted, source-referenced OTIO. It does not yet provide large-project native ingest, auto transcription in that workbench, animation, a sequence editor, or native Resolve project generation. The separate FireVault and Bun tools provide existing discovery, transcript, analysis and rendering pieces to inspect for reuse. They are compatibility evidence rather than capabilities of the Rust desktop build. See the [native quickstart](NATIVE-DESKTOP-QUICKSTART.md), [FireVault moment discovery](FIREVAULT-MOMENT-DISCOVERY.md), and [native prototype evidence](https://github.com/jongan69/ClipCaptionAI/pull/72).

## Workflow A — Sort a large shoot

1. Add one or more roots without copying media. Scan a configurable set of formats and show file count, bytes, duration, missing/offline paths, audio streams, and projected working disk. The user can start browsing while analysis continues.
2. Analyze every available file locally. Probe video and audio first. Use voice activity detection to prioritize speech; transcribe detected speech with a pinned local model. Record coverage for silence, files without audio, decoder failures and intentionally skipped streams. The app must distinguish “analyzed, no speech” from “not analyzed.” Offer a high-recall mode and manual analysis of missed ranges.
3. Detect useful windows at source shot and speech boundaries. Suggest A-roll for credible, coherent, relevant dialogue. Suggest B-roll where a clip shows visually usable material with no accepted primary dialogue. Add short, nonoverlapping boundary handles by default, preserving user ability to re-trim. Prefer fewer confident suggestions to an exhaustive list of tiny cuts. An editor can search the transcript, audition dialogue, check the video, change the role, trim, split, merge adjacent ranges, keep or omit. Preserve words visible around the current cut so the editor can retain setup and payoff.
4. Leave complex decisions visible in Review. In mixed clips, propose A/B subranges where reliable. A source with important off-camera interview audio can be A-roll even when the pictured camera is a cutaway. A visual section from another camera becomes B-roll only after the relationship is established or the user confirms it. Keep language, confidence, quality, and “why suggested” evidence compact.
5. Export approved ranges only. Offer **Resolve Project**, **Resolve timeline (portable)**, and **A-roll / B-roll folders**. Display the output size forecast under the chosen render profile. Exporting compact selects saves space in the handoff. It does not remove footage or free the disk occupied by originals.

### Scale and offline requirements

- Store the catalog, jobs, revisions, and analysis coverage in a transactional workspace store. Keep mutable indexes and optional derivative media on an explicitly chosen working disk. Use one writer per workspace and versioned migrations. Keep immutable original ranges and edit revisions distinct from transient working files.
- Probe and inventory incrementally. Then decode bounded audio chunks with padding or overlap, align to original stream time, and checkpoint after each complete chunk. Use separate budgets for source I/O, workers, RAM and scratch. Stream audio where possible. Make proxies and thumbnails bounded and lazy. Avoid re-decoding a source once per candidate. Fast provisional metadata and eventual byte verification are distinct states.
- Cache across ranges and projects using verified source or canonical audio identity, stream/channel and time map, extraction settings, model/version, language and inference parameters. Only schedule uncovered ranges. Deduplicate overlap by interval and aligned token evidence. Changing style, label, output codec or clip boundaries must not retranscribe already covered source. If original bytes change, invalidate the binding and retain earlier revisions for recovery.
- Support cancel/resume, optional idle operation, external-disk unplug/replug, startup recovery and a low-space pause. Warn and allow retry for encrypted/corrupt or unsupported media. An existing partial result must never become a completed export. No implicit network calls or cloud fallback for ingestion, analysis, sorting or rendering. Acquire and verify model files ahead of offline operation and document optional human-initiated model downloads.
- Use measured workload duration and throughput to report ETA. Example only: 500 GB at 100 Mb/s averages 11.1 media hours. Reading those bytes once at 80 MB/s takes about 1 h 44 m before other work. A 1.5 Mb/s proxy for those hours adds about 7.5 GB. Storing every mono 16 kHz 16-bit audio sample adds about 1.28 GB, avoidable by streaming. A verified 500 GB archive copy needs another 500 GB. Transcription time is candidate speech hours × measured real-time factor, adjusted for worker contention. Report I/O, decoding and inference separately so these numbers are not mistaken for benchmarks.
- Start with a pinned whisper.cpp CPU baseline and one qualified acceleration tier. Validate local VAD, language selection, quiet speech and multilingual audio. Keep timestamp alignment in the Rust pipeline. A published upstream issue reports token/segment time-axis disagreement with some VAD configurations. Verify the exact build and remap to source PTS or fall back to cue timing before enabling word highlight. [whisper.cpp CLI](https://github.com/ggml-org/whisper.cpp/blob/master/examples/cli/README.md), [upstream VAD timestamp issue](https://github.com/ggml-org/whisper.cpp/issues/4046).

### Large-project deliverables

~~~text
Shoot-selects/
  manifest.json
  A-roll/
    001-interview-answer.mp4
    001-interview-answer.srt
  B-roll/
    001-arrival-cutaway.mp4
  Editorial/
    selects.otio
    project.drp             only from a verified Resolve session
    relink.json
  review-report.md
~~~

The user chooses one destination profile. Folder mode creates only approved media and supporting notes. An explicit option adds chosen originals or edit proxies. Project mode can reference originals without creating copies. Include ordered ranges, handles, roles and source identities in a manifest. Make filenames readable, bounded and collision-safe with stable IDs in the manifest. Captions retain transcript text for exported speech, using clip-relative times when paired with a single media file. Preserve editable sidecars independent of any burned reference.

**Use the vendor's API to generate native Resolve artifacts.** The Studio bridge creates or uses an explicitly chosen scratch project, imports or places media and verified ranges, and uses Project Manager `ExportProject` for `.drp`. A native timeline can be exported as `.drt` using Resolve's timeline API when supported by the host. These are project/timeline files referencing media and need original access or a relink map. An optional `.dra` archive can include media and may be much larger. Defer it until archive controls, storage size and restore are qualified. A native format is supported only after a clean import/restore in a separate test library with exact audio and video conform. When Studio or the bridge is unavailable, offer OTIO and source references. [Blackmagic project export](https://documents.blackmagicdesign.com/UserManuals/DaVinciResolveReferenceManual.pdf#page=76), [Blackmagic archive options](https://documents.blackmagicdesign.com/UserManuals/DaVinciResolveReferenceManual.pdf#page=92), [Resolve Editor's Guide](https://documents.blackmagicdesign.com/UserManuals/DaVinci-Resolve-18-Editors-Guide.pdf#page=136).

## Workflow B — Make a captioned short

1. Add clips from disk or drag accepted selects from Sort footage. Show one primary video row, an optional B-roll overlay row, a caption row, and a preview. Reorder, trim, split, remove, and undo. Choose portrait, square, or landscape with explicit crop/fit and reposition. In the initial scope, use hard cuts, basic gain/mute, and optional B-roll with an explicit overlay range. Preserve the underlying primary dialogue by default.
2. Select **Auto captions** and a recognition language or auto-detect. Reuse compatible source transcript coverage and project it onto the sequence. When the user changes an edit, update the affected caption intervals from the same source words. For reordered footage, calculate offsets using the authoritative sequence, never by concatenating SRT text blindly.
3. Give the user a caption editor with playhead/word sync and a correction list. Correct, insert, delete, split, merge, group, retime or restyle cues. Editing caption text does not trim the underlying video. If transcript-based video editing is enabled, show proposed cuts and require a distinct Apply action with undo.
4. Pick an original style, preview its animation, and export a clean MP4 plus SRT/WebVTT, a burned-in MP4, or both. A clear export screen shows resolution, rate, orientation, audio and caption output. Keep caption-free source suitable for editing again.

### Caption capability contract

CapCut provides the comparison for outcomes, from basic auto captions to paid and advanced caption workflows. Its entitlements and capabilities change by plan, device, account and region. This spec uses an explicit, expandable functional inventory. Implement original presets, artwork, assets and UI, and use redistributable fonts and models. Exact proprietary templates or a subscription-by-subscription clone have no place in the definition of done. [CapCut Auto Captions](https://www.capcut.com/help/how-to-recognise-subtitles), [free and premium caption examples](https://www.capcut.com/resource/how-to-create-auto-captions-for-free), [CapCut captioning workflow](https://www.capcut.com/resource/video-caption-generator).

| Capability | First public short editor | Complete caption milestone |
| --- | --- | --- |
| Local ASR | Audio track choice, language, auto words/cues where available, punctuation, confidence review and per-range regeneration | Supported multilingual accuracy matrix, code-switch behavior and optional local speaker detection with editable labels |
| Correction and timing | Edit text, edit cue start/end, split/merge, insert/delete, undo/redo, manual captions, SRT import/export and WebVTT export | Find/replace, repeatable batch edits, saved caption presets, configurable wrap/segmentation rules, supported ASS import subset with warnings |
| Static styling | Original presets, font, size/weight, alignment, fill, stroke/shadow, backplate, placement and safe areas | Per-word formatting, custom fonts with explicit licensing, multi-track and independently styled bilingual lines |
| Animated short-form captions | One phrase reveal and one reliable timed word highlight, with plain cues where alignment is uncertain | Original per-word reveal/progress fill, karaoke, accent/background highlight, keyword emphasis, pop/slide/fade, controllable speed/easing and strength, editable highlighted words |
| Advanced editorial assist | Clear low-confidence words and an explicit manual preview | Local bilingual translation/alignment, speaker styles, editable filler/pause suggestions and separate approved transcript cuts. Treat lyrics as a separately tested alignment mode with rights-cleared assets and imported timing fallback. |
| Output | Clean video, SRT/WebVTT and burned MP4. Distinguish editable text and pixels. Report the caption track used. | Independently exportable tracks and caption style recipe plus intended layout in the project. Burn-in gives target appearance. Editable interchange carries supported semantics and reports style loss. |

[CapCut word emphasis](https://www.capcut.com/tools/video-keywords), [CapCut bilingual subtitles](https://www.capcut.com/help/bilingual-subtitles), [CapCut's subtitle editing and export discussion](https://www.capcut.com/resource/auto-captions-ai-video-editor).

### Caption and render architecture

- Separate **source transcript**, **sequence caption cues**, and **style recipe**. Transcript records exact source coordinates or best-available alignment, words that need review, and model/stream identity. Sequence cues have stable IDs and derive from the current timeline revision. Human edits, locked text/time and regeneration conflicts are stored explicitly. Styles reference licensed fonts, layout region, style overrides and time-based effects. Version all three formats.
- Use rational/integer source and sequence timing. Intersect captions with the exact trim, shift to record start, and round once at export. Cap karaoke to valid word intervals. If a cue is supported but word alignment is missing, render the phrase in its ordinary style and show a review state for word effects.
- Start with an ASS/libass adapter for styles it can render consistently. Prototype the richer motion and typography with a single deterministic overlay model that can render to preview and export, instead of writing separate motion algorithms for CSS and FFmpeg. Use shaping and bidi support for mixed Arabic/Hebrew, numbers and CJK. Have explicit fallback fonts, line-wrapping, bounded box metrics and missing-glyph reporting. Store original preset definitions in versioned data. Respect asset and font licensing. [FFmpeg subtitles filter](https://ffmpeg.org/ffmpeg-filters.html#subtitles), [libass](https://github.com/libass/libass).
- Compose crop/fit before choosing caption placement. Preview the same scene resolution/aspect and safe-area policy in export coordinates. Use two sample backgrounds and a longest cue as part of review. Export H.264/yuv420p AAC MP4 first. Put device-specific codec profiles behind independent verification. An optional preview overlay is an aid. Require final encoded frame checks for caption timing and appearance.
- Autosave through atomic project revisions with undo and recovery. Export uses an immutable approved revision. Never attach an old caption render to a new edit without a matching revision. Keep render/retry state and source inputs separate from application preferences.

### Mobile caption companion

The [offline iPhone captions plan](IOS-OFFLINE-CAPTIONS-PLAN.md) specifies the native media architecture, on-device transcription options, TestFlight scope and physical-device release criteria for the phone version of Workflow B.

## Shared implementation decisions

1. Multiple physical sources per project are essential. Migrate the versioned single-source model by wrapping existing source and selects into the new representation. Keep old files readable. Define source asset, source-video time and PTS, transcript coverage, select, timeline clip, caption cue, style, and export receipt types.
2. Keep one engine. Desktop runs offline with a native UI and local workers. CLI uses the same domain functions. The local web preview can share the engine through a bounded service. Phone/browser access to another machine requires a separate authenticated control and preview plane. Design it around review, approvals and lightweight proxies. Running deep inference on every phone is outside the desktop offline requirement.
3. Reuse assets and operations by contract. Compare FireVault indexes, existing Whisper/local-story jobs, and the current export and OTIO modules. Port only compatible measured stages, preserve their good behavior, avoid requiring private cloud code, and retire compatibility paths only after verified parity. Keep optional engines behind stable worker boundaries. Review licensing and model weights separately from source code.
4. Failure classification needs to be user-visible. Mark files unavailable, changed, unsupported, or needs review. Mark stage and destination progress separately. Keep estimates, work run receipts and warnings machine-readable. Show details when needed and keep the day-to-day surface small.
5. Treat user files and transcripts as data. Prevent role-suggestion/model outputs from acting on files, running commands or publishing. Only approved artifacts go to the export target. Distinguish local render, editor conform, cloud transfer and social publishing.

## Work packages and definition of done

Each work package needs versioned source, a fixture, reproducible steps, a manual artifact or readback, a failure/recovery case, and an explicit support boundary. A passing unit check does not qualify a real editor or platform. Work can proceed in parallel where dependencies allow.

| ID | Build | Depends on | Done when |
| --- | --- | --- | --- |
| CCA-01 | Multi-source project schema, compatibility read and durable queue | Existing Rust project library | Old project opens, two sources with same basename stay distinct, restart preserves ranges and jobs, moved source relinks with identity check |
| CCA-02 | Large-library inventory, probe, workload budgets and progress | 01 | 300–500 GB fixture scanned in place without full copy, partial results visible, low-space/unplug/corruption tested, RAM and scratch measured |
| CCA-03 | Local ASR/VAD worker, transcript cache and exact time mapping | 01–02 | Network-isolated fixture passes, reused coverage confirmed after restart, quiet dialogue and false speech cases documented, VFR and offset timing checked |
| CCA-04 | A/B/Review queue and trim review | 01, 03 | Real footage shortlisted with rationale; user overrides persist; trim/split/merge, context handles and exclusions verified; source hash unchanged |
| CCA-05 | Folder exporter and Resolve conform proof | 01, 04 | A/B files, manifest and captions relink correctly; Resolve imports portable timeline with exact source in/out and audio track checks; codec and platform envelope recorded |
| CCA-06 | Studio bridge and native project export | 05 | Creates an owned project or approved scratch target, exports `.drp`, confirms reimport in a separate library and relink, no duplicate upon uncertain retry |
| CCA-07 | Short-form timeline and primary/cutaway placement | 01 | Multi-source single-sequence edit, playback, trims, reorder and undo, explicit portrait crop and audio behavior, reopened revision unchanged |
| CCA-08 | Caption editor and baseline renderer | 03, 07 | Generates and edits captions offline, SRT/WebVTT and matching burned MP4; safe margins and timing checked on clean fixtures, long lines and dark/light footage |
| CCA-09 | Complete caption feature tiers | 08 | Original animation and emphasis presets, style customization, verified word timing, reviewed bilingual/speaker workflows and nondestructive suggestions tested on supported languages |
| CCA-10 | First public package and end-to-end proof | 04–08 | Clean OS installation, local first-run fixture, pinned dependencies, clear licenses, online/offline matrix, restart/relink, play final short on actual device and verify Resolve import. Confirm folder handoff in CapCut separately. |

**First useful public cut.** Complete packages 01–05 and 07–08 for a named OS and input envelope. Deliver native `.drp` only once 06 is verified on the stated Resolve edition/build. Define the complete caption milestone through 09 and its feature checklist, rather than leaving it as an undefined visual-parity target. Package 10 extends support platform by platform, with browser/mobile hosting as a separately owned release lane. Exact CapCut native editable timelines remain a vendor-dependent opportunity.

### Fixtures and objective acceptance

Use generated test media for timing and a permission-cleared large real shoot for usefulness. Include long interviews, mixed camera media, silent b-roll, off-camera voiceover, bleed, background chatter, low speech, music with lyrics, overlapping speakers, corrupt files, Unicode filenames, duplicates across drives, nonzero timecode, phone VFR, OBS MKV, and dual-system audio. Have a human annotate enough representative ranges to measure A/B precision, recall and review abstention for each category. Compare against manual workflow on identical hardware.

| Area | Evidence required |
| --- | --- |
| Scale | Inventory time, time to first useful select, coverage of original analyzable audio, bytes read/written, wall time vs media duration, peak RAM/VRAM and scratch. Interrupt, relink and resume. Committed compatible transcript ranges must be reused. |
| A/B quality | Human comparison and correction counts per role. No audio detection alone makes an irreversible decision. Exclusions are reversible and every accepted select keeps source identity and explicit trim. |
| Media fidelity | Expected duration/frame counts for CFR, documented VFR behavior, A/V sync against flash/clap anchors, exact Resolve source-in/out and audio mapping for supported sources. Compare actual clips, not only JSON or file existence. |
| Captions | Check text and offsets using clean and noisy dialogue, first/last cues, Unicode, emoji, RTL and CJK, wrap, overlap, word highlight and bilingual review. Resolve/CapCut sidecar import compared at real playhead positions on supported versions. |
| Export recovery | Disk-full and cancelled export, collision, rerun and source moved mid-job. No overwrite or data loss, no completion receipt on partial work, completed artifact files readable and linked or explicitly reported offline. |
| Privacy and release | Physical clean installation, disconnected inference/render after setup, network request observation during offline tests, licence checklist for fonts/models/codecs, and explicit approval for any optional transfer. |

Define quantitative quality and latency thresholds with the first measured pilot and publish actual results with the exact model, media and hardware. Hard guarantees for acceptance are byte-preserved originals, exact supported conform, recovery without duplication, no cloud inference in local mode, and output status backed by evidence.
