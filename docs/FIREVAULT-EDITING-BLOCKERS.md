# Editing reliability: blockers and delivery plan

December 3, 2026. Planning checkpoint following the FYJUDE/Fynite request.
Status: documented and source-checked where noted; fixes below are not deployed.
This extends the existing library design and two-machine roadmap rather than
creating a separate implementation program. No footage deletion is authorized
by a missing search result, suggested duplicate or low editorial score.

## What failed and what it means

| ID | Observed limitation | Evidence and consequence | Priority / owner |
| --- | --- | --- | --- |
| DISC-01 | People, shoot and event retrieval | Searches for Jude and Utah returned zero local matches during the creative task. `lib-firevault-catalog.mjs` searches relative paths plus volume label. This does not establish that the footage is absent. | P0 / Mac |
| DISC-02 | No visible semantic-index coverage | MCP advertises filename/folder search. There was no usable timestamped content search for this request. Editors cannot distinguish absent footage from unlabelled or unanalyzed footage. | P0 / Mac |
| REF-01 | Reference analysis unavailable | Twenty post metadata records were retrieved; video analysis failed for insufficient connector credits. Browser playback stopped at age/login. Captions and engagement do not establish visual style, song identity or pacing. | P0 / Mac tooling |
| EDIT-01 | No executable Jude select list | No owner-identified asset IDs and source time ranges were established. Recipes were saved as proposals, not renderable plans. | P0 / Mac, editorial owner |
| MUSIC-01 | Music fit and permission unresolved | Reference audio was not heard. KETTAMA hashtags establish a research lead, not a song or permission to use it. | P1 / Mac, editorial owner |
| FLOW-01 | Discovery-to-editor provenance incomplete | Editor handoff documents source IDs/time ranges in notes pending structured external-edit lineage. This risks disconnected exports and repeated versions. Recheck current runtime before implementation. | P1 / Mac + VM |
| LEARN-01 | Performance evidence incomplete | Retrieved views/shares/saves lack retention, conversion and age-matched controls. Existing learning work must be reused, not replaced. | P1 / VM metrics, Mac presentation |
| OPS-01 | Resource and transfer constraints | 8 GB Mac and multi-terabyte archive require bounded processing. Bulk VM transfers remain held while streams may be active; quiet network conditions are unverified. | Continuous / Mac + VM |

The official event site was successfully viewed, confirming January 15, 2027,
Tampa and the event branding. Website access itself is not an unresolved blocker.
The failed web-search transport is a tooling failure, not evidence a site is down.
The existing recipe brief is at the archive's
`Roadrunner Clipping Work/review/Fynite Jude 2026-12-03/EDIT-RECIPES.md`.

## Delivery order

### 1. Make existing footage findable without waiting for AI

Implement an additive Rust annotation store behind the shared catalog contract.
Preserve existing asset IDs, files, paths and import receipts. Records include:

- Person/team IDs and aliases, event/shoot IDs, location and capture date with
  provenance; do not conflate an event venue with an asset's recording location.
- Asset-level and moment-level annotations with source in/out times.
- Evidence origin, author, revision, confirmation state and correction history.
- Separate confirmed subject presence from mentions in speech or captions.

Seed a proposed entity for Jude with aliases `Jude`, `FYJUDE`, `fy.jude`, based on
the owner's account attribution. His temporary RoadRunners membership is an
owner-supplied relationship, not proof he appears in every RoadRunners video.
Utah shoot, past Fynite event and upcoming Tampa event stay separate entities.
Do not auto-attach any of them to unidentified assets.

Provide batch annotation from an import session and a lightweight contact-sheet
review. An editor can label a shoot once, narrow its clips, and confirm people
at individual asset/moment level. Do not require renaming camera originals.
Do not introduce automatic face identification as a dependency.

Acceptance: owner labels a known camera clip and range; Jude and FYJUDE queries
return it with the correct range. A Utah filter finds only confirmed shoot
members. Labels survive rescans, restarts and drive disconnection. Two editors
cannot silently overwrite each other. Existing unlabeled assets remain visible.

### 2. Make search honest and consistent across UI and MCP

Expose the same typed filters and explanation fields through both interfaces:
person, event/shoot, media role, source, capture date, availability and review
state. Keep keyword compatibility. Separate indexed assets from matching moments.
Show why a result matched: confirmed tag, path, transcript or suggested scene.

Return index coverage and freshness: eligible, complete, pending, failed and
offline counts per source and index type. A zero-result response says which
fields were searched and offers unlabelled imports or a broader scope. It must
never say the person is absent from the archive based on filename search.

Acceptance: identical filters produce identical IDs in UI/MCP; unavailable
sources stay discoverable with explicit playback limitations; pending analysis
does not look like an empty archive. Search works before full indexing finishes.

### 3. Add bounded content indexing and timestamped selects

After annotation/search contracts are stable, add local transcription, scene
boundaries, low-resolution thumbnails and optional visual descriptions. Start
with the nominated Utah/recent imports, not the entire archive. Use existing
hashes and transcripts where valid; avoid reprocessing byte-identical sources.
Transcripts can find a spoken name but cannot confirm that person's presence.
Machine suggestions remain distinguishable from confirmed annotations.

One resource-limited worker on this Mac; checkpoint every asset, pause on mount
loss or storage pressure, and expose retry/failure progress. Cache by content
identity plus model/config version. Restrict model/network access to authorized
media; metadata remains untrusted. VM-produced transcripts/scene metadata should
be consumed through the shared contract rather than recomputed locally.

Acceptance: find a verified spoken phrase at the correct timestamp; interrupted
indexing resumes without duplicate jobs; changed media invalidates stale index
entries; an offline drive does not stall browsing. Measure recall on an
owner-labeled fixture set, including silent footage, repeated names and negatives.
Set performance targets from the measured baseline rather than inventing them.

