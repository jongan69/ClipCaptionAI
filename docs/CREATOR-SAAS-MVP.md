# Creator SaaS MVP execution ledger

**Product order:** [Creator hub roadmap](CREATOR-HUB-ROADMAP.md), organized footage first, then opt-in editing; cross-posting qualification is parallel.

Updated: 2026-12-05. This identical document is the cross-repository delivery index.
It refines the existing Cloud A01–A08 and publishing C cards; it does not replace
provider evidence or authorize spending. Current deployed baseline is paired
`content/2026.12.05.5`; subsequent source changes are not deployed by implication.

## Product and acceptance

A creator can configure watched streams, ingest camera footage through an optional
local connector, find source moments, request edits, review exact outputs, and
publish to their own qualified accounts with durable outcomes. Initial capacity
target: 50 creators / 25 simultaneous streams, not yet load-qualified. Originals
stay on creator drives; only proxies and explicitly selected originals go to cloud.
Every quota, root, origin, account and worker capability is installation-specific.

MVP is accepted only after two unrelated workspaces complete the journey with
cross-workspace denial; capture continues during processing backlog; restart
preserves jobs and uncertain deliveries; an independent backup restores; the
agreed workload fits measured resource limits. A successful build is not release
acceptance. Provider approval remains an external dependency per destination.

## Ownership and migration

