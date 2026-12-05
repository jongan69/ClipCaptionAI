# Source-bound grading packs

`bun run firevault:grade-pack -- --catalog FILE --evidence FILE --quality FILE --out NEW_DIRECTORY`

The pack contains a JSONL recipe for every catalog entry and two shared 33-point creative LUTs. Each recipe has ordered input-normalization, exposure/balance, creative-look and output stages. Camera/settings evidence is included only when the evidence identity matches the source. The new output directory protects previous packs from accidental replacement.

## Readiness contract

A recipe is a preview candidate only when current embedded SDR evidence and existing quality screening permit the conservative finishing plan. It never becomes an approved grade automatically. Missing/stale/failed evidence, offline sources, log profiles without registered qualification, Dolby Vision and uncertain lighting remain held. Explicit supported HLG/PQ metadata can specify the existing normalization candidate, but encoded HDR sample measurements are never used as SDR exposure measurements. Normalize and reassess those clips first.

Before using a saved recipe, resolve the source through the catalog and verify its revision. Recipes are snapshot plans, not executable permission to bypass the production finishing guards. Creative LUT hashes identify exact reusable bytes; a shared look does not imply identical exposure or white balance across clips. Originals and live rendering remain unchanged.

## Resolve boundary

JSON recipes are not native PowerGrades. Native export is recorded as `not-exported`. A Resolve workstation must implement the intended node graph, validate input/output color management and rendered appearance, export its native grade, and re-import it successfully before an artifact can be labeled a delivered PowerGrade. Do not substitute fabricated DRX XML or renamed JSON. Existing FFmpeg correction parameters must be translated and visually compared, not assumed numerically equivalent to Resolve controls.

## Validation and rollout

Tests cover verified SDR, unknown/stale/offline/failed sources, uncertain lighting, explicit HDR conversion, Dolby Vision holds, complete pack output and overwrite refusal. CLI help explicitly identifies the output type. No migrations or production-render changes are introduced. Delete an unused report to roll back; retain source evidence and original media.
