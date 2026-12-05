# FireVault automatic intake and production

The Mac owns camera/drive originals and LAN access. The VM owns stream capture
and stream originals, stream-edit production and provider publication authority.
FireVault owns local-footage editing and editorial library review; it does not
grant provider publication approval. See [system ownership](CONTENT-SYSTEM-BOUNDARIES.md). These compatibility adapters remain Node/Bun
until the corresponding Rust service passes the same contracts and fixtures.
Do not run both implementations against the same receipt files.

## Flow and acceptance

1. Discover external volumes every 15 seconds. Recursively inventory supported
   videos on first connection and every 15 minutes. Skip the archive itself,
   PMHOME, Time Machine, hidden/backup/system/personal folders and symlinks.
2. Copy originals into `FireVault/Imports`, hash while reading, independently hash
   the destination, and save an atomic receipt before catalog registration.
   Identical bytes from multiple cards share one verified archive file. Preserve
   every source card and each source receipt.
3. During router-confirmed quiet periods, consider only archived Imports and Uploads
   explicitly selected by `deployment.json.vmSourceAssetIds` for VM production.
   The default selection is empty: camera ingestion does not replicate the archive. Hash the
   immutable archived copy; persist its upload UUID before any network mutation.
   Resume from the VM offset after interruption. Reuse matching verified VM
   sources and local hash receipts instead of submitting duplicates.
4. Wait for VM full-decode verification with matching SHA-256 and byte count.
   Verification failure is held; it never creates an automatic replacement job.
5. The VM production supervisor screens verified library sources, queues edits,
   and admits only outputs satisfying its existing speech, technical, visual,
   exact-output-hash and duplicate gates to the publisher. FireVault does not
   manufacture approval or mark a submission as verified publication.
6. VM outputs appear through the existing shared VM catalog. Performance evidence
   uses the Rust learning report. A new source upload alone proves neither an
   edit nor a public post.

## Storage and concurrency

- Mac intake, uploads and previews preserve a 10 GiB free-space floor. Local
  renders also check this floor. Original footage and final edits are not evicted.
- The VM bridge requires a fresh storage measurement and at least 16 GiB plus
  twice the candidate input size. It pauses on VM storage/backlog pressure,
  disabled autopilot or an account other than `clipmagnet69`. It chooses a smaller
  eligible input when the oldest input cannot fit, retaining oversized work.
- Only one bridge transfer/verification may be outstanding. The VM supervisor is
  configured for one pending production job, with the existing $15/day shared AI
  ceiling. Existing posting rates and verification holds remain intact.
- Only regenerable thumbnail cache files matching a SHA-256 `.jpg` filename can
  be pruned. Cleanup excludes pending previews and targets 1 GiB/30 days, checked
  at most once per minute during new preview generation. It never removes source
  media, upload receipts, `.part` files, or publication evidence.
- These controls provide backpressure, not unlimited capacity. Other processes
  can consume disk space; current checks are not a cross-process disk quota.
  The bridge can pause indefinitely when protected VM sources occupy the reserve.
  Verified replica eviction/tiering and multiple archive pools remain work.

## Persisted state and recovery

`~/Library/Application Support/FireVault/production-bridge.json` maps archive
SHA-256 to asset ID, aliases, file identity, stable VM upload UUID and phase.
Keep it with `FireVault/Imports/imports.json`, review state, and upload receipts.
A corrupt state file must fail visibly rather than silently resetting IDs.

`/api/status.production` exposes transfer phase, percentage, pending/verified/held
counts and errors. The browser shows transfer/waiting state. Inspection is read
only; posting remains governed by the VM account and its production controls.

To pause a source transfer, remove its asset ID from the selection and reload the
Mac service at idle; partial copies and receipts remain intact. Disabling VM
autopilot also prevents new admission. An upload already underway may
finish storing its source; it cannot publish that original. Disable the VM
production supervisor separately to pause edit creation/automatic audits, and
pause posting separately to stop new provider submissions. Never retry an
uncertain provider submission as a fresh upload.

Before replacing the Mac service, wait for active camera imports, browser uploads,
VM copies and local renders to drain. MCP uploads retain their resumable IDs.
Run `bun run firevault:check`, preserve runtime state, then restart the existing
LaunchAgent. To roll back, retain new receipts and disable new automation first;
restore the previous compatible application without reverting publication state.