Source inventory: the paired [Cloud workspace migration design](https://github.com/jongan69/clipcaptionai-cloud/blob/b497cf467b3a5ef3651a00e208dffba7840b1cbd/docs/readiness/workspace-migration.md) records the FireVault ID/revision mapping and rollback boundaries. Scoped local proofs do not qualify a production migration or the full two-workspace journey.

| Responsibility | Current authority | Target authority |
| --- | --- | --- |
| Originals, drive ingest, verified local copies | FireVault Mac | Creator storage connector |
| Catalog, search, metadata, corrections, processing leases | FireVault Mac | Cloud workspace catalog; edge cache/journal |
| Stream capture/chat and stream editing | Cloud VM | Bounded capture and processing pools |
| Processing execution | VM and qualified Windows capabilities | Capability-scoped local/cloud workers |
| Approval, OAuth, sends, reconciliation, metrics | Cloud publishing owner | Same single authority, workspace-scoped |

Preserve asset IDs, source revisions, hashes and receipt IDs. No dual catalog
writers or duplicate publisher. Future cloud catalog migration uses snapshot,
checksum/count comparison, write fencing, catch-up and explicit cutover; rollback
must retain new receipts. Do not expose today's trusted-LAN FireVault as SaaS.
Do not force the Rust migration ahead of proven compatibility with existing data.

## Ordered work and evidence

States: planned / implementing / locally verified / deployed / operationally
qualified / externally blocked. Each evidence lane is independent.

| Card | Scope / owner | State | Acceptance evidence still needed |
| --- | --- | --- | --- |
| A03/A08 capture isolation | Cloud live-stream runner; Mac Codex | Locally verified; not deployed | Slow upload/review cannot delay next capture; bounded spool; graceful stop and restart journal; actual live gap measurement |
| A01 workspace ownership | Cloud identity + FireVault catalog boundary | Planned | Two unrelated creators cannot fetch, mutate, search or sign each other's assets/jobs/accounts |
| A02 asset/location contract | Both repos | Planned | Location-neutral immutable asset revision used by cloud and edge; unavailable originals hold only dependent jobs |
| A06 private object storage | Cloud storage adapter + edge transfer | Planned | Scoped resumable upload, checksum verification, quota reservation, cleanup and restore |
| A07 authoritative catalog/jobs | Cloud + FireVault migration adapter | Planned | One writer, leased jobs, duplicate admission and crash recovery; snapshot/cutover/rollback proof |
| A08 Windows qualification | FireVault host + Windows executor | Partial: cached quality passed | Uncached/resumed transfers, same-model transcription, service startup/restart and reproducible packaging |
| C publishing qualification | Existing Cloud publishing owner | Partial / provider gates open | Per-destination official receipt, reload, isolation, expiry and uncertainty without resend; preserve original TikTok attempt |
| A05 capacity/cost | Cloud capture/worker pools | Planned | 1/5/10/25-source workload ladder, queue age, lost seconds, resource cost and fairness |
| Recovery and storage | Both repos | Planned | Disk-full/worker-loss/network-loss drills; independent backup restore; verified retention; no original deletion on mere upload |
| Customer UX | Cloud web + edge onboarding | Planned | Clear ingest, processing, review and publication states; useful errors/retry; device offline behavior; accessible mobile review |

Chat support is platform-specific. Twitch/YouTube discovery support is not proof
of live recording or chat availability. Existing primary Kick and managed TikTok
chat paths must retain provenance. No invented handles or provider receipts.

## Active change: capture isolation

Bases: Cloud `721de0995c82f0e0a86e06044943ffdc4fa84912`; FireVault
`84aa9da2cd783693c8c05d8d59e592a92fe52428`. Clean source checkpoints preserved in
both repositories at `refs/checkpoints/saas-mvp-20261205`. Coordination:
[Cloud issue 302](https://github.com/jongan69/clipcaptionai-cloud/issues/302).

Plan: separate capture from serialized handoff/review, serialize atomic state
writes, propagate shutdown cancellation to loopback requests, then regression-test
slow processing and restart state. Preserve six-pending / quarantine / disk reserve
limits. Do not increase capture admission ceilings to hide backlog.

Failure modes: concurrent journal writes losing state, upload cancellation deleting
unverified media, processing failure terminating capture, endless processing loops,
shutdown hanging on HTTP, and capture continuing after disk reserve is reached.
Dependencies: current loopback source admission and canonical full-decode receipts.
No data-schema migration required for this slice; optional diagnostics must remain
backward compatible. No paid APIs or live sends in verification.

Rollout: focused tests, full diff review, paired contract checks, immutable candidate
and rollback record, then separate VM canary preserving existing spools/receipts.
Current capture still has recorder-finalization/discovery gaps; this slice removes
processing latency, not every possible recording gap. Persistent segmentation and
fenced multi-host ownership remain separate acceptance work.

## Session verification log

- 2026-12-05: fetched both remote main refs; clean local heads match bases above.
- Read AGENTS.md, current ownership contract, parallel-work guide and issue 302.
- Mac load 2.78, swap 3863 MiB before targeted work. No broad build launched.
- Cloud implementation: `8e703ff9820d43b8344788066338a7e8360bce07`
  ([source](https://github.com/jongan69/clipcaptionai-cloud/commit/8e703ff9820d43b8344788066338a7e8360bce07)).
  Paths: `lib/live-stream-runner.mjs` / `runLiveWorker`,
  `lib/live-library-client.mjs` / `createLiveLibrary`,
  `tests/live-stream-runner.test.mjs`. No new dependency or persisted schema change.
- Seven new focused regressions pass: upload stall, review stall, processing error,
  low disk, HTTP cancellation, journal failure stopping both loops, and retained
  pending IDs over restart. Journal tests use temporary directories; media/network
  dependencies in runner tests are injected, so they do not prove real capture.
- 37 Cloud tests pass across runner, capacity, recovery, source client, chat,
  source dispatch, watchlist, reconciliation and content contract suites.
- Three FireVault release/verifier tests pass. Cross-repository candidate identity
  check passes with `releaseReady:false`, `liveVerified:false` as expected.
- Real two-repository loopback bridge qualification passes all 11 checks with
  synthetic FFmpeg media: mismatch denial, contract agreement, explicit selection,
  attribution, lost acknowledgement/resume, one ingest, full decode/hash, canonical
  readback, raw-publication denial, replay and original preservation.
- Node syntax and `git diff --check` pass. Full suite, coverage/mutation metrics,
  native Rust build, real-provider delivery and 25-stream load are not qualified.
- Deployment: unchanged on content/2026.12.05.5. New provider sends: zero.
  Source main advances independently; no release tag was moved or newly issued.

Reproduce from the Cloud repo:

```sh
node --test tests/live-stream-runner.test.mjs tests/live-capacity.test.mjs tests/live-recovery.test.mjs tests/tiktok-live-source.test.mjs tests/live-chat.test.mjs tests/live-stream-source.test.mjs tests/live-watchlist.test.mjs tests/live-reconcile.test.mjs tests/content-system-contract.test.mjs
node tools/qualify-firevault-bridge.mjs /path/to/ClipCaptionAI
node tools/verify-content-release.mjs /path/to/ClipCaptionAI /path/to/ClipCaptionAI-Cloud --candidate
```

From FireVault: `node --test tests/content-release-verifier.test.mjs tests/firevault-release.test.mjs`.
Use installation paths; no LAN address or credentials are needed for these checks.

Next evidence: qualify an immutable VM candidate and graceful restart with existing
spools; measure capture gaps on an authorized live source before changing admission
capacity. Then establish A01/A02 ownership inventory and location-neutral asset
boundaries before moving catalog authority. Paid infrastructure provisioning and
new provider approval remain separate external actions.

## Update discipline

For every coherent change, append date, card, exact paths/symbols, base/head SHAs,
checks and observed outcomes, migration/rollback impact and open blockers. Keep
source, local verification, deployment and provider qualification distinct. Link
PRs/issues rather than copying private logs. Never commit credentials, signed URLs,
raw customer media or runtime receipts. Update both copies and compare bytes before
committing. Keep historical observations dated; do not silently turn plans into
completed claims. GitHub Actions is not a paid release gate; local checks remain
required. Focused local tests are authorized despite historical pause text.

## Windows execution queue — December 5

The [ordered ticket queue](WINDOWS-MVP-QUEUE.md), [local-model execution handoff](WINDOWS-MVP-EXECUTION.md)
and [machine-readable dependencies](mvp-tickets.json) define 35 scoped work packages.
[Cloud #321](https://github.com/jongan69/clipcaptionai-cloud/issues/321) tracks progress;
each ticket lives in its owning repository and refines the existing A/C cards.
FV-FIND-01 prioritizes rave/person/activity/location filters immediately after the
baseline; MVP-16 retains the later cloud-search integration gate.
FireVault PR #30 is merged; both remote main branches contain the earlier shared
ledger. No production release is implied. Provider and hardware gates remain explicit.

## MVP-01 Windows baseline — December 5

Windows WSL2 reproduced paired candidate identity, all 11 synthetic bridge checks
with zero provider sends, 37 Cloud focused checks and three FireVault release
checks. The first bridge run hit the WSL temp disk reserve and passed with
scratch on the WSL filesystem. Candidate checks do not validate deployed hosts.
See [Cloud Windows baseline evidence](https://github.com/jongan69/clipcaptionai-cloud/blob/main/docs/readiness/windows-baseline.md)
for the exact bases, commands, versions and limitations. Independent review
and paired integration are required before closing MVP-01.

### Sprint handoff

Baseline evidence PRs are Cloud #350 and FireVault #40. Initial evidence heads:
Cloud `6977f284613470c5bfce848be515b28ee3f781ab`, FireVault
`9403d8bff67acf0cd923a7ae760c4d33e5182c28`. Both source candidates matched
release identity 2026.12.05.5. The initial synthetic bridge failed with HTTP
507 on WSL /tmp, below the 12 GiB intake reserve. Scratch on the WSL filesystem
resolved it without a policy change. All 11 bridge checks and all 40 focused
fixtures passed. FV-FIND-01 is the next implementation slice after accepted
MVP-01 integration.

Use installed T3/local models first for implementation and first-pass review.
Dispatch one bounded slice at a time with an isolated checkout, exact owned
paths/symbols and one measurable criterion. Verify the actual diff and results.
Greg owns sequencing and the next T3 cross-posting dispatch. Coordinate before
editing claimed files or starting a competing run.

Track cross-posting under MVP-20 (approval, idempotency and no resend), MVP-21
(TikTok), MVP-22 (Instagram Reels), MVP-23 (Facebook Page Reels) and MVP-24
(Snapchat Spotlight). Keep MVP-25/26 and their readiness gates. The historical
TikTok Inbox sandbox attempt is status-only evidence. Keep provider and native
ARM64 qualification separate from local x86 results. Cross-posting automated
project tests remain paused. Use manual and static evidence while that pause
is active. No provider sends, broad builds, whole-library processing or
production deployment are authorized by this handoff.
