# ClipCaptionAI Studio — end-to-end roadmap

**Goal:** make getting from real footage to a finished video as simple as possible, without sacrificing creative control. One local-first editing workspace should follow the creator from capture and discovery to an editable cut, finishing, export and optional delivery.

**Status:** proposed implementation order, not a release announcement. This is the navigation and acceptance-gate layer over the existing [paired creator roadmap](CREATOR-HUB-ROADMAP.md), [ownership contract](CONTENT-SYSTEM-BOUNDARIES.md), [FireVault product roadmap](FIREVAULT-PRODUCT-ROADMAP.md) and [desktop foundation](FIREVAULT-DESKTOP-FOUNDATION.md). Keep those specialized plans and the existing ticket graph; do not create competing backlogs, owners, or release identities.

## 1. One workflow, three components

```mermaid
flowchart LR
  C[Camera / phone / file] --> A[Verified original]
  P[PocketRoar capture] --> A
  S[Authorized live stream] --> V[Private Cloud capture]
  V --> A
  A --> D[Find moments]
  D --> E[Editable Studio project]
  E <--> M[Phone / desktop]
  E --> F[Picture and sound finishing]
  F --> Q[Render and verify]
  Q --> R[Local export / editor handoff]
  Q --> H[Explicit delivery approval]
  H --> O[Cloud delivery + receipts]
  O --> L[Performance observations]
  L --> D
```

Arrows represent opted-in handoffs, not automatic replication. Local import, edit, save and export must work without a cloud account or internet. Cloud processing and publishing are separate optional actions. One owned source and one project can have multiple verified derivatives; originals are never overwritten.

