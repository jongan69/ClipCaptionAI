# FireVault ingestion delivery plan

December 4, 2026. This is a staged implementation, not a claim that automatic grading or complete archive indexing is ready.

## Product acceptance

Connect a camera/card or upload a video; preserve a checksum-verified original; provide a playable preview; capture shoot context; find timecoded actions, dialogue and editor-confirmed appearances; create an editable select; export a reviewed result to the existing web/Files collection. No upload, analysis score or shortlist is publication approval.

1. Copy verification and exact deduplication: reuse the existing camera importer, receipts, storage reserve and original-preservation behavior.
2. Shoot context: batch-edit shoot name, location, optional recording timestamp with timezone, participant roster, verified camera profile and evidence. Source identity and optimistic revisions prevent stale edits and lost updates.
3. Viewing pipeline: probe original color metadata; require confirmation when ambiguous. Build low-resolution normalized previews from a versioned transform recipe. Match that recipe at original-quality export. Never infer S-Log3 or D-Log M from camera brand. Never apply a transform twice. Do not silently convert HDR or overwrite a source.
4. Discovery: reuse bounded frame extraction, local transcription and local visual suggestions. Keep coverage and failures visible. Editor-confirmed moment labels establish appearances; roster names and spoken mentions do not.
5. Story assembly: preserve source ranges, handles, transcripts, shot roles and recipe revisions when turning selected moments into an edit.
6. Review and delivery: reuse the current review queue, Files projection and approval/receipt controls. VM owns livestream capture/render/publishing; local host owns archival processing. Existing bulk-transfer safeguards remain in force.

## Implemented first stage

`/ingestion.html` and GET/POST `/api/ingestion` provide a paginated ingestion-context workspace. Search filenames, folders and current shoot records; select up to 24 local clips and save shared fields. The endpoint uses the existing Host/token/Origin protections. This remains a trusted-LAN service, not a new multi-tenant authentication system.

The Rust `firevault-ingestion` worker validates and persists version-1 records in the existing operator state directory (`ingestion.json`). A writer lock, atomic replacement and revision checks prevent silent overwrites. A leftover lock after process termination fails visibly and requires inspection before removal. The server resolves each selected asset and checks its current identity before saving. Later source changes mark context stale and exclude its labels from text matching.

Participant names are explicitly shoot context, not biometric identification or verified on-screen presence. Appearance evidence belongs in the existing timecoded moments system. Recording timestamps are optional and require an explicit UTC offset; blank is preferable to falsely assigning one timestamp to an entire batch.

Color status is deliberately limited to `profile-needed` or `profile-recorded-transform-not-applied`. Profile selection never changes playback or export yet. Frame sampling and transcription status describe available jobs; a completed sample does not mean full visual coverage.

## Next release gates

- Bind import sessions/receipts to shoot context automatically, preserving each recording timestamp and source provenance. Current screen is manual batch labeling, not automatic shoot detection.
- Retain complete ffprobe color/rotation/audio metadata. Validate technical transforms against known S-Log3, D-Log M, Rec.709, HLG and PQ fixtures before enabling any preset. Profiles unsupported by a verified transform must remain blocked.
- Add original/corrected comparison, preview recipe hashes, export parity and human visual checks under daylight, mixed light and nightclub LEDs. No creative grading claims from a technical pass alone.
- Add person-label review contact sheets, separately confirmed moments, shot-role suggestions and explicit semantic-index coverage.
- Add background priority/budget controls and a durable unified processing ledger. Do not duplicate the existing frame/index workers.
- Verify physical iPhone Files playback after the outstanding macOS external-volume privacy permission is fixed.

## Failure modes and rollout

Wrong person labels, camera-clock errors, guessed color profiles, disk loss, full storage, stale sources, concurrent edits and interrupted workers must remain visible and recoverable. Originals and previous metadata must never be deleted as a retry mechanism.

No catalog migration is required. Missing ingestion state means no labels yet; existing imports remain usable. Unsupported/corrupt state fails visibly. Rollback removes the new UI/API wiring and leaves the additive ingestion state intact for recovery.

Qualification: focused Rust validation/atomic-batch tests; Node persistence, source-change, corrupt-state and lock tests; loopback HTTP authorization and page checks; existing camera-import regression suite. No paid providers, cloud transfers or publishing needed. Live activation and physical-device proof must be reported separately.
