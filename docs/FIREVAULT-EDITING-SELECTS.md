# Editing-purpose selects

Acceptance: newly indexed speech/visual observations receive resumable editing-purpose
classification; dialogue, B-roll, montage, partying, comedy, chaos and other are filterable.
Every suggestion retains exact source times and supporting evidence. Editor corrections
survive restart, take precedence over AI, and influence story selection. Originals and
publication controls are unchanged.

Signals are suggestions, not proof of who appears, an objective humor score, or a whole-clip
quality guarantee. Speech mentioning a party must not become evidence of visible partying.
Single-frame observations do not prove temporal motion or a usable continuous B-roll shot.
No face identification. Unknown footage remains searchable and explicitly unprocessed.

Plan: additive local classification state and bounded serial worker; authenticated correction
API; category/selects UI and MCP; integrate preferences/category constraints into story plans;
raise bounded local analysis allowances under existing capacity guards. No new model downloads,
paid calls, VM bulk transfers or publication during qualification.

Failure modes: source/annotation changed, invalid model references, unavailable model, partial
coverage, stale quality analysis, interrupted writes and competing corrections. Preserve failures
and retry at most once automatically. Validate exact source evidence before accepting a label.

Verify focused classification, persistence, feedback/staleness, ranking and route tests, then
live category read and one local-model classification. Roll out only after active work drains.
This is an additive service adapter; Rust parity must preserve the same contracts and storage.

## Interfaces and editorial workflow

Open `/selects.html` (also linked from the library home). Filter an editing use and
search words, known labels or locations. Cards expose exact source ranges, evidence,
classification failures and sampled quality warnings. Correct uses and mark preferred
or avoided; corrections are revision-checked and bound to the source and annotation.
Avoiding a moment never deletes media. Review a usable range before turning a single
visual sample into a shot. Confirmed editor category tags become usable immediately.

`GET /api/selects?category=b-roll&q=venue&offset=0` returns up to 30 varied candidates.
`POST /api/selects` accepts `{id, revision, categories, preference, notes}` with the
existing FireVault token/origin protections. MCP exposes `selects_search` and
`selects_update`. `story_search` and `story_plan` accept optional `purpose` filters.
A correction invalidates queued story plans using an older correction revision.

The local model selects one primary use per moment; editors can assign multiple uses.
Classification stores `editing-purposes.json` in the existing private state directory,
using atomic writes and serialized revision checks. Interrupted attempts resume as
visible failures with bounded retries. The worker uses the existing local model,
starts once at service startup, and checks every 53 seconds under media/CPU guards.
Allowance: 288 classifications daily; speech analysis also allows 288 daily. The
visual policy supports a configurable ceiling of 1440, with this host set to 288.
These are ceilings, not guaranteed throughput. No cloud API charges are introduced.

## Silent sources and truthful coverage

The Rust frame worker probes audio streams before invoking Whisper. Sources without
an audio stream report `no-audio`, retain zero transcript segments and finish audio
inspection without a false failure. Coverage distinguishes inspected seconds from
transcribed seconds. Silent clips do not count as fully transcribed sources. Actual
model, decode and extraction failures remain errors. Successful recovery jobs preserve
old failure reports rather than rewriting history. Music/silence markers do not become
provisional dialogue; schema constraints reject unsupported visual/speech categories.

## Qualification, December 4, 2026

Focused regressions cover source/revision invalidation, correction races and persistence,
preference-aware story selection, category evidence validation, MCP query forwarding,
authorized HTTP writes, silent real-MP4 extraction and unchanged source hashes.
The Rust release binary was built offline, serially. Browser inspection verified the
live selects list and correction dialog. Both previously failed silent sources were
successfully reprocessed with `no-audio` reports. No production posting or deletion
was performed. Runtime state, media and policy backups are excluded from Git.

Remaining limits: archive indexing is incomplete; sampled frames do not establish
continuous actions, camera identity or who appears. Editor feedback guides retrieval
and planning, not model-weight training. Selection ranking is not an engagement
prediction. Full Rust service parity and physical iPhone review remain separate lanes.
Rollback: revert source commits and rebuild the previous frame binary while idle;
retain additive state and originals. Restore the local visual policy backup if needed.

Final focused suite: 46 passed, zero failed/skipped. Live local-model dialogue
classification saved exact transcript references. A malformed live response exposed the
need for one schema-constrained repair attempt; its repair/bounded-failure regression now
passes. Unresolved classifications remain visible and are not promoted to trusted selects.
