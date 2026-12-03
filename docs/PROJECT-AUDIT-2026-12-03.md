# ClipCaptionAI / FireVault — end-to-end audit and delivery plan

Audit date: December 3, 2026. Audience: product owner, scrum master, engineering and QA.

## Executive assessment

We have a working operator platform with substantial editing and publishing infrastructure, a working LAN footage browser, and an undeployed self-service publishing candidate. We do not yet have one seamless, commercially qualified product that searches the contents of all footage, produces a requested edit on any machine, returns it to the library, and publishes it through one approval flow.

**Owner-aligned direction: the whole application is being ported to Rust.** This Mac owns content-library and Pi development; the other development computer owns the VM application port. The next shared integration milestone is **find → retrieve → edit → upload → review** against the agreed contract, while both Rust workstreams proceed. The working Node services are the migration baseline, not the target architecture. See [the two-machine Rust roadmap](RUST-TWO-MACHINE-ROADMAP.md).

This is a cross-project architectural, operational and delivery audit, with targeted source inspection and tests. It is not an exhaustive line-by-line security review, full test qualification, fresh visual QA, provider account audit or valuation. A feature in source is not necessarily deployed or qualified.

## 1. Product scope and acceptance

Primary user: a creator/editor team with a large camera archive and stream footage. Core outcome: quickly find usable moments, make good edits, review them on a phone and retain the results and source references in one library.

The first complete release must prove:

1. A second authorized computer searches available archive and VM footage and obtains selected originals without copying the whole archive.
2. The editor makes a real multi-source draft, preserving source IDs, hashes and time ranges.
3. The draft is uploaded once, survives interrupted transfers/retries and appears in the library with truthful progress.
4. A phone can play, approve/reject and request a revision without a keyboard.
5. Revision history retains the original and distinguishes technical validation from creative approval.
6. Optional publishing uses the approved artifact and destination, with provider-confirmed receipts and no replay on uncertain submission.

Selling a dedicated creator installation and launching multi-user SaaS are separate scopes. Existing customer docs support the former. Billing, tenant operations and self-serve account delivery are not proven by the current public operator deployment.

## 2. Repositories and running components

| Component | Observed source/state | Responsibility and boundary |
| --- | --- | --- |
| `ClipCaptionAI` | `dev`, HEAD `2f2f629`; FireVault work uncommitted/untracked | CLI editing, Remotion, provider adapters, marketing production, Electron shell, new FireVault service/MCP |
| `ClipCaptionAI-Cloud` | `dev`, HEAD `11fdf54`, clean at audit | Node/Express editor, source library, streams, queues, quality gates, publishing and operations |
| Oracle production | Running `clipcaptionai-clips:origin-16bf8e2`; image `sha256:9c3955b50f9b6f749624173e6efe4edbc8602d3611f26ac0df1e8a5fceac32b6` | Actual production remains Node; local branch HEAD does not identify deployed code |
| `ClipCaptionAI-Cloud-Rust` | `port/rust-worker`, HEAD `cbcfd2b`, clean at audit | Whole-app Rust migration owned by the other development computer; self-service publishing is one subtrack. Not deployed or requalified here |
| `ClipCaptionAI-Cloud-Release` | HEAD `6e338df` | Separate release/operator checkout; do not assume it matches the live image |
| Mac FireVault | `http://192.168.4.20:8788`, LaunchAgent | Catalog and media gateway backed by mounted drives; requires Mac awake, drive present and reachable IP |
| Raspberry Pi | Not checked live in this audit | Owned by this Mac: health display and optional bounded worker; not a required library or production control surface |

Production shares Oracle with Buzz services. Do not restart or clean their services/volumes as part of ClipCaptionAI work. Preserve all existing working-tree changes; FireVault needs a reviewed, reproducible release before being treated as a recoverable deployment.

## 3. Live observations

Read-only refresh around 17:42 UTC, December 3:

- FireVault MCP `library_status` worked from this agent. Archive indexed 14,025 entries; Storage 15; Mac app outputs 1; Movies and PMHOME 0. These are catalog entries, not a count of unique useful scenes.
- FireVault had 2,827 cloud records, no active transfers, one ready local generation and camera status `waiting`. Physical a6700 footage import remains unproven.
- Oracle HTTPS health returned `ok`, worker idle. Disk had approximately 17.52 GiB free / 91% used. This is limited working headroom, not ample build/backup capacity.
- VM clip records: 2,742 completed, 80 failed, 4 cancelled, 1 uploading. Completed records do not all imply available media or editorially approved output.
- Production records: 755 completed, 3 cancelled, 1 failed. No audiovisual acceptance rate was measured.
- Replay scans: 224 completed, 101 paused, 7 cancelled, 2 failed. Autopilot, production generation, weekly generation and TikTok posting remained paused.
- YouTube **input**: watcher disabled, session absent, two videos need sign-in, four queued. No fresh source-to-finished-edit proof.
- YouTube **publishing**: independent switch enabled; runtime says API audit pending; 8 queued, 15 watching, 146 expired records. Do not conflate this with input sign-in.
- X publishing: independent switch enabled, configured, one saved posted record. Meta: Instagram switch disabled; 13 saved posted and one processing record. These are app-reported records, not fresh provider verification.

