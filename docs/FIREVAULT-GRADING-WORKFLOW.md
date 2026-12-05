# FireVault grading library workflow

## Release acceptance

A downloadable release must contain original native DRX exports and companion stills, exact LUT dependencies, producer evidence, verified file hashes, installation instructions, and explicit qualification boundaries. Previous releases and source originals remain unchanged. A Windows-only qualification must never become cross-machine qualification merely because the host downloads it.

Failure cases: stale source revision, unknown input gamma/gamut, missing LUT, duplicate transform, wrong timeline space, absent companion still, changed package hash, render mismatch, or unreviewed lighting. Hold the affected application; do not silently substitute another transform or mark the clip approved.

## Responsibilities

- FireVault Mac: catalog source evidence, curate test sets, collect read-only Windows exports, verify checksums, publish versioned packages, and retain review records.
- Windows Resolve: edit and match shots, build native node graphs, render original/normalized/graded comparisons, export complete native packages, and report actual results.
- Second Mac Resolve: independently import, resolve dependencies, save/reopen, and render before cross-machine qualification.

No schema migration or automatic production grade assignment is required. Package releases are additive. Roll back by using the previous version. Do not overwrite old LUT names with changed bytes.

## Windows start sequence

1. Download the native Resolve package from FireVault's grading page to a local folder. Keep its original directory structure and verify SHA256SUMS.txt before installation.
2. Read the native package README and manifest. Install its LUTs/FireVault-v1 folder using Resolve's Open LUT Folder control; refresh the LUT list. Preserve the exact relative LUT paths referenced by the DRX exports.
3. In a disposable project, reproduce the producer's settings: DaVinci YRGB unmanaged, Rec.709 Gamma 2.4 timeline/output, normalized SDR Rec.709 input. Import each Gallery still with its companion DRX available. Do not blindly apply this graph inside an ACES or DaVinci Wide Gamut timeline.
4. Verify the four editable nodes and LUT dependency. Save, close, reopen, and render a short test. Record the actual workstation and Resolve version.
5. Start edits with source revisions whose SDR profile is verified. Natural Daylight was tested on daylight/vehicle interior and warm indoor crowd; Punchy Nightlife on a low-key street exterior. Neither qualification covers every shot in those categories.
6. Balance exposure and white balance for each shot in node 02; keep reusable graphs neutral. Match adjacent shots before adding more contrast or saturation. Inspect skin, clipped channels, noise, shadow detail, and intentional darkness on scopes and playback.
7. Render review outputs to a new local edit folder, preserving source originals. Record asset IDs, revisions, grade version, timeline/output space, and shot adjustments using the review-record template. Return exported handoffs through the shared Windows SFTP folder or FireVault's grading intake.

A LUT cannot encode stabilization, denoising, tracking or masks. Those require separately documented editable processing and may depend on Studio features. LUTs cannot recover clipped data. A creative look is not an input transform.

## Growth queue

Work one representative set at a time. For each set use multiple sources, skin when present, bright and dark detail, mixed light, and transitions. Compare beginning/middle/end and lighting changes, not just one attractive frame.

| Priority | Family | Prerequisite | First proof |
| --- | --- | --- | --- |
| 1 | Existing daylight/nightlife | Exact v1 dependencies | Independent Mac import and render |
| 2 | Saturated club lighting | Verified SDR source revisions | Skin, LEDs, clipped channels, motion across multiple shots |
| 3 | Sony daylight and interiors | Exact embedded/sidecar gamma and gamut, not camera-name inference | Qualified normalization, then creative look comparison |
| 4 | DJI daylight and nightlife | Exact profile evidence; distinguish D-Log variants | Qualified normalization and exposure handling |
| 5 | iPhone/HDR | Verified transfer, primaries, range and Dolby metadata | Separate HDR-to-SDR qualification |
| 6 | Stream and mixed-camera matching | Source encode and color evidence | Match adjacent cameras without double conversion |

Start with one approved base look per family. Add restrained/strong variants only when reviewers demonstrate a repeatable need. Export a LUT only for compatible color operations; native PowerGrades remain the editable reference.

## Feedback contract

Use review-record-template.json per shot or contiguous lighting segment. Human reviewer approval is required. Each correction retains the source revision and previous grade version. Acceptable issue tags include wrong-profile, too-warm, too-cool, skin-saturation, crushed-shadows, clipped-highlights, noisy-shadows, shot-mismatch, and missing-LUT. A correction to one shot does not globally approve a camera family.

Group repeated issues by verified input profile, lighting, and grade version. Revise a candidate, rerender the representative set, and publish a new version only after review. Engagement can be attached as observational evidence, but a video's performance does not establish a causal benefit from its grade.

## Release evidence

Keep producer manifest/status snapshots unchanged. Add a separate host collection receipt. Use distinct states: received-checksums-verified, workstation-qualified, cross-machine-qualified, and shot-approved. Record blockers explicitly and leave unavailable settings unknown. Never convert all catalog entries to approved based on a three-source test.

The grading page also exposes qualification-queue.json: a dated metadata-based shortlist grouped by camera/profile, with folder diversity, source revisions and direct media URLs. It is not a visual ranking or a running job. Windows should preview candidates and choose a representative set before downloading full-resolution media. The per-shot JSON review template is a manual handoff contract; automatic feedback ingestion or model retraining is not yet implemented.
