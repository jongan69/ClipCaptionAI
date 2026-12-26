# DaVinci Resolve and CapCut integration research

Research checked December 21, 2026. Scope is ClipCaptionAI's public Rust editing workflow at main commit `51521b6`. Vendor documentation, installed SDK documentation, and live observations are identified separately. The output of this spike is an integration design and a verification plan.

## Decision

Build **one portable editorial handoff** with two useful destinations. Resolve gets editable cuts that reference original footage. CapCut gets clean selects and editable subtitle sidecars. Then build an optional **Resolve Studio local bridge** that sends an approved set of selects into a new, verified timeline. Pursue an editable CapCut draft through an authorized first-party integration only after CapCut confirms an independent-app contract.

This puts ClipCaptionAI before the finishing editor. A video producer or assistant editor can review footage, mark selects, label A-roll and B-roll, prepare captions, and deliver an organized first assembly without copying timecodes by hand. The editor retains the original media, explicit cut points, and control over the project.

| Path | Practical value | Evidence | Recommendation |
| --- | --- | --- | --- |
| Resolve .otio import | Editable sequence backed by original footage | Blackmagic documents the format. ClipCaptionAI's existing output was read by OpenTimelineIO 0.18.1. Resolve conform remains unverified. | First qualification target |
| Resolve Studio local scripting | Create or populate an explicitly chosen project and new timeline, add markers, check results | Installed scripting API and live read-only connector verified on Windows Studio 21.2.0.6. Write path requires scratch-project proof. | High-value second phase |
| Resolve Studio Workflow Integration | Review and import from inside Resolve | Vendor provides Electron/JavaScript panel and script examples. Availability depends on OS and edition. | Add after the local bridge proves recurring use |
| CapCut Desktop/Web media and SRT | Import selected footage and edit captions within CapCut | CapCut officially documents media and SRT import. ClipCaptionAI output shape is verified locally. Live editor import is pending. | First qualification target |
| CapCut × Codex/ChatGPT | User-authorized editable AI draft and timeline workflow in supported hosts | CapCut documents first-party MCP integration. A third-party embedding or direct desktop API contract remains unconfirmed. | Explore with vendor, independent of launch |
| Pippit, ModelArk, TikTok | Optional asset generation, commercial video jobs, or publishing | Public APIs are documented, each with its own account and product boundary. | Separate product decisions |

