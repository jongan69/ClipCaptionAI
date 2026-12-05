# Per-clip LUT readiness

Run `bun run firevault:lut-audit -- --catalog FILE --evidence FILE --quality FILE --out NEW_DIRECTORY` to account for every entry in a catalog snapshot. This is a read-only audit; no LUTs are applied, no originals renamed, and no automatic approvals granted.

Each JSONL record includes source identity, original relative path, actual file size/mtime freshness, saved camera/profile/settings evidence, normalization requirement, existing sampled color measurements and failures. The summary counts every catalog entry exactly once. Missing files, changed sources and paths escaping the mounted root cannot become creative-look candidates. Existing output directories are rejected to preserve earlier reports.

Explicit current embedded Rec.709 evidence permits a creative-look candidate. Log requires a verified gamma/gamut input transform; HLG/PQ requires normalization; Dolby Vision has a separate review gate. Unverified profiles stay unverified. SDR signal tags alone do not prove recording gamma. The same creative look can be reused after correct normalization; creating separate camera-labelled copies does not constitute calibration.

## Coverage limits and next steps

The catalog snapshot can omit disconnected-volume cached entries and newly arriving media. Consult live `/api/quality` counts alongside the audit; reports do not claim coverage of files outside their snapshot. Existing automatic quality screening continues serially for available local sources under CPU, swap and active-media safeguards. Its three samples per clip are screening, not complete shot-level visual approval. Failures remain visible and receive bounded retries.

For each camera/profile group, review representative daylight, mixed-light and night scenes. Correct white balance/exposure before the creative LUT; compare skin, LEDs, skies and highlight rolloff. Unknown recording settings cannot be recovered conclusively from appearance. Preserve a correction queue for missing metadata instead of guessing.

Tests cover known SDR, HDR, log, unknown, stale evidence, missing files, complete accounting, original preservation and output-overwrite refusal. Rollback removes only an unused report or reverts the CLI; there is no media migration. Updating live evidence requires a separate verified import and recoverable prior snapshot.
