# Windows creator SaaS MVP queue

Created 2026-12-05. Parent tracker: [Cloud #321](https://github.com/jongan69/clipcaptionai-cloud/issues/321).
This queue refines A01–A08 and the publishing C cards rather than replacing their
owners. Read [execution instructions](WINDOWS-MVP-EXECUTION.md) before claiming work.
Both repositories carry identical copies of this file and `mvp-tickets.json`.
GitHub issues hold current status/evidence; the JSON is ordering and dependencies,
not an automated authorization or live readiness feed. Dependencies require accepted
results, not merely closed issues. Work in manifest order among eligible tickets; FV-FIND-01 follows MVP-01.

Alignment baseline: Cloud `9927604b0e70c275bee4c916a3e81df5818026ad`; FireVault
`76ba0760009a5ec9f2bfaa08efe0e21c0b4aeb98` (merged PR #30). Always fetch current
main before starting; these SHAs are historical anchors, not pins to stale source.
Production remains `content/2026.12.05.5` until a separately qualified release.

## Ordered tickets

| ID | Owner repo | Ticket | Depends on | Execution gate |
| --- | --- | --- | --- | --- |
| MVP-01 | Cloud | [Reproduce the paired baseline and qualification report](https://github.com/jongan69/clipcaptionai-cloud/issues/322) | — | local |
| FV-FIND-01 | FireVault | [Find rave and episode footage by person, action and location](https://github.com/jongan69/ClipCaptionAI/issues/38) | MVP-01 | local |
| MVP-02 | Cloud | [Map workspace ownership and migration invariants](https://github.com/jongan69/clipcaptionai-cloud/issues/323) | MVP-01 | local |
| MVP-03 | Cloud | [Enforce workspace membership at Rust resource boundaries](https://github.com/jongan69/clipcaptionai-cloud/issues/324) | MVP-02 | local |
| MVP-04 | Cloud | [Define immutable assets and storage-location contracts](https://github.com/jongan69/clipcaptionai-cloud/issues/325) | MVP-02 | local |
| MVP-05 | Cloud | [Add private media storage boundary and local adapter](https://github.com/jongan69/clipcaptionai-cloud/issues/326) | MVP-04 | local |
| MVP-06 | Cloud | [Make uploads resumable with quota reservations](https://github.com/jongan69/clipcaptionai-cloud/issues/327) | MVP-03, MVP-05 | local |
| MVP-07 | Cloud | [Persist cloud catalog and migration checkpoints](https://github.com/jongan69/clipcaptionai-cloud/issues/328) | MVP-03, MVP-04, MVP-05 | local |
| MVP-08 | FireVault | [Implement scoped local-storage connector sync](https://github.com/jongan69/ClipCaptionAI/issues/31) | MVP-04, MVP-06, MVP-07 | local |
| MVP-09 | Cloud | [Implement durable fenced processing leases](https://github.com/jongan69/clipcaptionai-cloud/issues/329) | MVP-07 | local |
| MVP-10 | FireVault | [Make Windows worker source and builds reproducible](https://github.com/jongan69/ClipCaptionAI/issues/32) | MVP-01, MVP-09 | local |
| MVP-11 | FireVault | [Qualify Windows transfer, transcription and restart](https://github.com/jongan69/ClipCaptionAI/issues/33) | MVP-08, MVP-09, MVP-10 | device/network permit |
| MVP-12 | Cloud | [Remove recording gaps caused by recorder rotation](https://github.com/jongan69/clipcaptionai-cloud/issues/330) | MVP-01 | local |
| MVP-13 | Cloud | [Fence capture ownership and persist source checkpoints](https://github.com/jongan69/clipcaptionai-cloud/issues/331) | MVP-09, MVP-12 | local |
| MVP-14 | Cloud | [Enforce fair queues and bounded per-workspace usage](https://github.com/jongan69/clipcaptionai-cloud/issues/332) | MVP-06, MVP-09, MVP-13 | local |
| MVP-15 | FireVault | [Produce canonical timestamped transcript artifacts](https://github.com/jongan69/ClipCaptionAI/issues/34) | MVP-04, MVP-10 | local |
| MVP-16 | FireVault | [Unify searchable moments and durable corrections](https://github.com/jongan69/ClipCaptionAI/issues/35) | MVP-08, MVP-15, FV-FIND-01 | local |
| MVP-17 | FireVault | [Compile prompt edit plans into reproducible jobs](https://github.com/jongan69/ClipCaptionAI/issues/36) | MVP-09, MVP-16 | local |
| MVP-18 | FireVault | [Apply source-aware quality preparation and review evidence](https://github.com/jongan69/ClipCaptionAI/issues/37) | MVP-10, MVP-17 | local |
| MVP-19 | Cloud | [Deliver coherent creator review and library states](https://github.com/jongan69/clipcaptionai-cloud/issues/333) | MVP-03, MVP-07, MVP-16, MVP-17, MVP-18 | local |
| MVP-20 | Cloud | [Qualify publication approval and no-resend invariants](https://github.com/jongan69/clipcaptionai-cloud/issues/334) | MVP-03, MVP-09, MVP-19 | local |
| MVP-21 | Cloud | [Qualify official TikTok account connection and delivery](https://github.com/jongan69/clipcaptionai-cloud/issues/335) | MVP-20 | provider authorization |
| MVP-22 | Cloud | [Qualify official Instagram Reels account connection and delivery](https://github.com/jongan69/clipcaptionai-cloud/issues/336) | MVP-20 | provider authorization |
| MVP-23 | Cloud | [Qualify official Facebook Page Reels account connection and delivery](https://github.com/jongan69/clipcaptionai-cloud/issues/337) | MVP-20 | provider authorization |
| MVP-24 | Cloud | [Qualify official Snapchat Spotlight account connection and delivery](https://github.com/jongan69/clipcaptionai-cloud/issues/338) | MVP-20 | provider authorization |
| MVP-25 | Cloud | [Qualify official YouTube account connection and delivery](https://github.com/jongan69/clipcaptionai-cloud/issues/339) | MVP-20 | provider authorization |
| MVP-26 | Cloud | [Qualify official X account connection and delivery](https://github.com/jongan69/clipcaptionai-cloud/issues/340) | MVP-20 | provider authorization |
| MVP-27 | Cloud | [Join edit recipes to trustworthy performance evidence](https://github.com/jongan69/clipcaptionai-cloud/issues/341) | MVP-20 | local |
| MVP-28 | Cloud | [Make retention safe under storage pressure](https://github.com/jongan69/clipcaptionai-cloud/issues/342) | MVP-06, MVP-07, MVP-09, MVP-20 | local |
| MVP-29 | Cloud | [Prove independent backup and restoration](https://github.com/jongan69/clipcaptionai-cloud/issues/343) | MVP-07, MVP-09, MVP-20, MVP-28 | local; actual backup destination external |
| MVP-30 | Cloud | [Package paired deployment and reversible upgrades](https://github.com/jongan69/clipcaptionai-cloud/issues/344) | MVP-08, MVP-10, MVP-13, MVP-20, MVP-29 | local; deployment external |
| MVP-31 | Cloud | [Validate security boundaries and customer onboarding](https://github.com/jongan69/clipcaptionai-cloud/issues/345) | MVP-03, MVP-06, MVP-08, MVP-19, MVP-20, MVP-30 | local |
| MVP-32 | Cloud | [Measure capacity at 1, 5, 10 and 25 streams](https://github.com/jongan69/clipcaptionai-cloud/issues/346) | MVP-11, MVP-13, MVP-14, MVP-18, MVP-30 | local harness; capacity host external |
| MVP-33 | Cloud | [Implement subscription entitlements and usage settlement](https://github.com/jongan69/clipcaptionai-cloud/issues/347) | MVP-06, MVP-14, MVP-27, MVP-31 | local; billing provider/account external |
| MVP-34 | Cloud | [Qualify the complete creator SaaS MVP release](https://github.com/jongan69/clipcaptionai-cloud/issues/348) | MVP-21, MVP-22, MVP-23, MVP-24, MVP-25, MVP-26, MVP-27, MVP-28, MVP-29, MVP-30, MVP-31, MVP-32, MVP-33 | release/operator |

## Immediate editing-search priority

[FV-FIND-01](https://github.com/jongan69/ClipCaptionAI/issues/38) comes immediately
after baseline qualification, before the larger cloud migration. Add composable
people/activity/location/event filters and saved rave groups. Acceptance queries:
“Mason doing backflips”, “SDSU”, “Footage in Utah” and “Fyjude Rave”. Match person and
action within one evidenced moment; distinguish confirmed tags, model suggestions,
transcript evidence and missing indexing. Preserve manual corrections and originals.
MVP-16 subsequently integrates these filters into the isolated cloud catalog.

## Work packages

- 01–07: baseline, workspace security, immutable assets, private storage and catalog.
- 08–14: local connector, durable workers, Windows qualification, reliable capture and fair admission.
- 15–20: canonical transcripts, search/corrections, prompt edits, visual quality, review and safe publication.
- 21–26: separate official delivery qualifications for TikTok, Instagram, Facebook, Snapchat, YouTube and X.
- 27–34: performance evidence, retention, restore, deployment, security, capacity, entitlements and release.

Provider qualifications may be externally blocked. Continue independent tickets,
never invent success or remove a dependency just to progress. Ticket 34 requires
all declared release gates; reducing platform or capacity scope requires an explicit
product decision recorded in the parent, not a local model silently waiving checks.

## Ticket briefs

### MVP-01 — Reproduce the paired baseline and qualification report

Existing cards: A01/A08. Starting paths: `tools/verify-content-release.mjs`, `tools/qualify-firevault-bridge.mjs`, `docs/CREATOR-SAAS-MVP.md`.

Fetch actual main in both repos; preserve dirty work. Run focused release/bridge checks in WSL with synthetic media. Record toolchain, both SHAs, capabilities and unsupported checks in docs/readiness/windows-baseline.md. Do not redeploy.

**Acceptance:** Both candidate identities match; 11 bridge invariants and focused capture tests reproduce, or precise environment failures are recorded. No live network media or provider sends.

### MVP-02 — Map workspace ownership and migration invariants

Existing cards: A01. Starting paths: `rust/server/src/publishing_identity.rs`, `rust/server/src/publishing_access.rs`, `rust/server/src/storage.rs`, `docs/readiness/MULTI-CREATOR-ARCHITECTURE.md`.

Inventory user/owner/workspace semantics across routes, media, jobs, OAuth and receipts. Map FireVault IDs without rewriting existing owners. Specify default-workspace migration and reverse mapping in docs/readiness/workspace-migration.md.

**Acceptance:** Every externally reachable resource has an owner/check and an identified enforcement gap. Preserve C17 claim. Produce a bounded file/symbol claim for ticket 03; no fake tenant isolation claim.

### MVP-03 — Enforce workspace membership at Rust resource boundaries

Existing cards: A01. Starting paths: `rust/server/src/publishing_identity.rs`, `rust/server/src/publishing_access.rs`, `rust/server/src/publishing_access/tests.rs`.

Implement the smallest backward-compatible workspace/member boundary from the inventory; deny unbound resources by default in the new SaaS surface. Keep legacy LAN surface isolated. Extend existing identity, do not invent parallel login.

**Acceptance:** Two unrelated users cannot read/mutate each other's uploads, jobs, releases or accounts; expired/revoked membership and guessed IDs fail closed. Legacy receipt owner IDs remain intact. Any additional route scopes require explicit ticket claim.

### MVP-04 — Define immutable assets and storage-location contracts

Existing cards: A02. Starting paths: `contracts/content-system-v1.json`, `lib/content-system-contract.mjs`, `rust/server/src/catalog.rs`.

Add a versioned companion asset schema/fixtures (do not silently bump deployed protocol). Include workspace, asset ID, revision, hash, bytes, parent/source interval, storage location and availability. Mirror shared contract artifacts in FireVault.

**Acceptance:** Both repos consume identical fixtures; path traversal, cross-owner location, inconsistent hash/revision and unsupported protocol fail. Local paths never become public IDs. Contract additions do not authorize transfers.

### MVP-05 — Add private media storage boundary and local adapter

Existing cards: A06. Starting paths: `rust/server/src/storage.rs`, `rust/server/src/upload/staging.rs`, `rust/server/src/downloads/range.rs`.

Introduce a narrow storage interface retaining existing local behavior and add a configurable object-storage adapter with private/scoped access. Use an isolated local compatible service for tests; evaluate the smallest dependency with rationale.

**Acceptance:** Round-trip bytes/hash, range reads, missing objects, expiry and unauthorized object IDs verified; generated access confined to one workspace/object. No public bucket or purchased resources.

### MVP-06 — Make uploads resumable with quota reservations

Existing cards: A06/A07. Starting paths: `rust/server/src/upload/staging.rs`, `rust/server/src/upload/stream.rs`, `rust/server/src/admission.rs`.

Reserve per-workspace bytes before admission, reconcile ranges/retries, validate completion against actual bytes/hash, expire abandoned reservations and multipart uploads. Use the existing upload owner.

**Acceptance:** Duplicate completion settles once; bad hash, oversized payload, stale reservation and concurrent uploads cannot bypass limits; crash/retry preserves acknowledged offset. All tests use local fixtures.

### MVP-07 — Persist cloud catalog and migration checkpoints

Existing cards: A07. Starting paths: `rust/server/src/catalog.rs`, `rust/server/src/storage.rs`, `rust/server/src/settings.rs`.

Add transactional PostgreSQL-backed catalog persistence behind an explicit adapter with local integration fixtures. Provide idempotent import/checkpoint tools and one-writer cutover/rollback procedure; retain current runtime default until qualified.

**Acceptance:** Restart retains records; cross-workspace queries denied; import replay does not duplicate IDs; counts/hashes/revisions reconcile; partial migration resumes. No live catalog cutover.

### MVP-08 — Implement scoped local-storage connector sync

Existing cards: A02/A06. Starting paths: `scripts/lib-firevault-catalog.mjs`, `scripts/lib-firevault-provenance.mjs`, `scripts/lib-firevault-production.mjs`, `rust/firevault/src/lib.rs`.

Implement outbound metadata/proxy/explicit-source sync to the cloud contract; preserve local ingest and originals. Add scoped device enrollment/revocation, availability and durable retry cursor without public SMB exposure. New backend logic should target Rust; retain qualified compatibility adapter.

**Acceptance:** Disconnect/reconnect and revoked device tested; only selected source bytes transfer; original hash unchanged; missing drive blocks only dependent work. Tenant/device origin restrictions and transfer permits remain enforced.

### MVP-09 — Implement durable fenced processing leases

Existing cards: A07/A08. Starting paths: `rust/server/src/admission/lease.rs`, `rust/server/src/worker/protocol.rs`, `rust/server/src/worker.rs`.

Use the authoritative job store for claim, heartbeat, expiry, attempt fencing and idempotent result acceptance. Preserve worker capability and model/profile qualification.

**Acceptance:** Two workers cannot own one live lease; expired attempt cannot overwrite canonical result; duplicate result retry returns same receipt; worker loss allows bounded retry and preserves evidence.

### MVP-10 — Make Windows worker source and builds reproducible

Existing cards: A08. Starting paths: `scripts/lib-firevault-worker-contracts.mjs`, `scripts/lib-firevault-worker-host.mjs`, `rust/firevault/Cargo.toml`.

Locate and review the existing WSL worker source; inventory its provenance before importing owned source into a documented worker package. Exclude credentials/models/cache. Pin toolchain/protocol; produce reproducible build and config-validation instructions.

**Acceptance:** Fresh WSL checkout builds with documented dependencies; protocol negotiation fails closed; config validation catches missing credentials without printing them. No sign-in startup enabled yet.

### MVP-11 — Qualify Windows transfer, transcription and restart

Existing cards: A08. Starting paths: `scripts/lib-firevault-worker-qualification.mjs`, `scripts/lib-firevault-worker-media.mjs`, `scripts/lib-firevault-worker-pilot-http.mjs`.

Run the existing uncached/resume fixture with a current permit, compare exact small.en model/audio/settings, verify canonical result and controlled worker restart. Prefer synthetic local qualification first; actual Mac/device evidence is separate.

**Acceptance:** Record hashes, range offset, lease/result IDs and canonical readback; one result after retry; editing mode pauses admission; cache bounds hold. Keep transcription/startup disabled until their specific proof passes.

### MVP-12 — Remove recording gaps caused by recorder rotation

Existing cards: A03/A08. Starting paths: `lib/live-stream-runner.mjs`, `lib/tiktok-live-source.mjs`, `lib/live-recovery.mjs`.

Build persistent bounded segmentation so upload/analysis and segment-finalization do not stop ongoing capture. Preserve the already-landed processing separation. Use a synthetic local live source, discontinuities and process-kill recovery. Prefer Rust capture target when compatible; document any minimal Node bridge.

**Acceptance:** Known source timeline accounts for every synthetic segment; any unavoidable gap is recorded explicitly. Finalized files alone become upload-eligible; max bytes/duration, disk reserve and quarantine stay bounded. Never advertise gap-free real platforms based on fixture alone.

### MVP-13 — Fence capture ownership and persist source checkpoints

Existing cards: A03. Starting paths: `rust/server/src/execution/capture.rs`, `lib/live-reconcile.mjs`, `lib/live-stream-source.mjs`.

Assign one lease per workspace/platform/source/live session; persist sequence/discontinuity and recovery cursor. Reuse desired-state watchlist and supervisor ownership; no competing recorder.

**Acceptance:** Duplicate scheduler claims rejected; stale recorder cannot finalize after takeover; pause/remove stops future admission while retaining media; restart resumes with explicit lost intervals. Verify all four platform namespaces.

### MVP-14 — Enforce fair queues and bounded per-workspace usage

Existing cards: A05/A08. Starting paths: `rust/server/src/admission.rs`, `rust/server/src/worker.rs`, `rust/server/src/supervisor/snapshot.rs`.

Separate capture, analysis/render and publishing admission with per-workspace and global limits. Measure reserved/actual work and prevent a large creator from monopolizing processing.

**Acceptance:** Heavy backlog cannot starve a small workspace or API requests; budget/low disk pauses discretionary work; counters reconcile on cancellation/restart. No arbitrary increase to the current four-stream production limit.

### MVP-15 — Produce canonical timestamped transcript artifacts

Existing cards: A02. Starting paths: `scripts/lib-firevault-transcript-search.mjs`, `scripts/lib-firevault-worker-contracts.mjs`, `rust/firevault/src/lib.rs`.

Version transcript artifacts by source revision, exact model/audio recipe and settings; preserve segment timestamps, confidence/unknowns and manual corrections. Implement adapters against shared asset contract.

**Acceptance:** Same-model fixture matches declared tolerance; corrections survive reprocessing; mixed/audio-only inputs are handled explicitly; no fabricated dialogue. Artifact ownership and source intervals are testable.

### MVP-16 — Unify searchable moments and durable corrections

Existing cards: A02/A07. Starting paths: `scripts/lib-firevault-story-search.mjs`, `scripts/lib-firevault-context.mjs`, `scripts/lib-firevault-context-http.mjs`.

Index transcripts, actions, location/date, episode and user-confirmed labels with provenance/confidence. Add recently ingested/date/location/raw-vs-edit/version filters and correction replay. Do not add biometric identity matching.

**Acceptance:** Fixture queries for an event/college return attributable time ranges, not duplicate variants; explicit corrections win and survive reindex; uncertain dates/tags stay marked; two-workspace search isolation passes.

### MVP-17 — Compile prompt edit plans into reproducible jobs

Existing cards: A02/A08. Starting paths: `scripts/lib-firevault-stories.mjs`, `scripts/lib-firevault-purposes.mjs`, `scripts/lib-firevault-worker-contracts.mjs`.

Map prompt to referenced source intervals and a versioned edit recipe before rendering. Distinguish dialogue, B-roll, montage, comedy and other supported purposes. Resolve availability and rights metadata before job admission.

**Acceptance:** Plan preview shows exact source references; missing originals hold only dependent jobs; same recipe/source revisions deduplicate; no unsupported tool/model capability is silently selected.

### MVP-18 — Apply source-aware quality preparation and review evidence

Existing cards: A08. Starting paths: `scripts/lib-firevault-quality.mjs`, `scripts/lib-firevault-transforms.mjs`, `scripts/lib-firevault-source-profile.mjs`.

Version color/stabilization/audio/caption preparation recipes; apply only supported profile transforms and retain originals. Unknown profiles require review, not guessed LUTs. Preserve source and transformation lineage.

**Acceptance:** Day/night/unknown-profile fixtures demonstrate exposure/clipping/audio and crop checks; edits remain reversible; QC flags and before/after previews travel with outputs. Numerical screening is not creative approval.

### MVP-19 — Deliver coherent creator review and library states

Existing cards: C17 coordination/A02. Starting paths: `public/publish/page.mjs`, `public/publish/state.mjs`, `public/publish/destinations.mjs`, `public/clips.html`.

Expose source/moment/version grouping, processing progress, review-ready outputs, rejection/correction and download paths with responsive accessible states. Route to workspace catalog; no duplicate client-side status authority.

**Acceptance:** Two creator journeys cover loading/empty/error/retry/offline; one best-version card expands siblings; approval binds exact bytes and chosen destinations. Do not edit public/publish/history.mjs while C17 is claimed.

### MVP-20 — Qualify publication approval and no-resend invariants

Existing cards: C32/C33/C34. Starting paths: `rust/server/src/publishing/releases.rs`, `rust/server/src/publishing/batch.rs`, `rust/server/src/publishing_access.rs`.

Exercise and repair existing durable publication owner using synthetic provider transport. Bind account, destination, artifact revision and approval; preserve uncertain attempts and reconcile without repeat sends.

**Acceptance:** Restart after dispatch-before-receipt does not resend; mixed outcomes persist; cross-owner and changed-byte approval denied; expired/revoked OAuth yields clear hold. Existing original TikTok attempt remains status-only.

### MVP-21 — Qualify official TikTok account connection and delivery

Existing cards: C publishing. Starting paths: `rust/server/src/publishing_users/`, `rust/server/src/publishing/`, `docs/readiness/`.

Inspect existing official adapter/capabilities and provider approval for TikTok. Implement missing bounded adapter lifecycle only if supported. Prepare synthetic contract tests and a sanitized qualification runbook before an explicitly authorized real delivery.

**Acceptance:** Correct account and requested visibility verified; terminal provider result independently read back; reload/restart retains receipt; failure/expiry/revocation do not leak credentials or duplicate sends. If access is missing, mark external blocker; unsupported is not passed.

### MVP-22 — Qualify official Instagram Reels account connection and delivery

Existing cards: C publishing. Starting paths: `rust/server/src/publishing_users/`, `rust/server/src/publishing/`, `docs/readiness/`.

Inspect existing official adapter/capabilities and provider approval for Instagram Reels. Implement missing bounded adapter lifecycle only if supported. Prepare synthetic contract tests and a sanitized qualification runbook before an explicitly authorized real delivery.

**Acceptance:** Correct account and requested visibility verified; terminal provider result independently read back; reload/restart retains receipt; failure/expiry/revocation do not leak credentials or duplicate sends. If access is missing, mark external blocker; unsupported is not passed.

### MVP-23 — Qualify official Facebook Page Reels account connection and delivery

Existing cards: C publishing. Starting paths: `rust/server/src/publishing_users/`, `rust/server/src/publishing/`, `docs/readiness/`.

Inspect existing official adapter/capabilities and provider approval for Facebook Page Reels. Implement missing bounded adapter lifecycle only if supported. Prepare synthetic contract tests and a sanitized qualification runbook before an explicitly authorized real delivery.

**Acceptance:** Correct account and requested visibility verified; terminal provider result independently read back; reload/restart retains receipt; failure/expiry/revocation do not leak credentials or duplicate sends. If access is missing, mark external blocker; unsupported is not passed.

### MVP-24 — Qualify official Snapchat Spotlight account connection and delivery

Existing cards: C publishing. Starting paths: `rust/server/src/publishing_users/`, `rust/server/src/publishing/`, `docs/readiness/`.

Inspect existing official adapter/capabilities and provider approval for Snapchat Spotlight. Implement missing bounded adapter lifecycle only if supported. Prepare synthetic contract tests and a sanitized qualification runbook before an explicitly authorized real delivery.

**Acceptance:** Correct account and requested visibility verified; terminal provider result independently read back; reload/restart retains receipt; failure/expiry/revocation do not leak credentials or duplicate sends. If access is missing, mark external blocker; unsupported is not passed.

### MVP-25 — Qualify official YouTube account connection and delivery

Existing cards: C publishing. Starting paths: `rust/server/src/publishing_users/`, `rust/server/src/publishing/`, `docs/readiness/`.

Inspect existing official adapter/capabilities and provider approval for YouTube. Implement missing bounded adapter lifecycle only if supported. Prepare synthetic contract tests and a sanitized qualification runbook before an explicitly authorized real delivery.

**Acceptance:** Correct account and requested visibility verified; terminal provider result independently read back; reload/restart retains receipt; failure/expiry/revocation do not leak credentials or duplicate sends. If access is missing, mark external blocker; unsupported is not passed.

### MVP-26 — Qualify official X account connection and delivery

Existing cards: C publishing. Starting paths: `rust/server/src/publishing_users/`, `rust/server/src/publishing/`, `docs/readiness/`.

Inspect existing official adapter/capabilities and provider approval for X. Implement missing bounded adapter lifecycle only if supported. Prepare synthetic contract tests and a sanitized qualification runbook before an explicitly authorized real delivery.

**Acceptance:** Correct account and requested visibility verified; terminal provider result independently read back; reload/restart retains receipt; failure/expiry/revocation do not leak credentials or duplicate sends. If access is missing, mark external blocker; unsupported is not passed.

### MVP-27 — Join edit recipes to trustworthy performance evidence

Existing cards: A05. Starting paths: `rust/server/src/publishing/`, `lib/production-service.mjs`, `docs/readiness/`.

Join official observations to workspace, source moment, recipe revision, artifact and post ID. Preserve collection timestamps, metric definitions and cohort/window. Expose review/download of strong performers.

**Acceptance:** Missing metrics remain unknown; retries do not duplicate observations; comparisons use comparable post age; winning observation does not prove causality or authorize automatic policy promotion.

### MVP-28 — Make retention safe under storage pressure

Existing cards: A05/A06. Starting paths: `rust/server/src/storage.rs`, `rust/server/src/admission.rs`, `lib/live-capacity.mjs`.

Implement dry-run retention candidates by policy and ownership, excluding active leases, unresolved publication evidence and unverified sole copies. Track byte accounting and deletion receipts; preserve creator originals.

**Acceptance:** Disk-pressure fixture frees only eligible derivatives/caches; active/held originals remain; interrupted cleanup resumes idempotently; per-tenant usage reconciles. Production deletion requires separately reviewed plan.

### MVP-29 — Prove independent backup and restoration

Existing cards: A06/A07. Starting paths: `deploy/`, `docs/DEPLOYMENT.md`, `docs/readiness/`.

Create isolated backup/restore tooling and drills for catalog, media manifests, job leases and publication evidence. Document encryption/key custody, restoration objectives and rollback constraints without storing secrets.

**Acceptance:** Fresh isolated instance restores counts/hashes and uncertain receipts; jobs recover without duplicate sends; missing media explicitly held; backup is independent of the primary drive/host. Record measured RPO/RTO, not promises.

### MVP-30 — Package paired deployment and reversible upgrades

Existing cards: A07/A08. Starting paths: `deploy/`, `tools/verify-content-release.mjs`, `docs/DEPLOYMENT.md`.

Build immutable paired manifests/images, migrations, health/readiness and configuration templates for cloud and connector. Verify compatibility across rolling upgrade and safe rollback with new receipts.

**Acceptance:** Clean-room install works without developer paths/accounts; unsupported worker versions hold; secrets supplied externally; release mismatch stops transfer but preserves independent work. Production canary is separate and requires access.

### MVP-31 — Validate security boundaries and customer onboarding

Existing cards: A01/C release. Starting paths: `rust/server/src/publishing_identity.rs`, `rust/server/src/publishing_access.rs`, `public/publish/`, `docs/readiness/`.

Run two unrelated creator onboarding journeys, device enrollment/revocation, OAuth CSRF/state, asset/link authorization, SSRF/path traversal and logout/expiry tests. Apply focused fixes with explicit scopes.

**Acceptance:** Every declared boundary has negative regression coverage; browser/mobile errors are actionable; no private media or credentials leak in logs. Include report-problem/support route and deletion/export behavior. C17 remains excluded unless handed off.

### MVP-32 — Measure capacity at 1, 5, 10 and 25 streams

Existing cards: A05/A08. Starting paths: `tools/`, `docs/readiness/`, `rust/server/src/supervisor/diagnostics.rs`.

Build bounded synthetic replay and failure-injection harness; measure lost seconds, queue age, stage time, RAM/disk and cost per useful clip. Run low scale locally; 25-stream run only on approved adequate infrastructure.

**Acceptance:** Publish reproducible workload/results and tested limits; no fabricated live-platform evidence; overload degrades explicitly; capture/render/upload/reconciliation remain bounded and tenant fairness holds.

### MVP-33 — Implement subscription entitlements and usage settlement

Existing cards: A05. Starting paths: `rust/server/src/admission.rs`, `rust/server/src/settings.rs`, `docs/readiness/`.

Define finite plans/trials, concurrency/retention/processing limits and durable usage settlement using existing billing integration if present. If absent, document provider selection for owner decision; implement provider-neutral entitlement logic and fake-event tests only.

**Acceptance:** Duplicate/out-of-order billing events and cancellation/restart cannot grant extra capacity or erase data; usage reservation settles once; transparent overage/limit UI. Real paid checkout/refund lifecycle remains external until configured.

### MVP-34 — Qualify the complete creator SaaS MVP release

Existing cards: A01–A08/C release. Starting paths: `docs/CREATOR-SAAS-MVP.md`, `docs/readiness/`, `tools/verify-content-release.mjs`.

Collect immutable artifact/repo SHAs and all ticket evidence; run two-creator end-to-end ingest or live capture → search → edit → review → official publish → metric readback → restart/restore. Declare availability only for qualified platforms and tested quotas.

**Acceptance:** All required evidence lanes pass, or exact remaining blockers prevent release claim. No ticket closure based only on code merge. Deployment rollback and operator runbook exercised; 50 accounts/25 concurrent is a target until measured.
