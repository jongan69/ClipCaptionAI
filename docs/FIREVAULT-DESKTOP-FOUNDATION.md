# FireVault: open desktop and editorial foundation

**Scope.** ClipCaptionAI's MIT-licensed desktop/CLI and FireVault library should
be useful without a ClipCaptionAI Cloud account: bring in recordings, find the
right moments, assemble an editable cut, hand it to an editor, and share it with
the intended people. The separate private Cloud service owns hosted live capture,
entitlement, publishing credentials, and verified social delivery. Put only
versioned public interchange types and synthetic examples in this repo; do not
copy private implementation, endpoint secrets, or customer data here. Linking
Cloud is optional, not a prerequisite to operate or export. See the
[paired roadmap](CREATOR-HUB-ROADMAP.md) for the release sequence.

## One product, three working surfaces

| Surface | Primary job | What belongs out of sight by default |
| --- | --- | --- |
| **Library** | Import from disks or approved linked sources; search assets or timestamped moments; preview, tag, select, and restore missing links. | Provider setup, analysis models, archive rules, detailed metadata, and job diagnostics are progressively disclosed. Import is not editing or publishing. |
| **Projects** | Turn selects into an ordered rough cut. Inspect source ranges, scrub proxies, trim, arrange, review dialogue/captions and export a revision. | Grades, generated shots, effects and automation are opt-in. Keep a simple first cut rather than cloning a full NLE's finishing suite. |
| **Share & Export** | Choose handoff format, audience, and originals vs proxies; explain exactly what the receiver can edit. | Account links, permission configuration and detailed delivery receipts appear when needed. No public links or posts by default. |

First use should have one primary action: **Add footage**. No account, terminal,
GPU, or paid API for the local import/search/preview/export path. Keep a keyboard
path and accessible feedback for progress, offline media, conflicts and skipped
work. A small crew adds scoped contributors and reviewers without giving them
write/delete or publishing rights by implication. A larger team uses the same
asset and timeline identities; shared storage, proxies, and worker placement are
configuration, not separate products. Mobile is not a desktop NLE requirement.

## Source map and desired boundaries

| Layer | Existing entry points | Keep/extend this responsibility |
| --- | --- | --- |
| UI and shell | `desktop/main.mjs`, `desktop/preload.cjs`, `desktop/src/`; FireVault web screens served from `scripts/firevault.mjs` and its HTTP/page modules | Keep the Electron shell and a single shared library/project service. Do not put indexing, FFmpeg, secrets, or disk writes in the renderer. Avoid a second catalog or job engine when adding desktop Library screens. |
| Asset admission | `scripts/lib-firevault-ingestion.mjs`, `scripts/lib-firevault-files.mjs`, `scripts/lib-firevault-catalog.mjs` | Normalize approved sources into one verified original/result boundary. Detect duplicate bytes within the permitted scope; keep separate observations, exact provenance, camera metadata and companions. Preserve import/read compatibility. |
| Discovery and edit planning | `scripts/lib-firevault-indexer.mjs`, `scripts/lib-firevault-discovery.mjs`, [editor handoff](FIREVAULT-EDITOR-HANDOFF.md) | Index derived search data; keep human corrections separate and durable. Reuse the existing prompt edit planner under #36; manual edits and approved plans use the same timeline model. |
| Native work | `rust/firevault/` hosts files, frames, ingestion, moments, quality, learning and sharing helpers | Rust for measured local hotspots and invariants: byte verification, media probing/index work, deterministic timeline math or validation where useful. Keep native process contracts versioned and existing Node fallbacks until conformance, recovery and performance are proven. FFmpeg remains the codec boundary; do not rewrite it. |
| Execution and connectors | Bun/Node FireVault host, current CLI adapters, Windows worker contract | One owner for writes, job claims and recovery. Keep JS/TS for UI, IPC, platform adapters and orchestration when portability and iteration matter. Port storage/queue writers only after fixture parity and a tested one-writer migration. Use local workers without requiring a special build of the UI. |

Do not pick Rust by line-count target. Benchmark proxies, seeking, large
collections, copy/hash, idle time, and failure recovery on the actual machines.
Measure p50/p95 for import-to-search, query, and seek; CPU/RAM and I/O pressure
during an editor session; setup time and restart/relink success. Separate queue
wait from work time. Optimize the measured dominant stage while keeping matching
results and compatibility; #52 already tracks one such queue question.

## Canonical editorial contract (proposed, not shipped)

- **Asset reference:** workspace/library scope, immutable asset version ID,
  byte identity, stable logical locator plus remappable volume/root, availability,
  original timecode and exact capture offset when known. Preserve audio channel
  mapping and color metadata; proxy is a distinct linked derivative. Unknown is
  not an invented date, person, camera profile or matching filename.
