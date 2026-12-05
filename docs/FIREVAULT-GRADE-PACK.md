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

## LAN distribution

The installed kit lives in `FireVault/Review Library/05 Grading Tools` under the configured archive root. Existing SMB clients see it within the read-only FireVault share. The web page `/grading.html` links only three allowlisted download endpoints: `/grading/download`, `/grading/setup`, `/grading/manifest`. No arbitrary file-path query or directory listing is exposed; escaping symlinks are rejected. Archive contents are versioned with SHA-256 hashes. Native PowerGrade status is explicit in both the web page and `PowerGrades/STATUS.txt`.

The initial installed package is a snapshot, not automatically regenerated when indexing changes. Rebuild and verify a new version before replacing it; retain previous versions for reproducibility. Setup instructions are maintained in `docs/FIREVAULT-GRADING-SETUP.txt`. Windows/Mac Resolve installation and re-import qualification remain workstation checks, separate from download verification.

## Resolve handoff intake

`GET /api/grading/intake` returns the existing FireVault mutation token and a 256 MiB limit. Send a ZIP with `POST /api/grading/intake`, `Content-Type: application/zip`, a fixed Content-Length, and `X-FireVault-Token`. The grading page supplies a browser upload form with progress. Existing host/origin checks and mutation authorization apply.

Packages are stored under `FireVault/Grade Intake` with generated names and a SHA-256 receipt. They are not extracted, executed, exposed through the share, or automatically published. ZIP signature checking is only intake validation, not archive/content verification. Inspect archive paths and expansion sizes, verify the producer's file checksums and qualification manifest, then promote a versioned package explicitly. Preserve the previous shared kit until that review passes. A reported successful remote Resolve test is not proof the host has received its artifacts.

## Native Resolve collection and qualification

Use `bun run firevault:resolve-collect -- --source DIRECTORY --dry-run` to verify the full producer SHA256SUMS inventory, safe relative paths, native export companions and LUT dependencies. Then collect with `--out NEW_DIRECTORY`. Existing destinations are refused. Copy hashes are rechecked before a separate HOST-RECEIPT.json is written. A receipt proves byte collection, not independent Resolve qualification. Preserve the pristine intake directory for repeat verification; the published copy includes the additional host receipt.

The native kit is separate from the original recipe snapshot: `/grading/resolve` downloads `FireVault-Resolve-v1.zip`; `/grading/resolve-receipt` exposes the host receipt; `/grading/resolve-preview` serves the producer comparison. `/grading/workflow` and `/grading/review-template` provide the Windows editing workflow and explicit per-shot feedback record. Native qualification does not rewrite historical recipe holds or approve every source. See FIREVAULT-GRADING-WORKFLOW.md for release gates and expansion priorities.
