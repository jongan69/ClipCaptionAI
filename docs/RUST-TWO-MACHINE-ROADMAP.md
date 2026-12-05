# Rust port: two-machine roadmap

Owner direction, December 3, 2026: the whole application is being ported to Rust. This computer works on and manages the content library and Pi development; the other computer works on the VM side. This supersedes the audit's suggestion to defer the full port or treat Rust only as a publishing sidecar.

This is a coordination plan, not evidence that Rust replacements are already deployed. Live Node implementations remain the compatibility baseline until qualified cutover. Browser HTML/CSS/JavaScript remains browser code, consistent with the existing VM port ledger; Rust is the server/worker/background-service target. External tools such as FFmpeg and existing model runtimes need not be rewritten merely to claim a Rust port.

## Ownership

| Area | This Mac: library/Pi | Other computer: VM Rust |
| --- | --- | --- |
| Source of truth | Local asset locations, mounted devices, imports, catalog and archive receipts | Accepted edit jobs, capture state, render results, approval and publication receipts |
| Rust implementation | FireVault catalog/media API, transfer/import service, MCP backend, local worker adapter and Pi client/agent | Complete app routes, storage/recovery, queues, capture/scanners, editing/render orchestration, background jobs and publishers |
| UI | Library browse/search, progress, upload, phone review client and Pi health screen | VM editor/production/account/publishing surfaces and their API behavior |
| Storage | Archive mount safety, media verification, proxies/indexes and verified imports | Existing run/spec/receipt compatibility, migration, retention, backups and rollback |
| Ingest | Camera/SD/attached-drive discovery and copy | Stream/replay/YouTube acquisition and cloud jobs |
| Deployment | Mac library and Pi services, local logs/health, LAN addressing | Oracle candidate qualification, resource limits, ingress, provider configuration and VM cutover |
| Integration | Consume versioned VM contracts; submit media and observe jobs | Consume versioned library contracts; retrieve authorized assets and return results |

This Mac must not independently implement a competing VM queue or publisher. The other machine must not assume a path such as `/Volumes/Backup HDD` exists on the VM. Neither side writes directly into the other's runtime state. Transfers go through the agreed media API; metadata references are not copies of footage.

Development machines are not production worker roles. Running a render on this Mac does not make it the job authority. The Pi is optional: production and library access must continue when its screen or agent is offline.

## Shared contracts: first joint milestone

Agree versioned schemas and representative fixtures before building both ends. These are proposed contracts, not invented existing endpoints:

1. **Capabilities and health:** protocol version, supported operations, source availability, worker capacity, maintenance state and structured errors. Distinguish no data, offline and failed.
2. **Asset identity:** stable asset ID, content hash, duration/codecs, provenance, locations, proxy/transcript references and access scope. A VM clip ID and a local path are not interchangeable identities.
3. **Transfer:** initiate, offset/chunk acknowledgement, progress, cancellation and hash-bound finalize. Retried finalize registers one asset. Large master support must not silently lower quality.
4. **Edit/job:** immutable source IDs/time ranges, versioned plan, idempotency key, owner, progress and result references. The VM owns VM job transitions. Local/Pi execution uses explicit delegated jobs if enabled.
5. **Approval/publication:** approved artifact hash, revision, destination/account and verified receipt. Library UI submits review intent; the VM validates it and owns external submission. Unknown outcomes never authorize replay or deletion.
6. **Worker lease:** capability advertisement, lease expiry/heartbeat, cancellation and bounded retry. No exactly-once claim across networks; use idempotent acceptance and reconciliation. Pi work starts with read-only health, then low-cost jobs only after measurement.

Each contract change includes a version, fixture, error cases, migration impact and compatibility window. Producer and consumer both acknowledge it before deployment. Keep fixtures free of credentials and personal footage. Decide the canonical shared schema location together in INT-01; do not silently create a third independent schema authority on this Mac.

## Parallel delivery stages