- **Timeline revision:** versioned project/revision IDs; explicit rational edit
  rate and timecode mode; stable track/item IDs; source in, duration and sequence
  start in explicit timebases; gaps, audio mapping, markers and caption
  sidecars. First subset is hard cuts and basic picture/audio tracks. Model
  effects and speed changes as unsupported or explicitly capability-gated,
  never silently approximate a frame or flatten an editable source.
- **Handoff bundle:** versioned manifest with timeline, selected references,
  explicit originals/proxies policy, checksums, relative relink map, rights and
  export warnings, optional captions and reference MP4. Default to references
  when the recipient has the media. Copy only chosen material when requested;
  a missing original is reported, never replaced by filename guesswork.
- **Return path:** import a new revision or a finished media asset explicitly,
  preserving existing versions, exact selected ranges and immutable lineage.
  Compare source reconform and edit decisions before calling anything a round
  trip. No cross-editor merge or simultaneous-edit promise in v1.

## Supported handoffs, not proprietary project emulation

| Target | Phase-one behavior | Acceptance before showing as supported |
| --- | --- | --- |
| **DaVinci Resolve** | Generate a new editable, relinkable **OTIO** timeline first; optionally qualify FCPXML as a separate fallback. Offer a reference MP4 and SRT separately. | On pinned supported Resolve builds, open in a new project, relink after moving the root, preserve tracks/cuts/gaps and source/audio timing. Explicitly list unsupported fields. Never edit the project database directly. Blackmagic documents [OTIO/OTIOZ import/export](https://documents.blackmagicdesign.com/SupportNotes/DaVinci_Resolve_18.5_New_Features_Guide.pdf#page=10); OTIOZ can include full assets, so make bundles opt-in and show size first. |
| **CapCut** | Export named selects, SRT, and a reference cut with a shot list. Early handoff is **not an editable CapCut project**. | Verify actual media/subtitle import on pinned CapCut builds. Graduate to native timeline creation only for a documented vendor interface or authorized integration whose editable fidelity and platform/region coverage are proven. [CapCut's official guidance](https://www.capcut.com/help/how-to-export-pro-project) does not establish cross-NLE native project transfer. Do not generate unsupported internal drafts as a shipping default. |
| **Other editors / no editor** | Portable package and documented [OTIO interchange](https://opentimelineio.readthedocs.io/en/v0.18.0/tutorials/feature-matrix.html), with simple in-app rough cut and reference render. | Individual editor/version claims require a real import. External NLE availability does not determine whether FireVault itself works on an OS. |

Sharing this package means giving a collaborator an explicit artifact or a scoped
link through an approved service. It does not mean publishing into an external
editor's cloud or acquiring an account permission automatically.

## Platform and contributor release gates

Target clean standard-user macOS (Apple silicon first), Windows x64 and a pinned
Linux x64 distro. The existing Electron package config names DMG, NSIS and
AppImage/Linux targets; those are configurations, not qualified downloads.
The latest checked public release v0.2.0 contains archives, not signed installers;
[release notes for the candidate](RELEASE.md) list additional platform gaps.
For each claimed desktop release, record native artifact plus digest,
signing/notarization or checksum guidance as applicable, dependency/codec license
review, exact supported OS versions and safe uninstall/update. Keep CLI/headless
operation as a genuine fallback. Intel Mac and other Linux platforms remain
unqualified until demonstrated.

Use one synthetic open fixture across hosts: same-named clips under different
roots, mixed frame rates, an offset, stereo/mono footage, interrupted ingest and
a relocated library. Check first-run offline with no model or credentials,
search/preview/restore, deterministic export, permission denial, and update
rollback while leaving originals and historical revisions intact. Fixtures
contain no third-party footage, secret tokens or private Cloud internals.
Use the same conformance examples at the Rust/JS boundary. Keep fast dependency
and schema checks separate from native release smoke and editor-specific QA;
follow the current task's test authorization. Platform exceptions are listed
explicitly, never silently counted as a pass.

## Order of work (existing tickets)

1. **Library foundation:** #31/#63 intake, #38/#42 metadata/search, #32 worker
   reproducibility. Prove safe replay and stable search through one frontend
   entry point before introducing any new catalog, queue, or dashboard.
2. **Editorial model and round trip:** #34/#35 transcript and moments, #36 one
   rough-cut format and deterministic handoff, #37 optional preparation. Start
   one open, narrow Resolve export slice: two existing synthetic assets,
   hard cuts, one audio track, relocated-root relink with exact frame proof.
   CapCut media kit consumes the same selections and manifest, not another
   timeline model. Do not bring effects automation into this checkpoint.
3. **Distribution and collaboration:** #23 owns paired release evidence;
   packaging and standard-user acceptance use the existing #344/#345 Cloud
   readiness lane, not a new duplicate backlog. Make Linux a release gate,
   not a promise inherited from the package script. Private Cloud integration
   and optional publishing remain distinct from the OSS path.

Contributors start here for product/architecture direction, [CONTRIBUTING](../CONTRIBUTING.md)
for workflow, and the linked issues for current evidence and exact ownership.
Do not maintain a second copy of the ticket ledger.