## Qualification boundaries

Regression tests cover external-drive intake, duplicate cards, low-space
pause/recovery, escaped paths, restart/lost-response resume, account changes,
stale capacity, matching remote sources, checksum mismatch and cache exclusions.
Live validation must separately prove camera inventory reconciliation, archive
playback, remote source verification, a generated edit, verified publication and
later performance retrieval. Do not combine these into one green status.

The current VM checkpoint still has historical uncertain submissions. No bulk
retry or removal is authorized by this automation. Rust transfer/queue migration,
shared storage reservations, backup/restore qualification and safe VM replica
reclamation remain separate release gates.

## Platform provenance

VM copies retain a source URL receipt bound to their SHA-256. The bridge forwards
that provenance when registering the VM library source. Kick, Twitch, YouTube
and TikTok banner selection belongs to the VM rendering contract; a source URL
or verified source-channel metadata selects the platform and creator. Filename
matching and the publishing account are not source attribution. Camera footage
has no platform banner. The optional ordinary creator tag is separate.

The VM changes live in the sibling Cloud checkout and need independent deployment
qualification; do not assume a passing Mac checkpoint means VM branding is live.

## VM stream ownership and quiet transfers (2026-12-03)

TikTok LIVE capture now runs on the VM in a separate watcher. The local
`firevault:live` command refuses recording and explains the replacement. Existing
local samples are retained; the local launchd recorder has been removed.
See the VM repository `docs/TIKTOK-LIVE.md` for capture and editing qualification.

Both the Mac-to-VM automatic production bridge and VM-to-Mac imports require
`~/Library/Application Support/FireVault/network-quiet.json`. A trusted router
collector must atomically write fresh measurements with `scope: "router-wan"`,
`measuredAt`, `uploadBps`, `downloadBps`, `quietSeconds`, `streaming`, and `lanBusy`.
Both `streaming` and `lanBusy` must explicitly be false. Unknown LAN activity
cannot be inferred from idle WAN counters.
Only a sample <=15 seconds old, explicitly not streaming, both WAN directions
<=64 KiB/s and at least 120 seconds quiet admits a transfer. A missing collector,
unknown stream status, busy network or stale measurement holds it. Do not create
fake quiet evidence or substitute this Mac's counters. Router integration remains
unconfigured pending a trusted measurement integration. This is intentionally fail-closed.

The bridge uses at most 64 KiB upload chunks and paces at 32 KiB/s. It checks the
gate between chunks; up to one in-flight chunk may
finish before a new hold. Metadata browsing still works. Explicit video playback
uses bandwidth and is not covered by the background-copy guarantee.

Completed VM edits (not source-library originals) are considered every minute
for one-at-a-time local archiving. VM downloads use 256 KiB ranges and a two-second
pause between chunks (maximum 128 KiB/s plus request latency). The gate is checked
before every range and after receipt. The partial's offset, media validator and
total size must agree; changed media is held rather than silently mixed.

`.cloud-<VM-id>.json` is the durable transfer receipt in Uploads. Completion uses
a stable UUID and SHA256 with the existing verified uploader, so a retry after
local finalization cannot create another local copy. Completed receipts reuse the
same asset across service restarts. VM copies are named `<UUID>-vm-<VM-id>.mp4`
and excluded from the upload bridge to prevent VM -> Mac -> VM loops. Original
media, source attribution and receipts are preserved. VM media is not deleted by
this mirror. Router telemetry is required before automatic downloads can run.

### Router identified: eero

The user supplied eero hardware photos for the Bigballer network. The exact
submodel was not reliably read. Eero's official live-data view reports device
and whole-network Internet upload/download rates but explicitly excludes local
network traffic. An eero app reading alone cannot satisfy `lanBusy: false`.
No authenticated telemetry integration or LAN/radio-utilization feed is connected.
Bulk copying therefore remains held; do not fabricate `network-quiet.json`.

The eero app exposes Settings → Advanced networking → Network services → SQM.
SQM can reduce latency but does not prove that a transfer will not affect a
stream. No router setting was changed by this work.

Sources checked December 3, 2026:

- https://eero.com/support/articles/how-do-i-see-how-much-bandwidth-my-devices-are-using
- https://eero.com/support/articles/what-is-smart-queue-management-sqm
