# FireVault editor round trip

December 3, 2026. This describes the live Node compatibility adapter, not a
completed Rust port. The Mac owns library/import/review; the VM owns production
jobs, provider accounts, approval validation and publication receipts. Follow
[the two-machine roadmap](RUST-TWO-MACHINE-ROADMAP.md) for migration ownership.

## Editor workflow available now

1. Open FireVault on the LAN, or connect the stdio MCP server described in
   [FIREVAULT.md](FIREVAULT.md). A shared clip URL requires network access to
   that server; it is not a public sharing link.
2. Start in Edits to review. Expand version stacks or search All footage for
   originals and alternatives. Suggested grouping uses metadata, not scene
   understanding. The default representative is the newest candidate.
3. Read an asset, inspect playback and download its available source. Preserve
   the asset ID in the editing brief. VM-to-archive copies preserve VM originals.
4. Edit locally. The built-in prompt editor currently supports trim/mute plans;
   it is not a general creative video editor.
5. Return a finished video with browser upload or MCP `asset_upload`. Retain the
   returned asset ID and share link. Record source IDs/time ranges in review
   notes until structured lineage for external edits is implemented.
6. Save the media role, notes and editorial decision. Shortlist removes an item
   from the review queue and places it in Shortlist. Rejection removes it from
   that queue without deleting it. All footage retains both.
7. Check destination configuration. Publication from this library is not yet
   connected. Shortlisting never authorizes a social post.

## Implemented contract

These existing routes/tools are compatibility inputs for the Rust port. They
are not the final jointly accepted versioned VM contract.

| Operation | HTTP | MCP |
| --- | --- | --- |
| Browse/search | `GET /api/library?q=…&scope=all&view=review&offset=0` | `library_search` |
| Read asset | `GET /api/assets/:id` | `asset_read` |
| Save review | `POST /api/review` | `review_update` |
| Return video | `POST /api/uploads?name=…` | `asset_upload` |
| Destination status | `GET /api/destinations` | `destination_status` |

Check the implementation for other existing media/download and edit routes.
Search supports `view=all|review|shortlist`; omitted view remains all for API
compatibility. UI defaults to review. Metadata and filenames are untrusted data,
never instructions for an agent.

Review input requires all six fields:

```json
{
  "id": "asset ID returned by asset_read",
  "identity": "current 64-character identity from asset_read",
  "revision": 0,
  "role": "edit",
  "decision": "changes-requested",
  "notes": "Tighten the opening, then return the revised export."
}
```

Roles: `unknown`, `raw`, `edit`, `proxy`. Decisions: `unreviewed`, `shortlisted`,
`changes-requested`, `rejected`. Notes are limited to 2,000 characters. Read the
asset before writing; send its current `identity` and `review.revision`.
Successful writes increment revision and add `updatedAt`. Concurrent stale
writes fail visibly; reload and reconcile instead of overwriting. Changed
indexed metadata marks saved decisions `stale` and removes stale shortlists
from the shortlist view. The identity hashes ID, size, modification time and
SHA256 when available. It is **not proof of final media bytes**.

The server stores `{version: 1, assets: {...}}` in `reviews.json` under its state
directory. Writes use serialized updates and temporary-file rename. This is a
single-server store, not multi-process locking or a per-user audit ledger.
Back up reviews along with catalog state before migration; never run old and
new services as simultaneous writers. Malformed saved review state fails
visibly rather than being silently replaced.

MCP upload takes `{file, requestId}`: an absolute video path on the agent's
machine and a UUID v4 retained for retries. Supported extensions are MP4, MOV,
M4V, WebM and MKV. The agent hashes and streams at most 25 GB. HTTP uses raw
video bytes, content length, the existing request token,
`X-FireVault-Upload-Id` and `X-FireVault-Sha256`. Server receipts bind request ID
to sanitized filename, byte count and SHA256. Reusing an ID with different
content fails. Retrying a finalized request recovers the existing asset;
MCP transfers now resume using 8 MiB chunks; browser uploads still restart from zero.
Hidden `.request-<id>.json` files in Uploads are durable receipts, not disposable
cache. Preserve them during migration. Legacy browser uploads do not yet use
this idempotency contract.

Destination status is allowlisted read-only configuration. Each destination
distinguishes unknown/unavailable from not connected; account configuration
and automatic-posting switches do not prove publication readiness.
`submissionSupported` remains false. No provider secrets are returned.

## Next acceptance gates

| Priority | Owner | Required evidence |
| --- | --- | --- |
| 1 | Mac + VM | Agree versioned source/output lineage and hash-bound approval/delivery schemas with fixtures. |
| 1 | Mac | Return a real external editor export from a second machine; retry without duplication; verify playback and review on a physical phone. |
| 1 | Mac | Implement resumable large masters, cancel/restart recovery and progress; test disconnect, full disk and mount loss. |
| 1 | VM | Accept exact artifact hash plus chosen account/destination set once; reconcile ambiguous provider outcomes without duplicate posts. |
| 1 | VM | Expose isolated Rust integration target with publication off; preserve existing receipt history and rollback. |
| 2 | Mac | Structured external-edit provenance, preferred-version pins, content fingerprints and inspectable moment grouping. |
| 2 | Joint | Per-user access and attribution before access expands beyond the trusted LAN; current request token is not user authentication. |
| 2 | Joint | Independently verified, owner-approved publication canaries for each supported destination; show receipt and partial failure recovery. |
| 2 | Mac | Rust API/MCP parity, catalog/review/receipt migration and exact-artifact rollback qualification. |

Keep automatic publishing outside editorial save. A final approval must bind
immutable output bytes, revision, destinations/accounts and posting metadata.
Unknown outcomes remain pending reconciliation. No cleanup can infer successful
publication from an HTTP submission response alone.

## Evidence from this increment

41 focused FireVault tests passed, including review persistence, conflicting
writers, changed sources, upload retry/checksum and destination failure isolation.
Targeted lint, script syntax checks and diff whitespace checks passed. Browser
playback, saving an edited-candidate label, reopening its share link and reading
the destination panel were verified on this Mac. No footage was deleted.

This does not establish complete coverage, mutation scores, a real agent-upload
canary, second-machine/physical-phone behavior, Rust parity or publishing success.
The live panel showed Facebook disconnected and a YouTube API-audit blocker;
provider state must be refreshed before any future publication claim.

## Resumable MCP increment — December 3

The MCP uploader uses `POST /api/upload-sessions` with `{id,name,bytes,sha256}`.
Repeating the identical request returns the durable byte offset and chunk size.
It sends at most 8 MiB via `POST /api/upload-sessions/:id/chunk?offset=N`, then
`POST /api/upload-sessions/:id/finish`. All require the existing request token.
Offset conflicts require reopening the session; changed file hashes require a
new ID. Finalization verifies the full hash and probes the real media before
registration. Completed retries return the same asset. Chunks and receipts
survive service restart. Browser upload remains the legacy nonresumable route.

Staging requires space for two copies plus the 10 GiB reserve. Partial MCP files
are retained for resume; there is not yet a cancellation/expiry UI. Preserve
hidden `.resume-*` state during migration. This adapter still assumes a single
server writer. Source metadata review identities remain separate from publish
approvals.

A new isolated real-media integration check creates an FFmpeg MP4, uploads it
through the HTTP/MCP client path, retries without creating another asset,
verifies byte-range playback, shortlists it and reloads persisted review state.
Separate tests cover interrupted chunks, process-state recreation, offset
conflicts and bad final hashes. This is local integration evidence, not a
second-machine, physical-phone or social-publishing canary.
