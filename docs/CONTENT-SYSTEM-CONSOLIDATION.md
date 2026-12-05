# Source consolidation — December 5, 2026

Canonical branch after integration: `main` in both repositories. Paired source release: `content/2026.12.05.1`. This records source integration, not deployment or completed commercial/provider qualification.

## Provenance and conflict decisions

- Local base f04b253b085bd7ba3f4061331855a792b15cff77; local PR25 includes the source-selection boundary and shared release guard.
- Cloud base 190d7f076d74b61c0dc6989d77f3f1d37b6a7fcb; PR314 includes the source capability, consolidation and shared release guard.
- PR304 contributes the dated qualification record. PR305 retry and PR306 transport changes were already present; history joins produced no source change.
- PR307 cancellation, PR308 mixed Inbox, and PR309 reviewed Facebook snapshots were already integrated and extended in PR310. Conflicting hunks retain the newer per-destination buttons, mixed-lane cancellation, reviewed-source hash, independent reconciliation errors and Snapchat/Inbox combinations. Each merge produced no net source change. Their branch ancestry is accounted for without reverting those behaviors.
- PR313 contributes bounded Meta granular-grant discovery and bounded missing-expiry handling. Preview does not authorize selection: missing CREATE_CONTENT still blocks the destination. 34 server Meta tests and 85 publisher tests passed offline.
- Cloud main and port/rust-worker were ancestors of the integration base; no unique commits were omitted. Each original GitHub head was preserved under archive/consolidation-20261205 before deletion. Private dirty worktrees remain untouched recovery material, not active canonical branches or release inputs.

## Release verification

Both repos contain byte-identical contracts, release modules (apart from their filenames), and release-verifier commands. Strict verification requires clean checkouts at matching immutable content tags; candidate mode cannot report releaseReady. Live mode reads actual service identities without mutation. Missing/different identities hold cross-host transfers while preserving catalog browsing, originals, partials and receipts. Each transfer request carries its release identity; the VM rejects a different identity. This is compatibility enforcement, not authentication.

Focused verification: 35 local Node tests, 36 Cloud Node tests, 34 Rust server Meta tests and 85 Rust publisher tests passed. Real loopback qualification passed 11 checks, including malformed/mismatched release denial, lost-ack resume, full decode/hash, one canonical receipt, raw-publication denial and completion replay. Local lint and both diff checks passed.

The combined UI regression run found stale tests: the DOM fixture lacked hasAttribute/load and ignored replaceChildren arguments; delivery fixtures omitted the now-required release ID; one assertion expected old validation copy. Corrected those fixtures while retaining all send/approval/recovery assertions, and added a wrong-release response regression. No production guard was weakened.

## Operational limits

This source checkpoint does not restart Mac or VM, enable Windows startup/transcription, qualify the remaining live providers, or finish Rust replacement. Exact live image/binary and paired release readback are required separately. Do not replay uncertain TikTok attempts. No real sends, private media, runtime receipts or credentials are included.