| Component | Owns | Does not own |
| --- | --- | --- |
| **Public ClipCaptionAI / FireVault Studio** | Desktop, future native iOS and Android, local archive/catalog, media import and search, non-destructive timeline, direct device transfers, creative tools, local output and handoff | Private Cloud source code, provider credentials, cloud job authority or public posting decisions |
| **Private ClipCaptionAI Cloud** | Authorized stream capture, local-model processing on approved compute, hosted workspace entitlement, immutable source & candidate lineage, official publishing, retries/reconciliation and receipts | A second desktop editor, a duplicate FireVault archive, implicit source replication, blind delivery retries |
| **[PocketRoar Wired](https://github.com/jongan69/pocketroar-wired)** | Its own capture and streaming product; optional explicitly authorized recording/file handoff with clock and device metadata | A duplicate Studio, catalog, or publishing gateway |

Do not split iOS and Android into separate business products. New Studio mobile UI belongs in the public product repository, using the same editorial contract as desktop. PocketRoar remains independently installable; its capture metadata and explicitly selected files may feed Studio or Cloud, never reuse stream keys or account access as asset permissions.

## 2. What exists today

| Surface | Source-backed starting point | Not yet qualified |
| --- | --- | --- |
| Desktop | MIT local Rust workbench in [`rust/native-desktop`](../rust/native-desktop), a SHA-bound single-source project, ordered selects, retimed subtitles, portable export and OTIO hard-cut handoff. [Quickstart](NATIVE-DESKTOP-QUICKSTART.md) | General multitrack finishing, native phone app, full real-NLE conform and signed cross-platform releases |
| FireVault | Local archive, metadata/search, ingestion and review; [editor handoff](FIREVAULT-EDITOR-HANDOFF.md) describes legacy LAN upload/search/review and stale-metadata checks; existing Rust helpers in [`rust/firevault`](../rust/firevault) | Tenant-isolated hosted sharing, complete native one-writer migration, peer project sync |
| Cloud | Existing private review, source-library, clip discovery/caption/edit/render and delivery contracts documented in the [paired roadmap](CREATOR-HUB-ROADMAP.md) | General remote mobile editor authorization, end-to-end native autonomous backlog execution and provider-specific release gates |
| Mobile | [Cutlass](https://github.com/1mrnewton/cutlass/tree/d97a0fd6b7d8a5e8b5f659e06b0913a990dcf8ee) reference: native SwiftUI/Compose, shared Rust project/session/editor, media import, time-range edits, caption lanes, undo and export. MIT/Apache-2.0. [Trimo](https://github.com/nexckycort/trimo/tree/45daa92cdb2a2c8069a401e865113cfc078e1458) is MIT, useful for mobile UX and native codec/performance comparisons, but shares a TypeScript model. | Neither is integrated or qualified for Studio. No assumption that external models, templates, media, fonts, signing or codecs are automatically redistributable. |

The initial desktop review is at public commit `d351c93f4cb32d9753934302831ecbc3d93ad65b`. The current desktop workbench's verified interchange is hard cuts, not a full nonlinear editor. Build and measure the common contract first. Prefer extracting reusable Rust modules from it and adapting a pinned Cutlass editor/core rather than porting Electron/Iced UI to phones or rebuilding codecs and gestures from scratch. Keep an upstream version pin and thin adapter; if a maintenance fork is necessary, it is an implementation dependency, not a fourth product owner. The pinned [desktop manifest](https://github.com/1mrnewton/cutlass/blob/d97a0fd6b7d8a5e8b5f659e06b0913a990dcf8ee/apps/desktop/Cargo.toml) includes cloud-agent, HTTP download, content and update components; the pinned [mobile FFI manifest](https://github.com/1mrnewton/cutlass/blob/d97a0fd6b7d8a5e8b5f659e06b0913a990dcf8ee/crates/ffi/Cargo.toml) includes content and HTTP download too. Inspect each target's actual release dependency and feature graph; exclude cloud assistant and paid inference dependencies from the local editor path, isolate optional acquisition, and prove cold-start local import/edit/export with WAN blocked and no cached add-ons. A settings toggle or upstream license alone is not this proof.

## 3. Ordered delivery plan

| Gate | Build this next | Exit proof |
| --- | --- | --- |
| **P0 — Preserve and stabilize** (parallel, immediately) | Cloud capture continuity, native local-only ASR/selection, durable claims, queue/resource admission, exact source & provider receipts, no-resend failure reconciliation. Preserve the existing working fallback while qualifying the Rust replacement in isolation. | Per-source capture interval coverage measured; restart/source hash/receipt integrity; unknown acknowledgements held, no duplicate public action, real authorized receipts per enabled destination. No live switch or deletion from a test alone. |
| **P1 — Common assets and editable timeline** | Local file/camera/phone import, exact SHA/byte count, source clock, audio and color facts, proxy relation, missing/relink behavior. Shared versioned project and captions; trim/split/reorder/undo/redo/save/export. | Synthetic end-to-end proof below on desktop and real iOS/Android. Same source, selections and captions survive reopen. Exact edit decisions preserved and no original overwritten. |
| **P2 — Phone ↔ desktop local project transfer** | QR-paired nearby-device transport, content-addressed asset manifest, selective proxies/originals, durable local resume and project revisions. | Same project crosses devices on a local network with WAN disconnected; edit it on the receiver, return the new revision, verify hashes and source timing. Disconnect/restart/revoke attacks and conflicts hold safely. |
| **P3 — Find the right footage** | Persistent transcript/shot indexing, search, authorized stream moments, source-grounded AI highlights, uncertainty and one-card-per-moment. Human corrections train/qualify local candidates only. | Evidence-backed retrieval benchmark; source/time previews, complete setup→payoff, accurate captions, negative controls; retained originals searchable during partial analysis or offline storage. |
| **P4 — Private Cloud ↔ Studio review** | Explicit selected moment opens as an editable project, not merely a rendered MP4; authenticated asset leases and base-revision compare-and-swap. Return a new private revision or exact finished derivative. | Two-user isolation; owner and correct source IDs/hashes; handle-preserving edit→return→review; no implicit replication or publication. Source/range/hash mismatch and expired grant refuse. |
| **P5 — Professional finishing** | Typed multitrack video/audio/text; transitions, keyframes, color correction/LUTs, masks, audio cleanup/mix, reusable graphics/SFX, caption styles, speed/reframe and supported VFX. Feature capability manifests; complex work goes to qualified external editors. | Representative scene tests: exact picture/audio sync, grade continuity, caption legibility and actual effect timing; compare native previews/export plus handoff warnings. Never silently flatten unsupported features. |
| **P6 — Export, delivery and learning** | Native hardware-assisted exports when verified, full decode + technical and human review, output hashes, explicit destination approval, independent native delivery and truthful analytics. | Exact rendered bytes, verified audio/video metrics, publish only after current owner/account/rights approval and separate provider-specific receipt. Retention needs independent verified backup/reference/receipt authorization. Analytics are observations, not proof of cause or posting consent. |

P0 is not held up by the Studio UI. On a resource-limited host, capture and user playback take precedence over batch indexing, inference, hashing and export. Disable paid inference/API paths by design. Rust is the production target for the shared editor, state transitions, media/proof contracts and native services; existing Node compatibility code is an explicit migration fallback, not a new production dependency. Replace it only when the measured native gates pass. Do not create a second writer or migrate current running state implicitly.

### Desktop and Companion MVP

Use main as the integration branch for Studio. Keep short-lived review branches and retire them after integration. Preserve separately owned FireVault and Cloud work until its release gates are resolved. The native Rust desktop editor is the starting point. Maintain one portable project contract and one set of cross-platform fixtures across desktop and Companion.

| Phase | Creator-facing scope | Exit criteria |
| --- | --- | --- |
| 0 · One-install desktop | Signed Windows x64 installer and signed/notarized macOS app. Qualify Apple silicon first and publish Intel support only after a real Intel pass. Package the qualified media toolset and notices, discover it at startup, and make model setup a single progress screen with resume. Manual editing works before ASR setup. | On clean machines without Rust, Homebrew or global FFmpeg, open an owned recording, scrub, trim, save, reopen and export. Repeat offline after ASR setup. Verify paths with spaces, removal/upgrade, and prior draft recovery. |
| 1 · Rapid clipping | Keep import, review, timeline, and export as the primary workspace. Benchmark long local recordings and proxy rendering. Cache source-bound waveform and speech work, prioritize playback, and suspend background jobs under pressure. Qualify VODs, camera files, gameplay and talking-head inputs. | Gate on named Windows and Mac machines. Record cold launch, first preview, p95 warm seek, dropped frames, peak RAM and disk, and time to first accepted short. Report unsupported codecs and fixture failures explicitly. |
| 2 · Two-minute Companion MVP | Edit an incoming sequence on iOS and Android. One ordered primary video/audio sequence, editable captions and simple crop, trim, split, reorder, undo and export. Pair by scanning the desktop's in-app QR code, confirm the link, send the project, edit it on the phone, and send it back. | Signed real-device round trip in both directions, offline on the same LAN, with unchanged asset identity and preserved edits. Verify resume, cancellation, expired QR and conflicting revision. |
| 3 · Short-form finishing | Add overlays and audio lanes, track levels, fades, caption templates and word animation, transforms and keyframes, speed ramps, transitions, and color tools. Publish per-platform feature support and qualify preview/export agreement. | Round-trip only capabilities both editors understand. Offer portable source assets and an explicit reference render when an effect cannot be edited on the other device. |
| 4 · Advanced editing and delivery | Add masks, chroma key, tracking and reframing, stabilization, audio cleanup, advanced grading and reusable effects. Keep Resolve handoff for deeper finishing. Qualify features against creator tasks and actual exports per platform. | Measure edit time, export reliability, quality and compatibility. Implement original UI, effects and assets. Maintain a capability matrix that covers the requested CapCut-class editing workflows without depending on proprietary drafts or assets. |

#### Two-minute transfer contract

- Limit Companion handoffs to **120 seconds of assembled timeline**. Long recordings remain valid desktop inputs. Enforce the limit both when creating and opening a bundle. Trim handles and source asset sizes are separate from the composition duration. Test 119.999 s, 120.000 s and 120.001 s.
- A complete editable handoff includes ordered clips and gaps, source/time mapping, selected handles, caption words and styles, framing, audio settings, required feature versions, and verified media references. Estimate bytes and free space before sending. Use existing exact-hash copies first, then send only required media; offer portable proxies and handles when originals are large. Keep proxy provenance and allow relink for full-quality finishing. Separate reference renders are optional.
- Use the nearby pairing flow in section 4. Aim for one scan and confirmation on both screens, then one send action. Reuse an authorized peer for return transfer in the session. If the network is unavailable, export/import the same verified portable bundle. Measure QR-to-connected time separately from transfer throughput and open time. Report asset size and network alongside latency.
- Start with a portable two-clip round trip and a one-minute owned fixture before integrating transport. Add resumable LAN transfer after schema, missing assets and conflict behavior are proven. Keep partials private and commit revisions only once all required bytes verify.

#### Open-source reuse decisions

- **Cutlass** is the first candidate for Rust session operations and SwiftUI/Compose FFI boundaries. Spike a pinned subset against our portable time mapping and inspect its dependency graph before importing code. Keep app-specific storage and optional network subsystems outside the Companion contract. [Cutlass source](https://github.com/1mrnewton/cutlass)
- **Subzilo** is the iOS reference for WhisperKit word timing and a Core Text caption layout shared by preview and export. Qualify those modules and font/model notices separately. [Subzilo source](https://github.com/jutsuhq/subzilo)
- **Trimo** is a reference for touch editing and media UX. Reuse useful interaction patterns and fixtures where licensed, with native media hosts keeping buffers and frames on their own side of the shared core. [Trimo source](https://github.com/nexckycort/trimo)
- Keep the existing FFmpeg/whisper.cpp paths for correctness and portability while benchmarking hardware decode and encode for Windows and Mac. Record an upstream commit, license, imported paths and an acceptance test for each adopted component. Use established pairing and encrypted transport libraries and qualify offline behavior before choosing a dependency.

### Thin first proof — ship a round trip, not a mockup

1. Generate an owned synthetic 20-second video with numbered frames, known audio impulses and timed words. Import it by file picker. Hash the actual bytes and save a source-bound project with two hard-cut ranges `[5s,10s)` and `[12s,15s)`; use 30 fps, one video+audio lane and one editable caption lane initially.
2. On phone, open the project, split or shorten one segment, change one known word, undo/redo and save. Verify the actual source and target ranges, word times, frame alignment and export. Use the upstream Rust session requests rather than manipulating engine-private JSON from UI.
3. Pair desktop and phone using an in-app QR, with both on a local Wi-Fi network and internet egress blocked. Transfer the manifest and only the approved media. Desktop opens the same project with original or correctly linked proxy, edits one cut, saves a new immutable revision and sends it back. Prove exact asset/source hash, ordered edit decision and caption equality after both reopen; confirm byte-identical original on both.
4. Repeat with WAN disabled, interrupted transfer, app restart, duplicate request, changed source, stale competing edit, denied peer and insufficient disk. No duplicates, accidental publication, replacement originals, encryption downgrade or silent data loss.
5. Repeat on an actual iPhone with a locally available camera original and a Photos item whose original is only in iCloud. Use [Photos network-access controls](https://developer.apple.com/documentation/photos/phvideorequestoptions/isnetworkaccessallowed) to keep local-only import offline: a local original must pass byte-inventory/readback; an unavailable original must be reported without fetching, silently substituting a lower-quality derivative, or requiring cloud login. Lock, suspend and force-quit during transfer; verify on reopening that the verified prefix resumes safely and commit occurs only after full integrity checks. Do not promise uninterrupted background execution.
6. Only after that succeeds, exercise a Cloud-discovered **standard single-source** moment in a private authenticated fixture and return a new Classic review revision under the same source identity. Existing Cloud assembled previews may already be flattened relative to original cuts; full handle-preserving revisions require the original multi-cut source map, not a flattened preview.

## 4. A small shared interchange, not engine-specific project files

Extend the existing versioned editorial contract without changing its current release identity until the paired release gate explicitly approves a schema migration.

| Proposed record | Required evidence and behavior |
| --- | --- |
| Asset version | Local/authorized workspace identity, stable ID, exact SHA-256 and bytes, MIME and probed facts, original/derivative relation, capture provenance and timing when known; source content is immutable. Relink only by exact identity. |
| Project revision | Project ID, parent revision/hash, schema version, sequence ratio, rational edit rate and timecode mode, track/item IDs, exact half-open source and target intervals, ordering, channel mapping and capability flags. VFR source PTS is preserved rather than rounding away original timing. |
| Captions | Stable word IDs, text, precise source anchors and timeline anchors; preserve known word times, quality/uncertain status and style separately. Clock conversion is deterministic; a trim crossing a word is reviewed, not invented. Standard SRT is an export/interchange fallback, not proof of per-word animation fidelity. |
| Handoff | Manifest of project+assets+checksums and authorized original/proxy policy, explicit relink map and warnings, optional reference render/SRT/OTIO. Absolute paths/credentials are never portable identity. |
| Return | New revision or derivative with parent/source/operation digests, requested base revision, idempotency key and exact result hash. A stale edit creates a reviewable conflict/branch, never overwrites another revision. No automatic public-send permission. |

Use integer time units with checked conversion from source PTS; the target rational edit rate remains explicit. Cutlass internally uses integer microseconds and source/target ranges; keep adapters versioned so its private storage is not the cross-device protocol. On a phone, preview from local cached verified files and use platform codecs; the common Rust core owns edit math and invariants.

### Local peer transfer (AirDrop-like, not AirDrop emulation)

The user opens **Connect nearby device**. Discovery is optional; an explicit local endpoint from the QR also works without internet. A one-time QR carries version, local address, ephemeral public-key fingerprint, short-lived nonce and identity challenge; both devices confirm the displayed peer and allowed action. Establish an encrypted authenticated local connection with peer pin verification and short-lived scoped permission; no server or WAN account required. Use mobile platform local-network permissions, not a global network bypass.

- First exchange only the bounded project/asset inventory; show estimated bytes and original vs proxy choices. Sender authorizes selected assets and direction. No entire-library scan or automatic transfer.
- Resume per content hash/chunk index plus verified offset; bound time, chunk size, disk reserve and concurrent jobs. Verify chunk digests and full original SHA/size before an atomic publish into the receiving asset store. A partial stays private and is not considered verified. Deduplicate exact bytes within the allowed namespace, retain independent provenance.
- Exchange manifest and immutable revision IDs separately from media; keep single-writer local persistence, atomic revision commit and parent conflict checks. A crash or malicious/expired QR cannot overwrite originals, cross namespaces, guess paths or authorize another transfer.
- Revoke/expire a peer, stop on network change, reject unbounded input/path traversal and nonlocal redirect. Keep progress, cancel and resume visible. Do not market this as public relay, Apple AirDrop integration or background internet sync.

## 5. Build ownership and proposed feature locations

These are proposed module boundaries; create them only in the relevant implementation stage. Prefer extending existing code and composable tested interfaces over parallel rewrites.

| Product | Extend existing | Proposed bounded modules |
| --- | --- | --- |
| Public Studio | `rust/native-desktop`, `rust/firevault`, `contracts`, editor handoff and tests | `rust/studio-model` (extract shared project/selects), `rust/studio-transfer` (pair/manifest/chunk protocol), `apps/mobile-studio` (SwiftUI + Compose), versioned Cutlass core adaptor, shared export/QA fixtures |
| Private Cloud | Existing native source, capture/selection, review, publication and reconciliation ownership | Authenticated Studio snapshot/lease and conditional-revision interface over the exact existing owners; source-backed worker proof, not a new catalog or queue |
| PocketRoar | Existing capture app and camera/file provenance | Optional approved Studio handoff manifest and local/share-sheet integration, independently tested |

No production implementation belongs in this documentation change. Keep OS-specific UI/codec glue thin, model and edit math shared, and application storage/private media out of the public repository.

## 6. Engineering acceptance and benchmark matrix

The [editor release QA checklist](STUDIO-EDITOR-RELEASE-QA.md) tracks the browser, native phone and cross-device release evidence.

Targets below are **initial proposed goals**, measured on named actual hardware; they are not current results. Keep reproducible synthetic/owned fixtures, exact source/model/binary versions and independent readback. A green unit test never substitutes for a device or provider proof.

| Area | Measure / attack | Proposed first gate |
| --- | --- | --- |
| Asset integrity | Bytes/SHA, provenance, missing/relink, duplicate, interrupted intake and readback | 100% selected source hash identity; no overwrite/lost original; duplicate requests produce one verified content copy |
| Editor responsiveness | Warm/cold open, 720p proxy seek p50/p95, timeline interaction, dropped frames, peak RSS/thermal/battery | Warm seek p95 ≤150 ms on documented target device, <1% dropped frames for 30fps proxy playback, bounded memory/no OOM or stale frame; report actual hardware and failed targets |
| Source/edit timing | CFR and VFR, audio drift, frame/PTS alignment, caption word timing, undo/reopen | Exact deterministic selection ranges; at most one output frame A/V timing error in first synthetic proof; no clipped words, no unseen source substitutions |
| LAN round trip | WAN blocked, QR fingerprint substitution/expiry, 10 forced disconnect/resume cycles, duplicate/malicious paths, stale edits | Zero internet dependency for local proof; 10/10 verified resumes, 100% final asset/chunk/project digest equality; all unauthorized attempts held |
| Discovery | Local ASR word error and omissions; top-k retrieval, setup/payoff correctness, negative controls, CPU/disk backpressure | Match existing FireVault retrieval goal (40 owner-reviewed queries, at least 85% answerable top-10, no invented evidence); report ASR errors and uncertain words, no fabricated confidence |
| Export and post | Full decode/frame count/PTS, visual samples and all flagged frames, LUFS/true peak, captions/metadata, repeat export/cancel, rights | Source/project/output receipt exact; no unexplained black/frozen frames or clipped audio; human content review separate from technical checks |
| Cloud and delivery | Two-workspace isolation, grant revocation, duplicate/idempotent request, crash/unknown provider outcome, provider-specific readback | Zero cross-workspace access, no possible duplicate submit, no retry based solely on timestamp, no public claim without exact current provider proof; local/private processing default |

### Interchange and finishing limits

Use [OTIO hard-cut handoff](FIREVAULT-DESKTOP-FOUNDATION.md#supported-handoffs-not-proprietary-project-emulation) for Resolve with exact source references, rate and relink proof; richer grade/mask/effect/audio features require a verified importer or documented capability. For CapCut, MP4 selects + SRT and reference cut are the initial supported handoff; do not promise editable proprietary project files without an authorized documented interface and tested round trip. Preserve separate timeline/caption/audio layers and original bytes so advanced finishing can continue without baking everything into one clip.

### Distribution and media rights

Only import owned files, files supplied by the user, approved connected libraries/source grants, or authorized direct media URLs. Use platform file/photo pickers and bounded HTTPS imports with scoped expiring authorization; refuse private-network redirects or arbitrary social page download/DRM bypass. Review source and effect/stock/font/model license compatibility separately, including music/voice rights, codec patent/redistribution terms, third-party notices and mobile signing. Disable network assistant and paid AI features by default; do not send user media/captions to external models. Account/connection ownership and publish approval are independent grants.

**Next work:** complete P0 evidence in parallel, then qualify P1 thin round trip on real devices and P2 WAN-disconnected transfer. Only after these pass expand discovery and Cloud handoff rather than adding more visual features to a project that cannot safely synchronize.