**Maintenance correction:** the earlier maintenance preparation paused TikTok and producers but did not disable every independent destination worker. There is no verified single maintenance switch. Do not describe the system as globally quiescent until every producer/publisher and in-flight request is reconciled. This audit did not change settings.

Private maintenance handoff and state/config snapshot are in `~/Library/Application Support/FireVault/maintenance-2026-12-03/`. The snapshot excludes media and has not been restore-tested. The 8 TB working archive is not an independent backup.

## 4. Current end-to-end design

```mermaid
flowchart TD
  Drive[Mounted archive and SD/camera media] --> FV[FireVault catalog and LAN media gateway]
  VM[Oracle clips and source library] -->|metadata and selected media| FV
  Kick[Kick live and replays] --> Q[VM capture and single encoder queue]
  YT[YouTube input: currently sign-in blocked] --> Q
  Q --> VM
  Agent[Codex MCP or browser editor] -->|search and asset URLs| FV
  FV -->|selected download| Local[Local editor and renderer]
  Local -->|browser or HTTP upload, 2 GiB limit| FV
  FV --> Phone[Phone browse and playback]
  VM --> Review[Existing VM review and quality gates]
  Review --> Dest[TikTok and separate destination workers]
  Dest --> Receipts[Durable publication receipts]
  Agent -. missing upload MCP and general edit orchestration .-> Local
  FV -. missing unified approval and publish handoff .-> Review
```

### Storage and identity

FireVault stores cached catalog metadata on the Mac and leaves media at its source or copies selected assets to the archive. Unplugged sources remain discoverable but unavailable. VM records are federated into the UI; they are not automatically mirrored. This is a federated catalog, not replicated distributed storage.

VM `runs/` stores specs, results, inputs, outputs and publication/archive receipts. Atomic writes and in-process locks protect one server. Do not run multiple replicas against the same tree expecting safe shared coordination. Source IDs, render IDs and location IDs need an explicit cross-machine contract. The Rust VM workstream owns job/publication state; this Mac owns library locations, imports and Pi client behavior.

### Editing

The CLI offers transcription, selection, captions, tightening, chapters, B-roll, Remotion and optional provider workflows. The VM adds capture, local speech models, montage/production recipes, quality evidence, source protection and posting admission. FireVault's own editor is only a bounded single-source trim/mute renderer, up to two minutes at 720p. A conversational prompt does not turn that endpoint into a general video editor.

The CLI marketing lane has plan/budget/approval/artifact-hash safeguards. Keep these when connecting it to library assets. Do not automatically introduce paid generation as a fallback for missing footage.

### Agent access

Eight MCP tools exist: `library_status`, `library_search`, `asset_read`, `edit_plan`, `edit_create`, `vm_copy_to_archive`, `youtube_status`, `youtube_start`. Search is filename/folder based; it does not search speech or visual events. Asset reads return URLs rather than downloading bytes. Stable request IDs protect bounded generation retries.

Browser/HTTP upload exists, but there is **no MCP upload/finalize tool**, general project attachment contract or full local-editor round-trip acceptance test. The prompts supplied earlier are a desired execution contract, not proof that all steps are automated.

### Access and deployment

FireVault intentionally trusts LAN users; Host/origin checks are not user authentication or per-user permissions. Current public VM docs explicitly permit open operator access. Neither is a safe foundation for shared customer tenancy without additional boundaries. Dedicated customer docs require whole-app protection at ingress. The Rust candidate contains separate dedicated/self-service controls but is not the live operator app.

## 5. Capability assessment