| Stage | Library/Pi deliverable | VM deliverable | Joint exit evidence |
| --- | --- | --- | --- |
| 0: baseline and contracts | Package current FireVault, preserve catalog/receipts, publish capability inventory | Pin production image/state; reconcile maintenance and P01–P12 ledger | Agreed schema fixtures, owner map and explicit Node/Rust compatibility matrix |
| 1: Rust foundations | Rust library API/MCP, catalog persistence, ranged playback and mount/disconnect handling | Rust HTTP/storage/queue/recovery parity | Same fixture IDs and errors; existing records readable; interrupted work reconciles |
| 2: round trip | Resumable master upload, selected downloads, lineage and phone playback/review | Source admission, actual edit/render, result delivery and hash-bound approval | Real footage from another machine becomes one reviewed library draft; retry creates no duplicate |
| 3: acquisition and discovery | Physical SD/camera proof; transcript/scene index client; Pi health display | Live/VOD/YouTube/recording scanners and production/background parity | Search returns inspectable moments; offline devices and failed sources remain recoverable |
| 4: controlled automation | Optional local/Pi worker integration and resource limits | Publishing/account/destination parity and independent receipt verification | Leases/cancellation/restart tests; authorized per-destination canaries; no unintended publish |
| 5: release | Exact Mac/Pi artifacts, rollback and phone qualification | Exact ARM64 VM candidate, complete parity ledger, restore/rollback and cutover | Full library-to-Rust-VM-to-library journey and preserved historical media/jobs/receipts |

Stages can overlap where their contracts are accepted. Do not wait for every VM workflow to finish before integrating the first real Rust slice; do not call the whole port complete when only that slice or the publishing sidecar works.

## VM acceptance ledger alignment

The VM owner's existing `ClipCaptionAI-Cloud-Rust/docs/PORT-COMPLETION.md` remains the detailed authority for VM parity. This roadmap does not reset completed evidence or close open rows:

- P01/P06: route/schema/docs inventory and full browser/API behavior.
- P02/P03: speech timing, complete media/editor workflows and real output quality.
- P04/P09: job recovery, compatible storage, retention/archive and consistent restore.
- P05: continuous capture, replay/YouTube/recording acquisition.
- P07/P08: publishing plus weekly/production/metrics/experiments and other background services.
- P10/P11/P12: reproducible candidate, isolated ARM staging, backup/rollback and production verification.

Map shared integration tickets to these rows instead of recreating their entire technical backlog here. The sidecar/self-service milestone remains valid inside P07/P08 and customer work; it is not a substitute for P01–P12. Current dated evidence still requires exact-candidate verification. Existing scoped test-pause instructions are not silently revoked by this roadmap update.

## Pi scope

1. Inspect current connectivity, power/storage stability, OS and deployed services before changes.
2. Deliver a glanceable health screen: library reachability, source/drive status, VM maintenance/job status and resource alerts. Show stale timestamps and offline state explicitly; no keyboard-dependent critical flow.
3. Install a restartable, versioned Rust client/agent with bounded logs and safe upgrade/rollback. Select architecture from the actual OS; do not assume an ARM build runs on every Pi installation.
4. Benchmark low-cost optional tasks before delegating production work. Keep expensive transcription/rendering on suitable workers. The Pi never becomes the sole copy of footage, the central publisher or a mandatory control panel.

## Coordination and handoff rules

- This Mac owns changes in the library/Pi lane. The other developer owns VM implementation and release changes. Shared contract edits are joint; do not overwrite either checkout or deploy on behalf of the other lane without coordination.
- Each handoff records branch/SHA, contract version, accepted fixtures, operations implemented, tests actually run, known gaps and next dependency. Historical health is not current deployment proof.
- Integrate at least one real source/output at each joint milestone. Use isolated test storage and publishing off. Never run both implementations as writers against one runtime tree.
- During migration explicitly test intended combinations: current Node VM + current library; Rust VM + Rust library; and only those mixed versions needed for staged rollout. Unsupported versions fail visibly.
- Preserve every source, accepted job, receipt and hash-bound approval across migration. A rollback must reconcile new receipts rather than overwrite them with an old snapshot.
- The scrum master owns dependency tracking and integrated demos, not a third implementation stream. Track one shared backlog with machine ownership and references into the VM ledger.

