# Footage evidence and engagement

## Acceptance and boundaries

Every connected catalog asset needs a freshness-bound audit record, including explicit missing fields and failures. Camera, lens, focal length, aperture, shutter, ISO, exposure index, white balance, recording gamma, gamut, and encoded transfer are separate facts. A camera model does not establish a profile; a lens description does not establish shooting aperture. File-level tags do not prove constant settings throughout a recording. Keep original field names, values, provenance, and conflicts. Never use image appearance to certify a technical profile.

Originals stay in place. Separate sources through catalog filters and evidence exports, not destructive folder moves. Keep manual declarations separate from extracted evidence. No original color changes, provider sends, or bulk network transfers are part of this audit.

## Implemented extraction

`bun scripts/firevault-acquisition-audit.mjs --catalog FILE --audit PROFILE_JSONL --out DIRECTORY`

The serial resumable scanner refreshes format metadata using ffprobe. It preserves prior sidecar/profile evidence, excludes serial/location/owner tags, checks source freshness before and after extraction, and records errors. Checkpoints are appended to records.jsonl; successful unchanged files are skipped on resume. A malformed checkpoint fails visibly rather than dropping evidence. Exit code 2 means some files need recovery.

Publish after reviewing completion:

`bun run firevault:source-evidence -- --catalog FILE --audit DIRECTORY/records.jsonl --out STATE/source-evidence.json --json`

The publisher independently validates current source size/mtime and marks stale evidence. The ingestion API and search expose acquisition fields; the ingestion page displays recorded and missing settings. Existing owner records are untouched. The publisher can be rerun on a later completed scan without schema migration. Roll back by restoring the preceding source-evidence snapshot; originals are never altered.

## Remaining extraction work

ffprobe is not a complete proprietary camera metadata decoder. Sony timed acquisition metadata, DJI per-frame telemetry and sidecars may require dedicated parsers. Exact absence from this scanner is not evidence the camera never recorded a field. Sidecar association requires more than a reusable filename: compare import provenance, recording time, duration and UMID where available. Record field-level evidence and confidence; do not silently promote sidecar candidates to embedded facts.

Offline footage and VM-only files require their own catalog audits. A complete connected-drive pass is not a complete multi-device archive pass. New ingestion needs a bounded queued audit with retries and stale-source invalidation; this batch scanner is not yet that scheduler.

## Release-to-source linkage

1. Preserve a release record with YouTube video ID, master asset ID/hash, revision, runtime, frame rate, and dated publication evidence.
2. Import the matching timeline/EDL/FCPXML/OTIO snapshot. Store timeline in/out, source in/out, tracks, retimes, nesting, grading version, and audio independently.
3. Resolve source paths using verified relocation manifests or asset hashes. Filename-only matches remain candidates. Flattened edited masters need their own nested source lineage before attributing them to a camera.
4. Mark unmapped intervals and unverified release versions explicitly. Do not substitute folder membership or an upload-in-progress receipt for confirmed release lineage.

## Engagement evidence

Keep dated official YouTube Analytics exports beside imported rows, with video ID, reporting window, traffic source, metric units and granularity. Preserve unavailable values as missing, not zero. Separate video-level views/watch time/average percentage viewed from timecoded retention and packaging-variant watch-time share. Historical exports are historical snapshots, not current performance.

Only join retention bins to verified released timeline ranges. Mixed-camera intervals stay mixed, with duration weights; overlapping tracks and transitions must not double-count screen time. Camera settings on original footage are distinct from the grade and export that viewers saw.

First report descriptive associations and coverage: footage duration per camera/profile, retention around those intervals, sample count, unknown share, scene type, and episode. Account for topic, story, pacing, faces/actions, title/thumbnail, publication age, traffic mix and editing. Views alone cannot establish that a lens or profile caused better engagement. Controlled comparisons or repeated matched examples are needed for stronger claims.

## Validation and completion gates

Focused classifier tests cover missing, conflicting and literal settings; CLI tests cover resumability and changed-source recovery. Keep current log/HDR guards. Verify source filters/search and settings display through the local API before rollout. Heavy rendering is unnecessary.

Outstanding product gates: proprietary/timed metadata coverage, new-ingest scheduling, owner correction controls for each acquisition field, verified timeline import, official analytics import, and an evidence-backed comparison view. Do not describe these as implemented based on this extraction checkpoint.

## Catalog reconciliation

`bun scripts/firevault-evidence-accounting.mjs --state STATE_DIRECTORY --vm-audit VM_INVENTORY_JSON --out REPORT.json --json`

The read-only report assigns every saved local catalog entry a disposition: audited, audit-error, source-changed, pending-audit, offline-cached, or archive-excluded. It lists every cloud entry, incorporates a dated VM source inventory when supplied, and surfaces remote IDs absent from the cached catalog. It does not equate accounting completion with technical identification. Offline and excluded sources remain explicitly outside the inspected-media scope. Report generation never changes availability flags, deletes media, or asserts that a missing source was published.

A separate filesystem walk checks configured media folders for unsupported formats and uncataloged files. Symlinks resolving to cataloged files are aliases, not additional footage or deletion candidates. Preserve the coverage record and the error list beside the report. Verify current snapshots before claiming zero pending entries.

Use `--supplement FILE` to include a separately validated source-evidence snapshot for another catalog, such as Mac outputs. A supplement cannot replace evidence for an existing asset ID. Global accounting stays incomplete when the VM inventory is missing or its IDs do not match the current cloud snapshot. New arrivals therefore remain visible instead of being silently omitted.
