# Automatic finishing for local review edits

New local FireVault generations run technical finishing before becoming ready for human review. Originals are never transformed. Existing generated files are not retroactively changed. VM stream renders retain their separate existing pipeline.

## Acceptance and safeguards

- Preserve source identity, duration, audio and review geometry. Recheck source freshness before accepting the output.
- Render up to 1920 pixels per side without upscaling the source, at CRF 20. Finishing candidates use CRF 18 and one FFmpeg thread.
- Apply a current accepted Rec.709 correction recipe. Otherwise only explicit, current embedded Rec.709 profile evidence permits a small automatic gamma adjustment. BT.709 signal tags alone are insufficient.
- Preserve deliberate low light and highlights. Unknown, stale, log or conflicting profiles remain visibly marked for profile/normalization review. Explicit supported HLG/PQ inputs are normalized before SDR encoding; Dolby Vision remains blocked. No camera-brand guesses or unverified LUTs.
- Measure motion across the selected clip at 15 fps, bounded to 120 seconds and a 640-pixel analysis image. Attempt stabilization only for modest, reliable motion. Do not stabilize stream overlays. Limit crop to 4% per edge.
- Keep a stabilization candidate only if measured jitter improves by at least 20%, with no sampled border/highlight regression. Reject uncertain measurements, large rotations and excessive corrections. A rejected candidate leaves the derivative intact and asks for motion review.
- Check seven color/edge samples, fully decode the finished output, and verify geometry/duration. These are technical checks, not full visual or creative approval.
- Persist the finishing report with the generation. Expose it in `/api/generations`, `/api/assets/:id`, library cards and `/api/status`. Progress identifies each stage; unknown progress stays indeterminate.

## Rollout and failure behavior

No schema migration is required; older generation records remain readable. One generation runs at a time and observes existing worker/capacity guards. Temporary candidates live beside the derivative and are removed when the attempt finishes. Failed renders remain unavailable through the generated-media resolver. A process crash may leave a private temporary directory; interrupted generations are marked failed on restart, never auto-published.

Focused checks: `node --test --test-concurrency=1 tests/firevault-finishing.test.mjs tests/firevault.test.mjs tests/firevault-quality.test.mjs`. Roll back by reverting the finishing wiring and restarting FireVault after active imports/renders drain; source footage and existing generations remain intact.

## Remaining work

Qualification of actual camera-specific LUTs and Dolby Vision, shot-level matching, distortion-aware stabilization assessment, and wiring the same contract into every VM render path are separate qualification lanes. Current automated balancing does not replace a creative grade or guarantee every source is recoverable. Human review remains required; this report never grants publication approval.

## Color-managed intake update

An explicitly tagged HLG/PQ source with supported primaries, matrix and range now uses a linear-light Hable SDR transform **before** the first 8-bit review encode. Missing metadata and Dolby Vision remain blocked; the transform never guesses a camera profile. The qualified local executable is `/opt/homebrew/opt/ffmpeg-full/bin/ffmpeg` (override `FIREVAULT_COLOR_FFMPEG`). Normalization provenance is stored with each generation and final Rec.709 tags are checked. Tests exercise a real 10-bit HLG input and preserve source bytes.

Camera log requires an operator-verified input gamma/gamut and matching 3D LUT. Register a reviewed source-specific transform with `bun run firevault:transform -- --help`. The CLI requires current asset identity, profile, gamut, LUT and review notes plus `--confirm-profile`. It validates the cube, stores a content hash, preserves prior registry revisions, and rejects stale sources, mismatched profile evidence and modified LUTs. This is not automatic profile recognition or approval of an arbitrary downloaded LUT. Originals and existing derivatives stay unchanged.