## Immediate next assignments

**This Mac:** INT-01 contract draft with the VM owner, REL-01 reproducible baseline, LIB-RS-01 Rust library migration plan/implementation, PI-01 live Pi audit and health-client scope. Then resumable MCP upload and the editor round trip.

**Other computer:** reconcile current P01–P12 evidence and intended candidate; own OPS-01/OPS-02; implement VM-RS-01–04 with the matching shared fixtures; expose an isolated integration target with publishing off.

**Joint:** INT-02 real cross-machine round trip and INT-03 compatibility/cutover qualification. Success means the user-facing library workflow works with the Rust VM, not merely that both binaries compile.

## Library organization priority

The [editing blocker plan](FIREVAULT-EDITING-BLOCKERS.md) refines discovery work
after the Jude/Fynite edit request: durable person/shoot annotations and aliases,
honest search coverage, bounded content indexing, reference-analysis recovery and
portable select/recipe packages. Implement these in the Mac Rust library lane;
coordinate VM lineage and metric contracts through INT-01. Missing filename
matches are not evidence that footage is absent. This is planned work, not a
completed feature or authorization to delete media.

The owner-approved [library design](FIREVAULT-LIBRARY-DESIGN.md) adds a Ready-to-review default grouped by original footage, one preferred version per moment with expandable stacks, and one approval for chosen publishing destinations. ORG-01–04 belong to this Mac. The VM owner supplies lineage, QA, account readiness and destination receipts through the shared contract; publishing stays VM-owned. Filename matches never authorize deletion.

## Library Rust implementation started — December 3

`rust/firevault` now contains the typed editorial review core, pinned to Rust
1.100.0 to match the VM checkout. It reads the version-1 Node store, validates
roles/decisions and UTF-16 note bounds, rejects stale revisions/source identity,
and atomically saves before advancing memory. Node-generated fixtures and a
read-only check against the live review store establish initial compatibility.
This is not an HTTP server or production cutover. Fractional timestamp identity,
read-only catalog/media parity, upload recovery, MCP and worker/import services
remain. The current Node service remains the sole production writer.

The Mac's existing cargo/rustup directories are symlinks to the disconnected T9.
They were preserved. The installed validation toolchain uses
`~/Library/Caches/FireVaultRust/{cargo,rustup}` with explicit CARGO_HOME and
RUSTUP_HOME; global PATH was not modified. Builds use one Cargo job.

## Publishing and learning target — December 3

Owner now explicitly authorizes ongoing performance testing of RoadRunners and
other streamers on @clipmagnet69. The current VM remains the publication authority
while Rust parity proceeds. Existing quality gates, source-duplicate reservations,
verification receipts and the configured daily budget remain intact. Posting and
autopilot were re-enabled after a fresh session check; this is not evidence of a
new verified post. One saved replay scan resumed, not the whole backlog.

The first Rust code executing in the live library path is the read-only learning
report in `rust/firevault/src/learning.rs`, invoked by the compatibility adapter
through `firevault-learning`. Its typed input/output and tests are the shared
report contract; the VM's existing source/experiment ledger remains authoritative.
Do not create a second experiment assignment or publication queue in FireVault.
The VM Rust owner should consume/preserve those ledger records rather than
regenerate assignments during migration.

Next acceptance: source moment + recipe version + artifact hash + account/post ID
must join to age-matched observations. Preserve unknown outcomes and missing
metrics. Compare source/channel cohorts before adopting recipes; underpowered
samples remain collecting. Repeat a treatment on new eligible moments rather
than repeatedly submitting the same footage. Automatic treatment promotion needs
explicit experiment evidence and a reversible policy revision; it is not enabled
by the new read-only report.