### 4. Give reference research a recoverable workflow

Before analysis, check provider capability, authentication and available quota.
Cache authorized reference metadata and completed analyses by canonical post ID.
Never spend limited credits repeatedly on a known unavailable operation.
Distinguish metadata-only, watched/listened, partially analyzed and failed.

Support owner-supplied video exports or authorized local references as a fallback
when platform access is blocked. Store timestamped observation notes separately
from proposed creative treatments. Record sound identity only when verified.
An access challenge requires the normal user login/age flow; do not invent age
data or bypass access controls. Buying credits is not the sole recovery route.

Acceptance: zero credits, expired login, deleted post and partial playback each
produce a specific recoverable state. An editor can finish reference annotation
from a supplied export without paid analysis. Reopening a completed reference
does not repeat a paid call. Missing audio cannot produce a verified music claim.

### 5. Make a reusable recipe a portable edit package

Extend the existing editor round trip with source IDs/hashes, in/out ranges,
confirmed subjects, intended event, recipe version, exact copy, music reference
and clearance evidence, crop/audio decisions and output lineage. An availability
preflight lists missing/offline assets before rendering. Keep proposals separate
from runnable packages; missing values cannot silently become defaults.

Store each returned export under its original moment/version stack. Preserve
all source relationships for multi-source montages. Music permission is recorded
per intended use/destination; platform music availability alone is not clearance
for commercial event promotion or cross-posting. Event facts include verification
date and source; stale dates/prices/claims trigger review.

Acceptance: another machine opens the package, resolves the same source ranges,
returns one export, retries without duplicates and preserves provenance. A
changed source, missing music clearance or stale event copy blocks readiness
explicitly. Publication remains VM-owned and retains existing approval policies.

### 6. Close the learning loop using existing experiment records

Join recipe/version, source moment, output hash and verified publication receipt
to age-stamped metrics. Reuse the current VM experiment ledger and local Rust
learning report. Missing retention or conversion data stays unavailable, not zero.
Compare like-aged cohorts and log spend/distribution differences. High views
alone must not automatically promote a recipe or discard alternative footage.

Acceptance: every reported winner opens the exact available edit and its recipe;
unknown publication outcomes remain unresolved; metrics show observation age and
sample limitations. Keep near-duplicate tests under the same moment stack.

## Implementation and rollout gates

Dependencies: agree additive schema fixtures under INT-01; retain the Node
production baseline and single-writer rule; coordinate VM metadata/lineage fields
with its owner. These are proposed records, not new undocumented API promises.

Tests: Rust unit tests for aliases, filters and time ranges; persistence tests
for migrations/revisions/rescan survival; API/MCP parity fixtures; worker recovery
tests for offline drives and changed hashes; one real cross-device edit round
trip and phone search/review check. No full archive scan is required to validate
the first slice. Existing dirty learning/performer work remains untouched.

Rollout: back up catalog and annotation state, migrate additively in staging,
shadow-read representative fixtures, qualify the exact candidate, then enable
the new writer once. Rollback disables new writes and preserves annotations for
reconciliation; do not overwrite new records with an older snapshot or run two
writers against the same state directory. No automatic moving/deleting footage.

First milestone: an editor can search “Jude in Utah,” see confirmed playable
moments and analysis coverage, save a source-linked select list, and hand it to
another machine without asking the owner to locate the same footage again.
Initial owner identification is still needed; the system's job is to retain it.

## Next work packet

### Mason/Jace output audit — December 3, late evening ET

Live Node VM checked, not inferred from the roadmap. Autopilot and production
auto-publish are enabled; posting is unpaused. Daily upload pacing reports 2 of
35 attempts used, so the current constraint is not that ceiling. Preserve pacing,
the existing AI budget and quality/duplicate gates.

- Mason watcher: 24 held recordings trigger the quarantine capacity guard.
  A sampled failed source reports H.264 decode errors during full verification.
  Investigate segment/keyframe boundaries and source integrity; test a repaired
  derived copy while preserving originals. Do not bypass verification or increase
  the quarantine limit to conceal the failure.
- Jace watcher: retrying; a saved-source exploration job is running. Retry state
  alone does not prove the creator is offline or that capture is healthy.
- Two waiting Mason jobs were promoted via the existing locked API:
  `00b81ad6-587f-4aad-ac24-e70d2a414f37` and
  `eac82476-f3bf-4780-aad4-2ccdb3c1b9d5`.
- Held drafts can pass hook/decode checks yet still contain weak context, silence
  or questionable captions. Review and refine rather than mass-approve. Capture
  drafts intentionally use review mode; this is distinct from production's
  audited automatic-publishing path.
- VM receipts report public verification for Mason post `7715225931916266783`
  and Jace post `7715226783498423582`. These are existing posts, not new posts
  created during this audit. No held drafts were forced through publication.

Next VM work: repair/recover failed capture segments with a regression fixture;
verify reconnect behavior for both creators; feed distinct verified moments into
the existing audited edit pipeline; track creator-level capture-to-publication
yield. Coordinate with the VM owner rather than add a second local publisher.
Bulk VM-to-FireVault footage transfers remain held under the stream-bandwidth rule.

1. Identify a small representative import and owner-confirmed Jude moments.
2. Agree annotation/search schema and failure fixtures with the VM contract.
3. Implement durable manual annotations and alias retrieval in the Rust library
   lane before expensive semantic indexing.
4. Add coverage/explanation states to UI and MCP, then run the milestone above.

No production feature changes, renders or deletions were made for this planning
checkpoint. Search implementation and editor/roadmap docs were inspected; the
prior creative task supplies the dated provider and catalog-search observations.
