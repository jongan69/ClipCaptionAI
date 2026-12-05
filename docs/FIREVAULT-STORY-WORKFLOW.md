# Prompt-driven story workflow

Acceptance: a detailed prompt retrieves evidence beyond literal wording; returns source-bound,
non-overlapping timeline suggestions and explicit gaps; human corrections influence later
selection; a reviewed immutable plan renders a playable review export with source provenance.
No automatic publication. Original media stays untouched.

Implementation: reuse local qualified model for query expansion and story selection, catalog,
transcription, annotations, review decisions and existing finishing/render workers. No new
model downloads or paid provider fallback. Add coverage and indexing fairness, then read-only
semantic search, durable story plans and review exports, web/API/MCP controls.

Failure modes: missing index coverage, unsupported concepts, model unavailable/busy, invented
candidate IDs, repeated moments, stale/offline sources, failed segment renders, insufficient
space, interrupted assembly. Surface each; never invent footage or publish partial work.

Persistence: additive versioned story manifests; no existing schema migration. Plan IDs bind
exact sources/ranges and review revisions. Startup fails interrupted jobs explicitly. Review
feedback is current source-bound metadata, not model training or causal performance evidence.

Validation: deterministic tests for grounding, diversity, feedback, coverage, stale revisions
and retry; synthetic real-media assembly and HTTP token/route checks; local model qualification
with real indexed evidence. Focused tests only, serial heavy checks. Rollout after current
workers drain; keep previous commits and originals for rollback.

## Shipped interfaces

- `/stories.html`: concept, duration budget (10–600 seconds), source evidence, gaps,
  remove/reorder into a new immutable draft, explicit render, progress, download.
- `GET /api/coverage?offset=0`: paginated source coverage; overlapping speech ranges
  are merged, offline and failed sources remain separate.
- `GET /api/stories`: saved plans and export state, plus the LAN mutation token.
- `POST /api/stories/search`: `{prompt}` semantic query expansion (local model only).
- `POST /api/stories/plan`: `{prompt,targetSeconds}` grounded story plan.
- `POST /api/stories/revise`: `{id,keys}` new plan with selected shot order.
- `POST /api/stories/render`: `{id,acknowledgeGaps}` explicit review-only render.
  All POSTs require the existing same-origin `X-FireVault-Token` protection.
- MCP: `story_search`, `story_plan`, `story_list`, `story_revise`, `story_render`,
  `coverage_read`; existing `moment_update`, `review_update` correct source metadata.

Current source-bound rejected/changes-requested decisions exclude footage from story
selection; shortlisted sources rank first. Editor notes accompany selected evidence.
Source or review changes invalidate queued plans. This is feedback-driven selection,
not model retraining. Correct people/action/location annotations using the moment editor.

Exports reuse per-source normalization and finishing, then assemble a 1280×720,
30 fps review timeline without cropping portrait footage; missing audio receives silence.
Final decode/duration checks are required. Ready outputs register in the existing generated
library and Files projection. Segment outputs retain their own finishing evidence. No music,
licenses, invented narration, or public posting is added. Gaps remain explicit.

Semantic retrieval currently uses local language-model query expansion plus grounded word
matching, not a vector database. It can miss concepts; complete archive indexing, human
creative quality, identity confirmation and camera-profile certainty remain separate lanes.
Rust parity should preserve these additive contracts rather than duplicate job state.

## Qualification and operating limits (December 4, 2026)

Local model qualification found malformed structures, repeated alternative takes, excessive
proposed duration and song lyrics selected for an interview. Structural schemas, bounded
non-repeating selection with explicit omission gaps, source/review/annotation checks and
interview lyric exclusion now guard these cases. Regression fixtures use invented content.
Long transcript variants use a conservative lexical overlap heuristic; full-search results
remain available if a useful variant was hidden from automated story candidates.

Three live concepts were exercised: a rave invitation, a DJ interview, and an unsupported
underwater documentary. The last returned no shots and a coverage gap. The invitation was
manually revised and rendered to an 18-second review file; HTTP ranged playback and its
Files projection were verified. A sampled frame still needs source-profile/color review;
this is technical workflow proof, not polished creative or physical-iPhone approval.
Mixed-orientation multi-source assembly was separately tested using synthetic real media.

Intermediate segments are private pipeline artifacts under `.story-segments`, excluded from
the normal browse/Files feeds. Completed stories keep distinct identities, source references,
finishing evidence and review warnings. Workflow metrics count no-match plans, missing shots,
manual revisions and exports; they do not imply viewer engagement or model-training success.

The archive backlog, human identity/location confirmation, reliable camera profile data and
creative review remain real work. No automatically inferred face identity, paid provider use,
external bulk transfer or test publication was introduced.