Sources for the main distinction. [Blackmagic OTIO guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_18.5_New_Features_Guide.pdf#page=10), [Resolve Studio](https://www.blackmagicdesign.com/products/davinciresolve/studio), [CapCut subtitle import](https://www.capcut.com/help/how-to-import-subtitles), [CapCut × Codex](https://www.capcut.com/tools/capcut-x-codex).

## What ClipCaptionAI already has

- The desktop app, CLI, and local browser workbench share Rust media processing. The native app can store ordered A-roll, B-roll, and clip selects and relink a moved original with a SHA-256 check. The browser workbench exports one clip and currently binds to loopback.
- Batch export writes source-framed A-roll/B-roll, vertical clips, retimed per-clip UTF-8 SRTs where source cues overlap, and a completion manifest. Source-framed MP4s are re-encoded derivatives. Original framing does not imply original codec, bit depth, color metadata, or multichannel audio.
- The OTIO exporter emits original-media references, named cuts, role metadata, and Video plus Audio tracks when applicable. Its deliberate eligibility subset is one video stream, at most one audio stream, zero start, constant frame timestamp spacing, and no embedded timecode. It checks the presentation grid and accepts millisecond endpoints that resolve to frames within its alignment tolerance. It rejects Windows UNC paths and uses host-specific absolute file URIs.
- The synthetic three-select sample read back source-in and duration pairs of (15, 60), (120, 60), and (255, 60) in both tracks at 30 fps. The installed Resolve connector returned Studio 21.2.0.6, a project manager, and an accessible Media Pool with an import method. There was no active timeline in the read-only probe. Earlier attempts to create an isolated test project through that connector returned no project. The original Resolve import and conform are open. This spike issued no writes to an editor project.

[Native desktop quickstart](NATIVE-DESKTOP-QUICKSTART.md), [PR #72 evidence](https://github.com/jongan69/ClipCaptionAI/pull/72), [OTIO exporter at the studied revision](https://github.com/jongan69/ClipCaptionAI/blob/51521b60cbdc6a8d69922a1f9101a1aec2abc86c/rust/native-desktop/src/handoff.rs).

## DaVinci Resolve

### Interchange and supported automation surfaces

**OTIO is the first path.** Blackmagic documents importing .otio and .otioz via the Timeline import command. Plain OTIO is timeline metadata and references. OTIOZ adds media to an archive, potentially full originals. A portable plain OTIO still needs the corresponding files and sometimes an explicit relink. Resolve's same-application project and timeline packages have their own workflow. Use vendor import and export facilities for Resolve-native packages. [Blackmagic OTIO guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_18.5_New_Features_Guide.pdf#page=10), [OpenTimelineIO bundle specification](https://opentimelineio.readthedocs.io/en/latest/tutorials/otio-filebundles.html).

**Local Python or Lua is the highest-value native integration.** Blackmagic lists external scripting and Workflow/MAM under Studio desktop. The published feature matrix excludes the Mac App Store distribution for those features and lists no iPad support. The manual distinguishes Console-only access, Local external access, and Network external access. Use the installed editor's Local setting, with an explicit user action. Python is a thin adapter and Rust owns all editorial decisions, validation, files, and receipts. Local Resolve access does not follow from a browser session on another machine. [Resolve 21.1 feature matrix](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_Studio_21_Features.pdf), [External scripting preferences](https://documents.blackmagicdesign.com/UserManuals/DaVinci_Resolve_21.1_Reference_Manual.pdf#page=106).

The installed `Developer/Scripting/README.md` documents bundled ResolvePython for 21.1+ and vendor module locations for other supported setups. Detect the host and version, reference the customer's own vendor install, and keep the script narrow. The connector used for this research shows that a controlled Resolve scripting session can work. It is not evidence that ClipCaptionAI can depend on Codex tooling or distribute the vendor library. [Blackmagic developer-doc location and integration updates](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_20.1_New_Features_Guide.pdf#page=8).

**Workflow Integrations is an alternate entry point.** The installed vendor `Developer/Workflow Integrations/README.txt` describes desktop Electron panels with plugin metadata, a vendor bridge module, and JavaScript examples. It lists panels on Windows/macOS and scripts on Windows/macOS/Linux. A minimal panel could show the selects queue, run a user-approved import, and surface conform warnings in Resolve. It adds host Electron compatibility and packaging work. The external runner proves the editorial flow first. Avoid maintaining two implementations of conform or a separate panel-specific media catalog. [Resolve Studio workflow integrations](https://www.blackmagicdesign.com/products/davinciresolve/studio), [Resolve versioned developer guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_20.1_New_Features_Guide.pdf#page=8).

**Fusion tools, DCTL, OpenFX, and codec plugins solve other problems.** They can be valuable for finish effects, graphics, transforms, or encoding. They are separate SDKs and do not inherently provide project and media-pool automation. An editor handoff does not need a renderer plugin. Include these in a later study only when a specific effects or render requirement justifies it. [Fusion Fuse SDK](https://documents.blackmagicdesign.com/UserManuals/Fusion_Fuse_SDK.pdf), [Resolve Studio developer features](https://www.blackmagicdesign.com/products/davinciresolve/studio).

### API candidate map

The installed 21.2 SDK and connector API reference expose these families. Confirm signatures and overload behavior on each supported version. Several older positional overloads have newer dictionary forms. Examples here identify operations to qualify.

| Editor job | Candidate APIs | Integration design and acceptance proof |
| --- | --- | --- |
| Identify destination | `GetVersionString`, `GetProductName`, `GetProjectManager`, `GetCurrentProject`, `Project.GetUniqueId` where available | Confirm edition and exact destination. Capture the target identity before a write and re-check it immediately before applying. A project name alone is insufficient. |
| Organize originals and proxies | Media Pool folder operations, `ImportMedia`, `GetClipProperty`, `GetMediaId`, `RelinkClips` | Create one owned bin inside the approved project. Resolve paths using the manifest and validate media identity before reusing a clip. Verify library readback and relinking where the scope allows it. |
| Conform a rough cut | `ImportTimelineFromFile`, `CreateTimelineFromClips`, `AppendToTimeline`, `SetCurrentTimeline` | Prefer an imported OTIO baseline. Scripted append is useful for selective or incremental workflows after frame offset semantics are measured. Store the resulting timeline ID and report the actual imported objects. |
| Read a timeline | `GetTrackCount`, `GetItemListInTrack`, item source in/out and record start/end methods, `GetDuration`, `GetMediaPoolItem` | Verify track types, ordered exact source/record ranges, linked media, and A/V. An import return value is a useful checkpoint, with playback and source-range proof separate. |
| Mark editorial decisions | Media pool, timeline, or item `AddMarker`, `GetMarkerByCustomData`, and metadata/clip-color methods where supported | Use a stable ClipCaptionAI select ID in owned marker custom data. Qualify coordinate basis for each marker type. Treat labels, role colors, and notes as removable metadata and preserve an editor's existing markers. |
| Pull an editor revision back | `Timeline.Export` with documented type, timeline readback, and durable asset identifiers | Import only an explicitly exported revision. Diff supported hard-cut decisions against the prior revision. Keep unsupported changes as an editor reference and surface what was excluded. |
| Captions | Manual SRT import, documented `CreateSubtitlesFromAudio`, subtitle render/export options | Existing SRT cues and Resolve-generated subtitles are different operations. Qualify SRT import through the UI first. No claim here of a supported arbitrary styled-caption cue CRUD path or portable caption styling. |
| Controlled proof renders | `GetRenderFormats`, `GetRenderCodecs`, `SetCurrentRenderFormatAndCodec`, `SetRenderSettings`, `AddRenderJob`, `StartRendering`, `GetRenderJobStatus` | Later, select a supported local preset and queue only an owned job. Verify output receipt with media probe and visual playback. Avoid global render stop and queue clearing, which can affect other jobs. |

Evidence sources for this table include Blackmagic's installed `Help → Documentation → Developer` and public notes on OTIO options and scripting evolution. Readback and new timeline creation should be repeated using the installed API documentation on the exact target version. [Resolve 19 scripting improvements](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_19_New_Features_Guide.pdf#page=12), [Resolve release notes](https://www.blackmagicdesign.com/support/partial/llm-release-notes-summary).

### Highest-value Resolve workflows

1. **Interview or podcast stringout.** Send accepted spoken selects to a new timeline referencing full originals with room to trim. Add source timecode, transcript snippets, and decision markers. Qualify one track pair and clean audio first. Keep isolated mic tracks or synced dual-system audio as an explicit later case.
2. **Assistant-editor logging.** Import role-labeled originals into an owned bin and add searchable source markers for standout moments, takes, tone, or technical issues. Preserve human notes and allow a batch to be rechecked without creating dupes.
3. **B-roll review.** Export an ordered selects timeline with role metadata and an optional cutaway sheet. Role alone does not imply a record position or an overlay. Layer B-roll on a separate video track only after the editor supplies an anchor, duration, and source range.
4. **Finish and return.** Retrieve an editor-approved exported timeline as a new revision and compare supported cut decisions. Preserve the finishing editor's grades, effects, audio work, and titles in their project. Use a reference movie and explicit warnings when information cannot round-trip.
5. **Proof render.** After conform, offer a local review file from an isolated render job. An editor stays in control of codec, audience, storage, and any later publishing.

### Scope for the first Resolve bridge

One host-local operation should produce **a new editable timeline plus a conform report**. The bridge should list the intended target and files, accept explicit confirmation, verify source fingerprints, import and confirm every expected item, and record the new timeline's stable ID. If the call fails after a possible write, look for the recorded owned target before suggesting a new attempt. Distinguish planned, written, imported, conformed, and rendered results. A scratch project or an explicitly chosen existing test project is the qualification gate. Editor-controlled finishing follows the handoff.

## CapCut

### Documented editing handoff

CapCut's help documents importing videos as media, then importing UTF-8 SRT as editable captions on Desktop or Web. Desktop also documents timed TXT. Mobile direct SRT import is unavailable in the current help. The documented route for editable mobile captions is to import on Desktop or Web and sync the CapCut project to the same account. Check actual plan, region, version, sync limits, and account surface before promising mobile delivery. CapCut's guidance for bringing a previous project into another edit uses a rendered-video transfer. Its Premiere guidance also describes importing rendered media or rebuilding from originals. These are strong reasons to ship a media-and-caption handoff and qualify any future editable ingest against a vendor contract. [Subtitle import](https://www.capcut.com/help/how-to-import-subtitles), [CapCut project reuse](https://www.capcut.com/help/import-a-previous-project-into-the-current-project), [Premiere-to-CapCut guidance](https://www.capcut.com/help/how-to-export-pro-project), [CapCut project sync](https://www.capcut.com/help/modify-history-task).

**Build a CapCut selects kit.** Export numbered clean MP4s plus matching SRTs and a human-readable cue sheet. Offer a single assembled reference MP4 with cumulative sequence-time SRT for editors who prefer a fast initial assembly. Per-clip SRT starts at zero again for each media file. The cue sheet must identify where to place each clip or how to apply offsets before importing captions into a multi-clip sequence. Keep an optional burned-in review file clearly marked and pair clean footage with editable captions. Retain the original media reference and source range in the manifest for deeper recutting. Qualify H.264/yuv420p and AAC on actual target surfaces, including non-English captions and portrait handling. [CapCut codec help](https://www.capcut.com/help/can-not-import-mp4-and-jpg-files), [Editable caption timing](https://www.capcut.com/resource/how-to-edit-subtitles-in-capcut-and-fix-their-timing).

### First-party MCP and public developer contracts

CapCut publicly documents **CapCut × Codex/ChatGPT**. It describes authorized assets, draft preparation, timeline refinements, and continuing an edit in CapCut. Its linked runbook describes an account-bound host integration on native Codex Desktop for macOS and Windows. Availability depends on surface, account, and region. This is evidence that CapCut has an editable-draft integration, and an excellent direction for a vendor inquiry. It does not establish a reusable endpoint, independent host registration, CapCut desktop project automation, permission to reuse a connector token, or a supported interchange format. No plugin was installed, account linked, footage uploaded, or draft created during this research. [CapCut × Codex](https://www.capcut.com/tools/capcut-x-codex), [CapCut's setup guide](https://www.capcut.com/resource/how-to-use-capcut-in-chatgpt).

I did not find a public CapCut contract that documents independent app registration with project read/write scopes, stable timeline primitives, native desktop automation, or import/export of editable OTIO or FCPXML. CapCut's terms mention APIs and SDKs in scope of the platform and restrict automated interaction and embedding outside express permissions. Public terms and a first-party integration announcement establish research leads. They do not authorize reuse of the underlying service or an unofficial local draft writer. A production integration needs a vendor-supported contract. [CapCut terms](https://article.capcut.com/clause/terms-of-service).

| Adjacent product | What its public interface does | Fit for ClipCaptionAI |
| --- | --- | --- |
| Pippit Opening API and official agent tooling | Key-authorized asset, generative/edit task, download, and selected publishing/analytics workflows for Pippit | Optional commercial video production connector. Its client license and API examples establish no right to a CapCut editor timeline. Validate eligibility, quota, billing, media rights, retention, and exact artifact first. |
| BytePlus ModelArk Dreamina/Seedance | Asynchronous model-based media generation and editing jobs | Optional asset generation. The returned media joins the library as a derivative. Maintain separate user approval for upload and generation. |
| TikTok Content Posting / Share Kit | TikTok authorized upload, inbox handoff or posting depending on API and scope | Publishing or TikTok mobile sharing. A TikTok draft or inbox receipt is distinct from a CapCut editing project. |
| CapCut Teams/Spaces | Account and project syncing through supported CapCut surfaces | Useful collaboration handoff after import. It is not a demonstrated ClipCaptionAI API surface. |

[Pippit Opening API](https://www.pippit.ai/templates/opening-api?lang=en), [Pippit official developer tooling](https://github.com/Pippit-dev/pippit-skills), [ModelArk video generation API](https://docs.byteplus.com/en/docs/modelark/create-video-generation-task-api), [TikTok Content Posting API](https://developers.tiktok.com/docs/en/content-posting-api-overview), [TikTok Share Kit](https://developers.tiktok.com/products/share-kit).

### What to ask CapCut

Before planning a connector, request written confirmation of an independent desktop or web client's onboarding path, sandbox, allowed transport, OAuth/app scopes, quotas, commercial use, distribution and brand constraints, and target region availability. Ask specifically whether we can create an editable draft from local or preauthorized media, set exact per-asset source trim and sequence placement, import text cues, preserve rights and account boundaries, open the result for the user, and retrieve an ID and stable confirmation later. Ask about maximum sizes and duration, upload expiry, user review before cloud transfer, ownership, deletion, telemetry, and export/readback. Require an official sample and a supported way to reconcile failed or repeated requests. Evaluate the answers against the portable file workflow and retain that workflow as the default until a real pilot demonstrates a benefit.


## Shared editorial contract

Keep source identity, cuts, notes and captions authoritative in Rust. Export destination-specific files from the same validated revision and attach observed editor receipts to that revision. A return from the finishing editor creates a new revision.

~~~mermaid
flowchart LR
    A[Originals and proxies] --> B[ClipCaptionAI selects and captions]
    B --> C[Versioned handoff]
    C --> D[OTIO and original references]
    C --> E[Ordered media and SRT]
    D --> F[Resolve]
    E --> G[CapCut or another editor]
~~~

| Contract section | Fields to preserve |
| --- | --- |
| Revision | Schema version, project and revision IDs, parent, build, destination profile |
| Original | Logical ID, digest and size, portable locator, source timebase, timecode/drop-frame mode, start PTS, channel layout and color/orientation where known |
| Proxy | Original and derivative IDs, codec profile, actual frame/PTS correspondence, channel mapping |
| Select | Stable ID, role, source in/out, label and notes, sequence placement only when chosen |
| Timeline | Rational rate, display and timecode mode, start, explicit tracks, placement and gaps |
| Caption | Source offset and rebased sequence offset, exact text, locale, cue identifiers where possible |
| Receipt | File digests, warnings, editor environment, target IDs, observed conform and rendered evidence |

Make the default package small: portable manifest, cue sheet, plain OTIO, and clips or sidecars requested by the user. Offer proxy or original media bundling as explicit modes. Maintain host-specific roots separately. Relinking needs the matching original bytes and an explicit path map, especially when the sending Linux/WSL paths have no meaning for Windows Resolve. Verify archive destination paths and deliberate duplicate-name handling before qualification. [OTIO file bundles](https://opentimelineio.readthedocs.io/en/latest/tutorials/otio-filebundles.html).

| Format | Fit |
| --- | --- |
| OTIO | First choice for ordered, source-backed editable hard cuts. Qualify each importer for richer effects and marker behavior. |
| OTIOZ | Optional linked media packaging. Large originals and duplicate names need explicit handling and version checks. |
| DRT and Resolve project packages | Resolve-to-Resolve continuity through the editor's documented facilities. |
| FCPXML and FCP 7 XML | Separate formats for a partner with an explicit requirement. Verify schema version and exact rational offsets. |
| AAF | Partner or sound interchange when a documented audio and channel spec warrants it. |
| CMX EDL | Narrow shot-list fallback. Track and metadata limits make it a poor primary model. |
| MP4 + SRT | Portable rendered media and editable text/time cues, with project assembly and effects in the destination editor. |

[OTIO adapter feature matrix](https://opentimelineio.readthedocs.io/en/latest/tutorials/feature-matrix.html), [Apple FCPXML reference](https://developer.apple.com/documentation/professional-video-applications/fcpxml-reference), [Blackmagic interchange guide](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_18.5_New_Features_Guide.pdf#page=10).

## Feasibility of the intended end-to-end product

**Target workflow.** Ingest long recordings on the workstation, analyze them locally, show an editor why specific A-roll and B-roll were selected, and open a useful first edit in the finishing application. A-roll is usually the narrative or performance spine. B-roll is a visual choice with a purpose and often needs an anchor in that spine. A shot can be clean B-roll without any model knowing where it belongs. Keep those decisions distinct.

| Target | Feasible now | Boundary |
| --- | --- | --- |
| Local long-media analysis | Yes, as an engineering project. Decode audio and coarse preview frames, transcribe locally, create bounded candidate windows, and rank them with optional local models. | Current native preview is not a full local AI batch system. Real-footage quality, throughput, power, RAM, and model distribution need measurement. |
| A-roll selects | Yes, as source-linked suggestions and ordered rough-cut assembly. | A model cannot guarantee a coherent story or know which quote the editor wants. Require review before selecting, reordering or excluding speech. |
| B-roll selects | Yes, for shot detection, search, and suggested matching. | Automated placement is conditional on an editor-approved A-roll anchor, a source range, and explicit sound behavior. Start with an ordered cutaway tray. |
| Native editable Resolve timeline | Documented route exists. OTIO import is the lowest-friction route. Local Studio scripting can automate the same import or place validated stock clips. | ClipCaptionAI still must prove an actual source-backed conform. Free/iPad, Codec, Mac App Store, and scripting transport support differ. |
| Native editable CapCut timeline | CapCut shows this capability in its own authorized Codex/ChatGPT integration. | Independent app creation of arbitrary CapCut timelines remains unconfirmed. Ship an import kit and pursue a supported vendor pilot in parallel. |
| Computer, web, and mobile | A workstation can run offline analysis, and a browser/phone can eventually review and dispatch or retrieve approved artifacts via a paired host. | Current browser runs locally. The shipping goal does not require full-length local AI on every phone or direct scripting on mobile. Hosted/deferred review needs its own authorization and qualification. |

### A local AI pipeline worth building

1. **Ingest and index without rendering the whole recording.** Probe streams, identify the selected original and audio layout, and retain source presentation timestamps. Decode audio for analysis and use bounded visual sampling, proxy previews where useful, and scene-change candidates. Record source identity and a resume cursor for each chunk. Read long media incrementally and use limits on parallel decoders and scratch space. Make a source available in the library before analysis finishes.
2. **Transcribe locally with timing and provenance.** Start with a pinned local Whisper runtime and explicit model downloads. Keep original audio relation, timestamp offset, sample conversion, detected language and available confidence per candidate. Word-level timing is approximate and the whisper.cpp feature is documented as experimental. Use usable transcript segments with human correction. Silence, song, overlapping voices and low signal require a manual path. Treat diarization as a separate capability with its own verification. [whisper.cpp](https://github.com/ggml-org/whisper.cpp), [FFmpeg scene detection and audio filters](https://ffmpeg.org/ffmpeg-filters.html#scdet).
3. **Generate candidate boundaries before asking a model to rank.** Use converging signals such as sentence/team annotations, silences, scene cuts, phrase continuity, speaker changes where reliable, and user markers. Score relevance to an editor's brief and favor complete context and payoff. Feed compact chunk text or embeddings to an optional local model. Have the model select from existing candidate IDs and explain why, then validate every ID, range, source and overlap deterministically in Rust. Keep a predictable manual shortlist flow if model inference is off. [llama.cpp local inference](https://github.com/ggml-org/llama.cpp).
4. **Separate narrative selection from visual matching.** A-roll candidates carry transcript evidence, handles, topic, and expected audio. B-roll candidates carry visual evidence such as timecoded keyframes, scene context and quality checks. Index nearby shots over time and rescore visual matches against a specific narration beat or editor brief. Distinguish subject match, continuity, visual quality, and source confidence. Show a handful of candidates and a thumbnail near the actual in-point. Preserve the chosen shot and keep suggestions or placements reversible.
5. **Produce an approved sequence with deliberate editing semantics.** First pass exports an ordered A-roll timeline with linked source audio and an optional B-roll selects bin or review timeline. Layered B-roll is a follow-up once an editor assigns record-time anchors and agrees how native audio behaves. Keep handles and human-approved captions. Use precise edit data from the validated original even if the AI worked from downscaled frames or resampled audio.
6. **Keep analysis caches independently reproducible.** Key analysis by original identity, decoder settings, model and prompt versions, parameters and input range. Report partial completion, provide cancel/resume, defer heavy work on low memory or disk, and leave edited selections intact when a model or cached transcript changes. Document model licenses, model download sizes, CPU fallback and measured hardware tiers. Do not require one large model when a smaller local pipeline and manual editor flow can do the work.

### Reuse before adding another model stack

The public repository has FireVault discovery, moment indexing, transcript search, local story-model and portrait-framing code, plus a native Rust FireVault moments entry point. The existing FireVault handoff describes browser/MCP/Node workflows adjacent to the native app. Inspect their input/output contracts and measured results before porting. Reuse bounded candidate and transcript representations where valid. Avoid importing private cloud operator internals, duplicating the catalog, or assuming the public native build already runs those pipelines. Existing editor review should remain the source of truth for human decisions. [FireVault moment discovery](FIREVAULT-MOMENT-DISCOVERY.md), [FireVault editor handoff](FIREVAULT-EDITOR-HANDOFF.md), [FireVault story workflow](FIREVAULT-STORY-WORKFLOW.md).

### Exact conform mechanics

- Store source and sequence coordinates as rational timestamps or frame/sample indices at declared rates. Convert once when serializing. Test 24000/1001, 30000/1001, and drop-frame display separately from sample rate and actual playback cadence.
- Use half-open intervals in the core. Qualify whether the vendor API uses inclusive end, exclusive end or duration and normalize actual readback. Compare first and last decoded presentation frames to reference, including B-frames and timecode offset. Do not force VFR onto a guessed CFR grid.
- Preserve video orientation/aspect, audio assignments and PCM/AAC sample timing. Test multiple mic tracks, stereo/mono, short audio and offsets. Keep exact original-to-proxy correspondence and check the relink by source identity.
- Intersect captions with each accepted cut, rebase cues to record placement and round once into SRT milliseconds. Per-clip caption zero and assembled sequence time serve different purposes. Verify synchronization on visible landmarks and speech.
- Use an edit-friendly proxy profile only after qualifying conform. Resolve's official Linux, Windows, and macOS codec matrices differ by edition and platform. For example, the Rocky Linux CUDA matrix lists H.264 MP4 decode as Studio-only and lists DNxHR as supported. Treat DNxHR with PCM as a proxy candidate, with compact MP4/AAC for reference and CapCut compatibility checks. [Resolve codec matrix](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_21_Supported_Codec_List.pdf).

### Qualification plan

| Gate | Evidence required |
| --- | --- |
| File baseline | Synthetic 30 fps fixture in an isolated Resolve project and CapCut Desktop/Web. Verify all expected clips, linked sources and exact video/audio ranges. Spot-check actual dialogue captions and playback. |
| Resolve bridge | Explicit target project and new timeline, observed IDs before and after, validated source/record ranges, correct marker offsets, retry without duplicate timelines, scratch project or explicit owned test scope. |
| CapCut companion | Clean per-select clips and SRTs, ordered import, editable caption cues, assembled sequence offset check, real phone opening a synced project. Branch separately for a sanctioned vendor draft pilot. |
| Difficult media | Mixed frame rates, embedded timecode, nonzero start, phone VFR, OBS MKV, long GOP, mismatched audio and moved roots. Unsupported cases must be identified before claiming exact conform. |
| Quality and scale | Hold out permission-cleared interviews, events, noisy room audio, gameplay, and multilingual dialogue. Include an hour-plus recording, cancellation/recovery and pass through the manual shortlist path. |
| Privacy and operation | Local mode after model install works without network, originals unchanged, manual approval for remote upload or external writes, and reproducible cache/receipt state. |
| Platform | Pin Resolve Free and Studio host versions, CapCut Desktop/Web versions, and mobile OS/account conditions. Validate UI import and script access separately. |

For each pilot, measure setup separately from task time. Compare manual editor logging, ClipCaptionAI file handoff, and Resolve-assisted handoff over the same media. Report time to first accepted select, time to editable timeline, fraction of suggested A-roll retained, usefulness of suggested B-roll, corrections per clip, exact in/out and A/V sync, relink success, and duplicate or missing artifacts after retry. Record machine specs and cold/warm analysis time. A locally produced file is a different success state from a verified editable sequence.

### Implementation order

1. **Prove the editors.** Import the deterministic existing output on a designated Resolve scratch project and exercise actual CapCut Desktop/Web subtitle import with matching media. Record frame/track and cue readback. Keep this step independent of AI so failure identifies the interchange boundary.
2. **Make one complete offline workflow.** Local transcript and shot indexing, source-backed A-roll/B-roll shortlist review and an approved handoff manifest. Use a first-pass narrative stringout and cutaway tray. Run it on one real long recording before refining models.
3. **Automate the proven Resolve import.** Add a shallow Studio local bridge using vendor bindings and an owned new timeline, with idempotent receipts and source/track verification. Add separate B-roll placement, notes/markers and proxy relink where pilots show repeated benefit.
4. **Refine CapCut usability and seek supported draft access.** Ship the MP4/SRT kit with ordering and optional combined sequence captions. Track the documented first-party Codex/ChatGPT integration as a vendor channel, and require written independent-app support before committing to one-click editable CapCut drafts.
5. **Expand after measured results.** Qualify longer recordings, more codec layouts, clean installs, and authenticated mobile review. An in-Resolve panel or episodic batch handoff should follow proven editor time savings.

The clearest feasible outcome is local AI-assisted selects plus a verified editable Resolve timeline. For CapCut, a high-quality import kit is feasible on documented surfaces. Independent native creation of CapCut timelines remains a vendor-dependent product bet.