| Journey | What exists | Remaining proof or implementation |
| --- | --- | --- |
| Browse footage on phone | Live LAN catalog, pagination, ranged media, lazy thumbnails, source/error states | Fresh iPhone/Android performance and touch acceptance; compatible proxies for difficult camera codecs |
| Find a spoken joke or visual event | Filename/folder search only in FireVault | Timestamped transcripts, scene descriptors, retrieval index, evaluation set and ranking |
| Add SD/camera footage | Mounted-volume discovery; Sony import with streamed checksum and receipts | Physical camera/card run, interruption recovery, resume for large transfers and orphan cleanup |
| Edit on another machine | Download URLs, local editing toolkits; selected VM copy | Installer/connection UX, end-to-end Windows/Mac proof and capability negotiation |
| Return a finished edit | Browser/HTTP upload with validation, 2 GiB cap | MCP upload, resumable large masters, persistent idempotency, lineage and project attachments |
| Swipe/voice approval | Existing VM review controls; basic library playback | Unified feed, reversible decisions, voice-to-plan confirmation and revision history |
| Auto-clip YouTube | Channel journal and existing VM scanner integration | Owner sign-in, real download/render, meaningful creative/audio QA and phone playback |
| Ingest Mason TikTok streams | No completed input path established by this audit | Supported authorized ingest mechanism and reliable live/replay recording proof |
| Cross-post | Several implemented destination-specific systems and historical receipts | Unified library-to-publisher handoff; fresh account/scope/live canaries per destination |
| Optional Pi/other workers | Local tools and import paths; separate Rust candidate | Leased jobs, worker identity, resource limits, retries, compatibility and measured benefit |
| Sell to a creator | Dedicated-VM installer/package/docs | Clean-room install, isolation, restore, support and measured operating costs |
| Self-serve SaaS | Undeployed Rust publishing work | Qualified two-user live journey, provider approvals, deployment, billing and operations |

## 6. Documentation health

There is no single current cross-project design document. This document provides the integration baseline; keep component contracts in their existing docs.

| Source | Useful coverage | Caveat |
| --- | --- | --- |
| [FireVault](FIREVAULT.md) | LAN, storage, import, bounded edits, MCP, YouTube | MCP list earlier in doc says six tools; later YouTube section adds two. Needs one canonical capability table |
| [Local support matrix](PRODUCTION_SUPPORT.md), [release status](COMPLETION_STATUS.md) | CLI/provider/release boundaries | November 11 evidence, not a fresh release certificate; FireVault is newer uncommitted work |
| `ClipCaptionAI-Cloud/docs/ARCHITECTURE.md` and `API.md` | Node service ownership, queues, state, routes | Does not explain the new FireVault/editor round trip; source docs can be newer than production |
| Cloud `PRODUCTION-WORKFLOWS.md`, `LOCAL-INGEST.md`, `RELIABILITY-PASS.md` | Recipes, local transcript reuse, retention and recovery | Preserve separate creative, technical and publication acceptance |
| Cloud `CUSTOMER-SETUP.md` | Dedicated creator installation | Not multi-tenant SaaS; explicitly requires protected customer ingress |
| Rust `docs/AGENT-RESUME.md`, `readiness/MVP-CRITICAL-PATH.md`, `readiness/LOCAL-AI-HANDOFF.md` | Sidecar direction and outstanding qualification | Dated local evidence; do not promote older nested checkpoint claims into current production facts |

The root instructions' historical test counts/package commands also differ from current package scripts. Scrum tickets should name the actual current command, candidate SHA, environment and evidence location rather than copy old totals.

## 7. Prioritized backlog and delivery order

Import [SCRUM-BACKLOG-2026-12-03.csv](SCRUM-BACKLOG-2026-12-03.csv). Machine ownership follows the owner instruction; role names are proposed staffing. The [two-machine Rust roadmap](RUST-TWO-MACHINE-ROADMAP.md) governs coordination. Size is relative uncertainty, not a delivery promise. No sprint velocity has been measured.

**Phase A — agree contracts and preserve the baseline.** Both machines agree asset, transfer, job, approval and health contracts. This Mac establishes a reproducible FireVault baseline; the VM owner reconciles maintenance controls, backup/restore and existing P01–P12 port obligations.

**Phase B — parallel Rust implementation.** This Mac ports the library service/MCP backend and develops the Pi health client. The other machine ports VM routes, storage, queues, capture, rendering, background services and publishing. Existing browser UI stays browser code. Keep the live Node systems available until each replacement qualifies.

**Phase C — integrated acceptance.** Exercise the complete library/edit/upload/phone-review journey against an isolated Rust VM candidate, followed by provider-independent recovery and compatibility checks. Advance transcript/scene search and source ingestion within these same ownership boundaries.

**Phase D — complete parity and staged cutover.** Reconcile the full VM port ledger, complete real media and authorized destination qualification, prove rollback and deploy exact candidates. Cut over library and VM independently only when the shared compatibility window supports it. Publishing-sidecar delivery does not close whole-app port acceptance. Commercial readiness follows operational evidence.

