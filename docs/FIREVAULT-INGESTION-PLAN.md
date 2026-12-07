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

## Sony Creators’ Cloud pilot (opt-in; not enabled)

Use Sony’s [external transfer settings](https://helpguide.sony.net/di-app/ccw/v1/en/contents/CCW_external_cloud_service.html)
to point camera movies to an empty private Google Drive folder. Do not mirror all
of My Drive; use only the dedicated folder with [Drive for desktop](https://support.google.com/drive/answer/2375012)
or another approved read-only Drive-to-local bridge. The FireVault intake does
not handle Sony or Google credentials. The cloud transfer and source authorization
are distinct from FireVault's local intake.

Use an existing canonical folder path for each input. From the archive host:

```sh
bun run firevault:sony-intake --inbox "$SONY_INBOX" --imports "$ARCHIVE_IMPORTS"
bun run firevault:sony-intake --inbox "$SONY_INBOX" --imports "$ARCHIVE_IMPORTS" \
  --status "$FIREVAULT_ORIGIN" --file C0001.MP4 --expect-sha256 "$SD_SHA256" --apply
```

`SONY_INBOX` is the one synced intake folder, `ARCHIVE_IMPORTS` is the verified
mounted HDD's existing `FireVault/Imports`, and `FIREVAULT_ORIGIN` is its trusted
LAN service origin. Confirm the HDD volume identity before applying. The command
copies at most one settled clip, holds when camera import or known transfers are
busy, keeps a 10 GiB reserve, verifies SHA-256 before exposing media, and never
edits folders on Drive. It preserves an unambiguously matching XML sidecar
verbatim when present; the name match is a candidate association, not evidence
of captured picture profile or metadata indexing. If the sidecar arrives later
or differs, hold the receipt for review instead of overwriting it. Confirm the
clip and searchable metadata in the actual catalog before enabling recurring work.

After this one-clip physical proof, an opt-in host job can run with `--next` in
place of `--file` and `--expect-sha256`; each invocation handles no more than
one clip from the bounded 100-video inbox. Repeated ticks skip unchanged accepted
source and archive fingerprints. Matching camera-receipt copies are reused only
after checking their current bytes. This is not a scan of the entire archive:
files that have no usable camera receipt can still have duplicates elsewhere.
Do not turn it on while the archive's live workload requires zero competition.
Backup HDD is authoritative; Drive is transport. There is no source deletion
or automatic backlog import. Following an interrupted process, leave the original
and any hidden stage alone until the operator confirms the transfer is stopped.

## Apple Photos and Google Photos selected-export pilot

For Apple Photos on the Mac, select one regular photo and one movie and use
**File → Export → Export Unmodified Original** into an otherwise empty local
folder. Include IPTC as XMP if available. Do not point ingestion at the Photos
Library bundle or enable a full iCloud download. For Google Photos, download
only explicitly selected items into a separate local folder. If a download is
not verifiably the camera original, treat its digest as proof of the downloaded
bytes, not source-camera quality.

Use the same import command as above with `--source apple-photos` or
`--source google-photos-export`. It accepts single MOV/MP4/M4V and
JPEG/PNG/HEIC/HEIF files and preserves an unambiguous same-name XMP when
available. A matching still/movie pair is held for companion review rather
than splitting a Live Photo. Google Takeout JSON and a native picker are not
handled by this pilot. Keep originals where they are until verified. No source
deletions, credentials, or cloud permissions are handled by the importer.

Still-image listing is verified through an isolated in-memory catalog option.
It is not enabled for the live catalog, previews, or processing workers;
their existing video-only behavior is unchanged. The Google Photos Picker
handoff and native Apple Photos picker remain separate steps in issue #63.
