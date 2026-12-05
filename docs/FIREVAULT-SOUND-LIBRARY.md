# Reuse the audio already in your footage

The sound library is a read-only candidate browser at `/sounds.html`. It reuses the moment/transcript index, active-library policy and original media routes. No duplicate media, model download, paid analysis or bulk transfer is required.

## Acceptance

Editors can search by words/context and filter dialogue, reactions, ambience, impacts, movement and music; listen to a timestamped source interval; open surrounding context; and download a JSON edit cue containing source ID, revision identity and exact suggested range. Agents use `GET /api/sounds?q=cheering&category=reaction&offset=0`. Pages contain up to 30 candidates with total and indexing coverage.

Candidates are not approved effects. Visual annotation may suggest where to listen but cannot establish audible sound. Machine transcript timings remain unverified. Music warnings are heuristic; absence of a warning is not clearance. Every exported cue explicitly defaults `clearedForReuse` to false. Editors must re-resolve source identity before rendering from a saved cue.

Missing/stale/offline sources and material excluded by the active library policy are omitted. Results with invalid ranges are rejected; exact duplicate source intervals are collapsed. Loading, empty, retry and playback-failure states are explicit. Playback fetches only on request through existing range-capable media routes; no bulk preloading.

## Tests and rollout

Focused model/route tests verify evidence boundaries, ranges, stale/offline exclusion, duplicates, category filtering, query validation, pagination and read-only methods. Restart the LAN service only when workers are idle. No persistence/schema migration is needed. Originals and existing renders remain unchanged.

## Next production layers

1. Add explicit listening review with editable in/out, noise/music/voice labels and revision-bound reuse decisions, preserving history.
2. Extract approved cues as lossless WAV derivatives with source hash, precise trim and loudness/peak measurement. Never replace the camera source. Deduplicate by source revision and range.
3. Add bounded local acoustic event detection to find non-speech material missed by transcripts. Treat detected events as candidates and show coverage gaps.
4. Add auditionable cue selection to story plans, ducking under dialogue, final loudness review and manifests recording every audio source.
5. Use editor corrections to improve retrieval, then compare published edit outcomes without claiming a sound caused performance changes.

This first release provides discovery and portable edit cues; it does not claim full acoustic indexing, sound isolation, automatic rights clearance or automatic use in renders.
