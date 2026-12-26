# Private edit mirror observation

This candidate stays off in the FireVault service. An isolated caller can construct
`createCloudLibrary` with `requireEditMirror: true`, the ordinary disk importer
and a fresh temporary catalog. Use it only for generated reviewed MP4 fixtures.
Keep the existing transfer gate and release checks. Neither the host entry point
nor any deployment setting enables this behavior.

An eligible completed `/video` row must provide a single `editMirror` object
containing exactly `version: 1` and `sha256` (64 lowercase hexadecimal characters)
for the served output. The catalog's source length and original digest do not
describe those bytes. The importer pins the edit digest, route, clip ID and source
attribution before the first range. The HTTP total and ETag still constrain resume.
Before local registration the staging hash and fresh producer row must agree.
A local review decision and permission to publish remain separate.

A verified transfer has a `verifiedAt` observation time. It describes the last
successful check. The ordinary legacy copy has no such proof. Missing or changed
bindings, older unbound receipts and ambiguous registration cannot be repaired
by repeating the transfer. Keep both sides and investigate. A cold readback or
an explicit recheck resolves the saved local asset through the catalog and reads
its bytes once to confirm the producer hash. Passive catalog refresh only checks
identity metadata. It cannot detect local damage until the next file check.

For a disconnected observation, use a generated file larger than 256 KiB.
Pause after one range, rebuild both import objects, resume and reopen from disk.
Require one upload ID, one local item, the same producer and served file digest,
and no media requests on the last restart. Also try stale producer and local
bytes, changed metadata before registration, denied permits, an older receipt
and a catalog with only originals. Preserve the first receipt and any partials.
See `tests/firevault-cloud-import.test.mjs` for the focused regression cases.

A rollout needs a separately reviewed paired release, a Cloud projection bound
to the actual output, and an explicit decision on legacy drafts. Stop the
isolated caller to roll back. Keep its synthetic catalog separate from live data
and never replay new receipts through an older writer that ignores their binding.

### Reproduce the private transfer

Use the matching Cloud draft's `tools/observe-firevault-recut.mjs` from
its disconnected environment. Supply an absolute path to this checkout and
the Bun version pinned by this package. The detailed commands are under
“Inspect the matching FireVault copy” in Cloud's
`docs/readiness/OFFLINE-STORY-RECUT.md`. The Cloud command creates a fresh
private catalog. It calls `scripts/observe-cloud-recut.mjs` in a new Bun
process for each read. The server binds only to loopback, allows a single
generated video route and never mounts a publishing client. No real
account, router permit, VM volume or desktop library is used.

If the first response headers were saved but a permit expired before any
media reached disk, the next read starts at zero using the same upload ID,
ETag and total. Once registration may have started, a missing result stays
held. Never clear it to force a second upload. Missing attribution, changed
media, a changed catalog entry or duplicate producer IDs cannot qualify.
Completing a transfer and reopening it both require re-reading the saved
asset and its source attribution. The ordinary transfer path remains off
for this proof unless explicitly constructed by the isolated caller.

### Source integration is not a paired release

This source-only integration deliberately retains the existing checked-in
content-system release identity. The earlier `2026.12.22.1` candidate (and
`2026.12.19.1` before it) is historical rehearsal evidence, not a released
contract or an activation grant. A future coordinated release must pin both
reviewed artifacts, confirm matching identity and rollback, and pass a fresh
private non-posting canary before any explicit deployment decision.
