# Footage quality screening and correction review

December 4, 2026. Original media is never rewritten by this workflow.

## Operator workflow

Open `/quality.html`. Search by filename, folder or flag. The header separates analyzed, failed, offline and accepted-recipe counts. Screening completion is not color approval. Each available catalog asset is queued locally, newest first; there are no VM downloads or paid calls.

Open a screened clip, watch its source video, and compare the sampled frames. Flags identify large dark/bright image regions, which may be intentional. The measurements are approximate decoded RGB luma statistics, not camera sensor clipping, calibrated waveform scopes, scene recognition or a whole-clip inspection.

For source footage independently verified as SDR Rec.709, compare reversible brightness, contrast, saturation and gamma adjustments. Save a draft, needs-work decision or accepted recipe with notes describing the visual check. The source and existing exports remain unchanged. The current UI requires comparing the current controls before accepting. Input-profile uncertainty must not be resolved by guessing from camera brand or generic BT.709 tags. HLG/PQ-tagged media is blocked from SDR correction until a validated normalization pipeline exists.

## Evidence and learning

Every saved correction is tied to a source identity and revision. Earlier records remain in history. Stale source identities cannot receive new corrections; simultaneous editor updates cannot silently overwrite one another. This supplies paired original/adjusted recipes and human feedback for future preset evaluation. It is not model training, automatic preset application, person recognition or publication approval.

A future suggestion system must use separate validation footage and report accept/reject rates by verified input profile and lighting conditions. It must never learn that dark clubs should always be brightened or that colored LEDs should always be neutralized. Start by suggesting a reviewed recipe for explicit confirmation, not silently applying it across a shoot.

## Execution and recovery

The existing local host runs one quality job at a time, coordinated with rendering, previews, transcription and visual indexing. It pauses above load 8 or swap 5 GiB. Operator policy is `quality-policy.json` in the FireVault state directory; `enabled:false` pauses new analysis. Analysis state and revision history live in `quality.json`. Failed sources retry at most three times with a 24-hour delay; errors remain visible. Disconnected media remains unprocessed until it returns. No guaranteed finish time exists for a multi-terabyte library on this host.

Rust `firevault-quality` probes video metadata and samples requested positions at approximately 10%, 50% and 90%, keeping a one-second tail margin for low-frame-rate clips. Very short clips can yield repeated samples. Exact decoded frame timestamps are not established; this output is quality screening, not frame-accurate editorial provenance.

Generated comparison JPEGs are bounded by the existing cache-pruning mechanism (512 MiB target), with a 10 GiB archive reserve. The quality page re-creates missing cached previews. Original checksums, import receipts and full-resolution source files are outside cache deletion authority.

HTTP uses the existing trusted-LAN Host/token/Origin controls: GET `/api/quality`, POST `/api/quality/preview`, POST `/api/quality/review`. The UI is the reference payload producer. A saved recipe does not yet affect generation exports. Keep this limitation visible until preview/export parity tests and camera-specific transforms pass.

## Remaining quality gates

- Validated S-Log3/S-Gamut3.Cine and D-Log M transforms, explicit HDR display/export strategy, input-range handling and preview/export parity.
- Calibrated white balance, waveform/vectorscope support and scene-level correction changes.
- Physical-phone review of actual daylight, mixed-light and club footage.
- Representative human correction dataset and measured suggestion quality.
- Full archive completion and resolution of failed/offline sources; do not equate scheduling with completion.

### Recording-profile evidence

The ingestion review supports separate declarations for Sony S-Log2 / S-Gamut,
S-Log3 / S-Gamut3, S-Log3 / S-Gamut3.Cine, Cine3 and S-Cinetone; DJI D-Log,
D-Log M and D-Log2; and Rec.709, HLG and PQ. These are metadata declarations,
not implemented transforms. Cine3 requires separate gamut evidence in the notes.
Do not substitute D-Log M for D-Log2 or infer a profile from camera brand.

Inspect embedded camera gamma fields and matching original Sony XML sidecars.
Generic BT.709 stream tags alone do not establish a Rec.709 camera recording:
a log recording can also carry those tags. Preserve the exact field, source path,
sidecar digest and source size/mtime with the finding. A matching sidecar basename
is supporting evidence, not independent proof that it belongs to unchanged media.
Conflicting evidence and missing metadata must remain review tasks. Catalog copies
are separate records; their counts do not represent unique recordings.

### Source-specific evidence and safe corrections

`source-evidence.json` in FireVault state holds version 1, an `assets` map keyed by
catalog asset ID, and an optional audit summary. Each entry is bound to the existing
review identity. Machine evidence is separate from owner-entered ingestion records;
stale entries are visible but excluded from search/filter matches. Invalid evidence
storage fails visibly rather than silently allowing corrections.

The ingestion API accepts `source` for an exact source-evidence filter in addition
to `q` and `offset`. Its cards show camera/source evidence, reported recording gamma,
encoded transfer, Dolby Vision metadata and a handling recommendation. A folder
hint remains explicitly labeled as a hint. Generic BT.709 tags never establish a
camera recording profile. Sony XML evidence remains unverified until its association
with the original media is reviewed. No face recognition or person inference is used.

Action 6 with no explicit gamma stays unverified; D-Log, D-Log M and D-Log2 remain
separate. iPhone HLG/PQ and Dolby Vision require validated HDR delivery/SDR conversion.
SDR stream encoding is not camera log and must not receive a camera LUT. Unknown
stream range/profile requires review. Log, HDR, Dolby Vision, contradictory evidence,
failed probes and stale evidence block the SDR-balancing path; source viewing remains
available. These controls do not implement normalization, automatically grade media,
change existing exports or count a sampled preview as a full visual review.

Focused checks: `node --test --test-concurrency=1 tests/firevault-source-profile.test.mjs
 tests/firevault-ingestion.test.mjs tests/firevault-quality.test.mjs` (one command).
The December 4 metadata audit covers the connected Backup HDD catalog only; offline
cards and VM-only recordings require separate source-side audits. Counts include copies.

Regenerate a snapshot with the versioned, local-only command:

```sh
bun run firevault:source-evidence -- --catalog /path/to/catalog.json --audit /path/to/records.jsonl --out /path/to/source-evidence.json --json
```

Audit rows carry `id`, `identity: {bytes, mtimeNs}`, allowlisted format `tags`,
video stream color fields in `video`, and optional parsed sidecar `evidence`.
The command validates source containment and size/mtime freshness, preserves owner
metadata, refuses media/input/non-snapshot output collisions, and atomically writes
an evidence snapshot with input-document hashes. These hashes prove which audit was
used, not media-content identity. The command consumes an audit; it does not perform
probing or promise automatic discovery of future files. New unaudited footage stays
pending. Non-Rec.709 transfer tags also require normalization before SDR balancing.