## 8. Proposed target contracts, not existing implementation

- Asset: stable ID, content hash, source provenance, duration/codecs, locations with availability, permissions and optional proxy/transcript references. Location changes do not create a new conceptual source.
- Edit: brief, exact source IDs/time ranges, versioned plan, output hash, technical QA, human review, parent revision and project attachment references.
- Job: idempotency key, accepted state, queued/running/progress/failed/cancelled/completed states, resource requirements, worker lease and retry policy. Add remote leasing only when a second worker is justified.
- Publication: exact approved edit hash, account/destination, intent, submission state, provider ID and independently verified outcome. Unknown submission never becomes an automatic retry.
- Transfer: initiation, received offset, final size/hash validation, atomic registration, retry with same ID and explicit missing-space/offline behavior.

Implement these contracts in the Rust targets, with bounded compatibility adapters for existing Node services during migration. Preserve persisted IDs and behavior unless an explicit migration is designed. Avoid parallel incompatible protocols or an unnecessary cluster. Any schema evolution needs versioning, old-record read behavior, migration dry run and rollback.

## 9. Quality, performance and operational definition of done

Every ticket needs a user outcome, acceptance example, most likely failure, smallest useful check, rollout/rollback and evidence link. Release evidence must distinguish source tests, actual deployed artifact, physical-device behavior, creative review and provider confirmation.

Suggested initial performance targets, to validate rather than advertise: warm search p95 under 300 ms on LAN; browseable cached catalog under 1 second; compatible preview first frame p95 under 2 seconds on the reference phone/Wi-Fi. Measure cold versus warm separately. Show bytes/total for known transfers and indeterminate progress for discovery without a known total. Record upload throughput, render time and failure/retry recovery.

Track successful search-to-usable-selection rate, time to first reviewable edit, percentage of drafts accepted, caption corrections, retries/duplicates, missing-source rate, verified publishing rate, free space and cost per accepted edit. Establish a labeled sample including quiet jokes, poor filenames, multiple speakers, camera HDR and long recordings. Do not optimize only for loud audio, output count or technical pass rate.

Mobile feedback currently exports a manual text report in FireVault. No operational delivery destination, consented diagnostic preview or fresh physical-device submission proof was established. Complete the production feedback contract before calling the phone workflow release-ready; keep error diagnostics separate and privacy-safe.

Repository quality targets are not globally satisfied. Static scan of selected source/test folders found 15 files at least 500 lines in the local repo and 2 in Node Cloud. Full coverage, mutation, cognitive complexity, Halstead and CRAP were not measured. Split touched hotspots when necessary; avoid a project-wide refactor that delays the core journey.

## 10. Verification performed and limits

- Live FireVault MCP status and available tool discovery succeeded.
- Read-only VM health, clip inventory, settings, source/publisher status and pinned SSH image identity checked.
- FireVault: 27/27 focused tests passed, none skipped, including actual FFmpeg generation, HTTP boundaries, source change/disconnect behavior, import and MCP transport.
- Node Cloud: 16/16 targeted docs/customer installation/local import client/production recovery tests passed, none skipped.
- No full suite, Rust builds/tests, provider login, paid calls, posting, new media ingestion, browser visual audit, device testing or deployments performed in this audit. Rust's documented test-pause direction was respected.
- Older Rust docs report local failures and incomplete Linux qualification. They remain unresolved evidence, not failures reproduced in this audit and not grounds to claim the candidate is ready.
- No GitHub Actions outcome is used as a blocker. Local and exact-runtime checks remain required.

## 11. Scrum-master operating brief

Keep one owner accountable for the complete round trip. Use two machine-owned workstreams: this Mac for library/Pi, the other computer for the Rust VM application. Release/operations are responsibilities within those streams, not a competing architecture track. Limit concurrent heavy work on the 8 GB Mac; the audit observed about 3.8 GB swap. Prioritize access/backup controls before destructive maintenance, and integration acceptance before broad feature expansion.

At refinement, separate engineering work from owner/provider dependencies (YouTube login, social app approvals, intended account identity, footage rights, sale scope). At review, demonstrate real footage from a second machine and a phone; show evidence for interruptions and retries, not just screenshots. At release, pin source/image and shared contract versions, keep producers off until the candidate qualifies, then enable one source/destination at a time. The other machine owns VM releases; this Mac owns library/Pi releases. Contract changes require both sides to acknowledge compatibility. Review the backlog weekly against acceptance rate and editing time saved.

The next demo is successful only when another editor can find footage, create an edit, upload it once and have Jonathan review the actual library copy on his phone.
