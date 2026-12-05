# Managed review library and Files access

## Acceptance
Completed local edits, current review candidates, shortlisted material and episode cuts appear in a curated read-only directory and matching web view. Pending renders, rejected/stale decisions, private archives and temporary files do not enter it. Preserve master bytes. Same-volume hard links avoid copying large media; remote-only assets stay in the web catalog until the existing transfer gate permits an archive copy. Files access never bypasses that gate.

## Design
A Rust projection worker receives resolved catalog records from the existing host, validates mount/path/file identities, creates owned hard links, and reconciles only its own previous outputs. Never delete an unmanaged file or the last remaining link to media. Removed-from-view last copies go into an unshared recovery directory. The host serializes refreshes and exposes status and browse data, including explicit skipped/blocked counts.

Groups: Review needed; Shortlisted edits; Episode cuts; Selected sources. Shortlist does not mean publication approval. Story development remains a separate layer: episode/location, scene/moment, narrative role (setup/action/reaction/payoff/context/transition), transcript/time range and human notes. Do not invent scene semantics or identify faces automatically. Search retains all original alternatives.

## Managed setup
Produce a reviewable, idempotent macOS SMB plan and narrow administrator-run configuration helper. Only the curated projection is shared, read-only, guest disabled, encrypted SMB requested. Preserve unrelated share configuration; flag existing guest/public shares before starting a previously stopped service. Sharing-only account creation and password entry remain local OS steps. No root HTTP endpoint or secrets in config. Bonjour/local hostname is optional explicit configuration, not silently changed. Add approved hostname to the app Host allowlist.

## Failure/rollout checks
Unplugged/wrong volume, source revision changes, cross-volume assets, symlink escapes, incomplete renders, conflicting outputs and revoked decisions fail visibly. Build Rust serially; focused local regression tests were resumed by the owner on December 4, 2026. Temporary fixtures must prove link creation, repeated refresh, exclusion and original preservation. Qualify a loopback candidate before restarting the LAN host. Physical iPhone login/playback remains a separate acceptance lane requiring the sharing account and OS authorization.
