# Packaging evidence and frame retrieval

## Acceptance
- Resolve a catalog asset and bind frame outputs to its unchanged source identity and content SHA-256. Keep release/video linkage evidence separate from file identity.
- Extract chronological and dense samples on the library host; serve deterministic stills and 320x180 previews, exact presentation timestamps and human notes. No master transfer or identity recognition.
- Preserve public controls separately from historical test variants. Store exact titles, slot order, dates, watch-time shares, Studio verdict and source evidence; unknown is not zero. Video-level metrics never become variant metrics.
- Provide a phone-size comparison and machine-readable export, with a low-view review queue and explicit active-test/impression unknowns.
- Texas State pilot: verify master linkage, inspect source frames manually, deliver 6–10 two-host finalists across >=3 moments when supported by footage; keep title fixed and label the challenger as an image-concept test.

## Boundaries and failure modes
No paid providers, channel mutations, test mutations, face recognition, source edits or master downloads. Preserve transfer hold. Stale source revisions, disconnected drives, insufficient space, invalid paths/times, extraction failures and missing evidence fail visibly. Historical images and winners cannot be inferred from public controls. Studio sign-in or unrecoverable evidence remains an explicit evidence blocker, never invented data.

## Implementation and rollout
1. Add a Rust/FFmpeg still worker, with the current Node catalog/HTTP host as a compatibility adapter. Bounded serial jobs, versioned cache and read-only artifact routes.
2. Add a local evidence import/validation path and read-only comparison/export. Preserve source artifacts with hashes; add no YouTube write API.
3. Populate five pilot records from available read-only sources. Use manual Studio export/import where account evidence cannot be accessed.
4. Build the Texas State handoff from actual extracted frames and public/control evidence, with separate unresolved evidence lanes.

## Validation and migration
No existing catalog/schema rewrite. New derived artifacts and evidence records live outside source masters. Automated project tests remain paused; use focused syntax/build and manual loopback checks, including stale revision, path containment, missing evidence, output retrieval and a synthetic media fixture. Preserve current service until candidate checks pass. Rollback removes the new route wiring and restores the prior launch artifact; original media remains untouched.
