# Search and correction completion contract

Acceptance: a source is discoverable by its episode folder, explicit event/context labels,
and indexed speech/scene evidence. Search results must not claim unseen people or complete
archive processing. The owner can mark a correction open, resolve it later, and retain
revision history. Changed source revisions invalidate labels; conflicting edits fail.

Implementation: additive `source-context.json`; source search and authenticated correction
routes; reuse existing moment index, catalog, review guards and local workers. No new paid
providers or bulk transfers. Metadata matches are source-level context, never invented shots.
Original media is not renamed, modified or deleted.

Examples: “Fyjude Rave” is an explicit event alias for Fynite, not face identification.
“Fyjude” and “fy.jude” normalize to Jude in existing labels/text. Texas State, Texas Tech and
Texas A&M normalize consistently in queries and source text. Exact quoted phrases remain
literal. Source search requires all normalized query terms; general moment search still
shows its existing partial-match explanations.

`GET /api/footage-search?q=Texas%20State&offset=0&corrections=all` returns source files,
up to five relevant moments per result, active-library audio coverage, and open/stale counts.
`POST /api/footage-search` uses the existing token/origin gate and accepts assetId, identity,
revision, episode, event, people[], tags[], notes, correction, status (none/open/resolved).
MCP: `footage_search`, `footage_context_update`. UI: `/search.html`.

Corrections affect subsequent search and story planning. Open corrections or changed
source-context revisions block an older story from rendering until reviewed/replanned.
Editor metadata is trusted only for its exact source revision; it is not model training.

Processing: the active library remains curated under the owner's archive policy. No automatic
processing of cold storage, editing support or excluded streamers. The serial indexing cap
supports up to 1440 jobs/day with CPU/load and frame-storage guards retained. A job can cover
only part of a long source. Audio inspection completion, visual sampling, visual descriptions,
and editorial-use classification are separate coverage lanes. Offline media, failed jobs and
unknown camera profiles prevent a claim that everything is fully processed.

Validation: focused alias/context, concurrency/persistence, stale-source, correction/render,
HTTP/MCP authorization/forwarding regressions; then real Fynite and college searches on LAN.
Rollout only while workers are idle; additive state survives rollback. Runtime state stays
outside Git. Physical iPhone review, complete archive indexing and full Rust service parity
remain independent verification lanes.

Live qualification (December 4, 2026): Fyjude Rave returned 131 known sources, Alabama
555, Texas A&M 187 and Texas State one release master. Requests took 0.13–0.21 seconds
on LAN. These are metadata/content matches, not proof that all relevant raw footage is
identified. The active connected/offline catalog contains 3998 sources: 88 audio-complete,
one partial, 3849 unprocessed, 59 offline and one failed at the measurement time.
A real H.264 decode failure on the Utah portrait reference was recorded as an open
correction, preserving its original. Local indexing/visual policies were backed up before
raising ceilings to 1440; speech/purpose allowances use the same daily ceiling. CPU,
serial-worker, source-integrity, and disk guards remain enabled. Throughput is limited by
actual hardware and inference time; ceilings are not completion estimates.

Final checks: 50 focused tests passed with zero failures/skips; changed JavaScript syntax,
ESLint and diff whitespace checks passed. New context modules pass complexity threshold 21.
Browser verified Fyjude Rave plus Needs correction returns the recorded damaged-reference
issue and exposes the editable context/status dialog. The correction persisted across restart.
