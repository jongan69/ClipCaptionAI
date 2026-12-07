# Paired architecture audit — December 7, 2026

This is a source audit, not a new backlog, proof of dead code, or release sign-off.
Use the [creator roadmap](CREATOR-HUB-ROADMAP.md) for sequencing and the
[ownership contract](CONTENT-SYSTEM-BOUNDARIES.md) for boundaries.

## Evidence and next decisions

The audit used FireVault main `960ec1d` and Cloud main `ea3c972` plus the
paired roadmap change. Inventory: 537 FireVault and 2,067 Cloud tracked files on
the roadmap branches. Exact duplicate scan: 1,454 tracked JS/TS/Rust/Python/shell
files of at least 128 bytes; four byte-identical groups. This does not detect
similar algorithms, dynamic call sites, or deployed consumers.

| Finding | Disposition and verification |
| --- | --- |
| The Cloud handoff still included commands targeting historical development branches; README entry points did not link the new roadmap. | Make main and issue claims the live entry points; retain dated evidence in Git. |
| Two copies each of the contract release reader, verifier and verifier fixture; identical in the audited trees. | Treat these as deliberate lockstep release artifacts while both repos build independently. Verify exact parity, not a runtime dependency on the other checkout. |
| Identical subprocess utilities: FireVault `scripts/command-utils.mjs` and Cloud `lib/command-utils.mjs`. | Keep provisionally. Check callers, release packaging and runtime compatibility before deciding if generation or an independently versioned helper is warranted. No extra service or dependency for one identical small module. |
| Cloud legacy Node API/worker and opt-in Rust publishing coexist; Compose gives them separate service profiles/storage. | Intentional migration overlap, not dead code. Cloud #334/#348: prove one owner for each delivery, exact media, restart/no-resend, provider receipts and rollback before removing the fallback. |
| FireVault's host owns intake/catalog; Rust media tools and optional Windows workers consume its work rather than owning another catalog. | FireVault #31/#38/#63 and Cloud #325–#328: consolidate connector arrivals behind one verified asset admission, not one copy of ingest per source. Only declare an importer obsolete after new and legacy receipts, sidecars, restart and replay match. |
| No measured end-to-end performance in this pass. | Measure install-to-first-searchable asset, capture gaps, p50/p95 queue and stage latency, disk/cache pressure, and time to confirmed destination receipt separately. Compare like-for-like before optimizing. |

## What “ready for other creators” means

- A solo camera operator can install, import, search, preview and export with no
  CLI, optional model account, GPU, or forced cloud copy.
- A small crew can contribute without inheriting permission to publish; an
  editor can use originals/proxies and return an editable draft or final
  export. Preserve original bytes and keep automated editing opt-in.
- A live creator gets understandable capture, edit and independent publishing
  status. One failed destination must not recreate successful ones.
- Try the same journey on a clean Mac and Windows machine with different
  compute/storage, two unrelated workspaces and one interrupted transfer.
  Failures should explain what to do next. Keep runtime/identity checks, operation
  recovery and published receipts separate from source verification.

## Retirement rule

Before deleting any candidate, check static and dynamic imports, route and
workflow registries, package entry points, install scripts, Compose/systemd,
published worker executables and old-data/rollback readers. Verify the
replacement through the real entry point, then remove wiring and code in a
scoped review. Unknown usage is not permission to delete; an old name, test
fixture or compatibility reader is not dead code.
