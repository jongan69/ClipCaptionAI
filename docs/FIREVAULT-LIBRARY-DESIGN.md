# FireVault: organized footage, varied edits, one publishing approval

Design checkpoint: December 3, 2026. Status: approved interaction direction; proposed technical contract, not deployed functionality.

## Owner decisions

- Default view: **Ready to review**, grouped by original footage.
- Same moment with multiple edits: **one card showing the best version**, expandable version stack.
- Cross-posting: **choose destinations and approve once before posting**.
- Destination scope: **all connected destinations, including X and Facebook**. Discover actual connected accounts from the VM; do not hard-code or assume account handles. Connection does not imply valid publishing permissions.
- This Mac owns library/Pi implementation; the other computer owns Rust VM code and publisher integration. Whole-app Rust migration remains the target.

## Evidence and root causes

Read-only catalog snapshot: 14,026 archive entries; 6,076 entries share filenames across 1,808 groups; 897 names contain version/draft/final/proxy/salvage markers. These are candidate signals, not verified duplicate counts or content classifications. Filenames such as camera counters repeat legitimately across shoots.

The present catalog identifies assets by source namespace plus path, without content identity or editorial role. Local uploads return a checksum but do not persist it as a catalog-wide identity/duplicate contract. Everything is sorted by modified time, allowing copied old footage and export churn to displace new moments. VM normalization currently drops existing source/edit/verification metadata. No YouTube lineage rows appeared in the cached cloud catalog; do not fabricate source lineage from titles.

This is an organization and identity problem before it is an AI problem. Preserve originals and existing IDs. No files were deleted, moved, grouped automatically or reclassified by this design work.

## Navigation and information hierarchy

Primary navigation:

1. **Review** — playable edited candidates awaiting human review; group headings identify the original episode, stream or shoot. One card per distinct moment, with versions collapsed.
2. **Ready to post** — approved exact edits; show destination readiness and blockers.
3. **Footage** — raw/clean sources, full episodes and source moments for making new edits.
4. **Published** — destination-specific outcomes and receipts; partial success remains explicit.
5. **All assets** — full inventory, including versions, backups, proxies, uncertain classifications and unavailable media when requested.

Imports, indexing and connection problems appear in a compact activity panel. They do not flood the Review feed with processing placeholders. Empty Review is honest: offer Footage or Resolve classifications instead of pretending every playable file is an edit.

Illustrative card, not live data:

```text
ASU Halloween · Original shoot
Nightlife rating — unexpected answer
[Playable preview of preferred edit]
Review needed · 00:28 · Portrait · Captions checked
4 versions ▾   View original   Request changes
[Approve & choose destinations]
```

Original footage group → distinct moment → edit versions → delivery variants.
Different jokes from the same episode stay separate moments. Different resolutions or caption styles of one joke live under its version stack. A multi-source montage keeps every source reference and a primary editorial collection; it must not be misrepresented as a single-source cut.

## Filters

See the [editing blocker plan](FIREVAULT-EDITING-BLOCKERS.md) for the prioritized
person/shoot annotation, alias and index-coverage implementation. The Jude/Utah
request exposed the difference between searching filenames and finding content.

Always-visible controls: search, media role, review state, source/episode and sort.
Advanced filters: person/channel, shoot/location, date captured versus date imported, duration, aspect ratio, resolution, captions, audio, source availability, destination status and duplicate confidence.

Independent fields are essential:

| Dimension | Values/examples | Rule |
| --- | --- | --- |
| Media role | raw, source episode, excerpt, edited draft, delivery variant, proxy, unknown | Unknown is a valid visible state; raw/edited is not inferred solely from local/VM location |
| Processing | indexing, queued, rendering, complete, failed | A completed job says nothing by itself about editorial approval |
| Review | needs classification, needs review, changes requested, approved, rejected | Approval binds exact artifact hash and version |
| Availability | online, offline, missing, archived | Keep provenance and clear recovery path |
| Duplicate relation | exact bytes, same content encode, overlapping moment, related version, suggested match | Confidence and evidence displayed; only exact-byte matching is called an exact duplicate |
| Publication | not requested, preparing, blocked, queued, submitting, uncertain, verified, failed | Per destination/account, not one ambiguous posted badge |

Saved views can include Unposted portrait edits, New moments this week, Camera footage, Needs captions and Alternative versions. Counts must reflect filtered groups as well as underlying files: e.g. “30 moments · 87 versions.”

## Duplicate and version strategy

Stage 1: use existing durable lineage, source IDs, source time ranges, import receipts and explicit user grouping. Persist metadata lost by the cloud adapter through a validated, versioned allowlist. Audit missing fields in the deployed VM separately from the development checkout.

Stage 2: generate exact hashes only where necessary. Use size and other cheap metadata to nominate candidates, then verify full hashes before claiming identical bytes. Persist results keyed to unchanged source size/mtime; stale results cannot authorize merging. Run one bounded worker, checkpoint progress and stop cleanly when drives disconnect. Do not hash every terabyte on startup or block browsing while hashing.

Stage 3: use audio/visual fingerprints and transcript overlap to suggest near-duplicate moments across episode versions, crops and re-encodes. Show confidence and representative excerpts. Require evidence or confirmation for ambiguous joins; provide Split group and undo. Do not merge every clip of the same person, episode or repeated catchphrase.

All grouping is metadata-only. Keep physical copies/locations visible in an inspector. Deduplication of storage is a separate, explicitly authorized operation with verified-copy/backup requirements.

## Choosing the displayed version

User-pinned preferred version wins if available. Otherwise prefer a current human-approved version with matching hash, then a technically validated review candidate. Exclude known broken/proxy/test exports from automatic preference when classification is reliable. Use intended destination suitability and source quality as secondary criteria; modified time is only a tie-breaker.

Label an automatic choice “Suggested version,” not “Best quality.” Technical checks cannot judge whether an edit is funnier. A newer failed edit must not displace an approved one. If the preferred version is offline, indicate that and offer another version explicitly; do not silently publish a substitute.

Persist manual corrections and pins independently from rescans. A filename hint such as “not for upload” should trigger a visible hold/suggestion, not destructive action or arbitrary instructions executed from metadata.

## Variety and discovery

Default Review uses grouped source sections with a bounded number of visible distinct moments per source and a clear Show all action. Offer a **More variety** sort that rotates among source groups and downranks substantially overlapping moments or recently reviewed source intervals. Keep a chronological sort available.

Do not conflate newly copied exports with newly captured footage. Record capture/publication/import dates separately with provenance and unknown values. “Already used” should show where the moment appeared, including published sibling edits, rather than relying on filenames.

Build an evaluation set of real moments from several episodes/shoots. Measure distinct source groups and source intervals per first 24 cards, false groupings, useful moments hidden, time to find a usable edit and user overrides. More variety must not hide all high-quality moments from one episode; allow source filters to disable diversity ranking.

## Review and cross-posting flow

1. Open a version, preview video, inspect captions/audio/framing and source context.
2. Choose destinations and connected accounts; edit per-destination title, caption, cover, schedule and other supported options.
3. Display ready/blocked status per destination and the exact assets or derived variants to be sent. A connection is not proof of valid scopes or publishing readiness.
4. One approval confirms the exact version, approved delivery variants, metadata, destination accounts and schedule. Show explicitly which selected destinations can submit; blocked ones are not silently omitted.
5. The Rust VM owns preparation/submission/reconciliation and receipts. FireVault observes and presents progress. Never introduce a second local publisher.
6. Show partial success per destination. Retrying a failed destination does not repost successful ones. Unknown provider outcomes require reconciliation before retry.

Changing content, crop, captions, music, account or material publishing metadata invalidates the affected approval. Do not encode a new social variant after approval and assume it is approved: prepare and preview variants before confirmation, or require confirmation of changed output.

Approval should be a durable intent, not a browser session. Lost replies retain the same request ID; an expired approval/account grant fails visibly. Provider secrets stay on the VM. The current public operator deployment is not a sufficient customer authorization boundary; coordinate account-scoped access with the VM Rust owner.

## Rust data contract and ownership

Proposed additive records: source group, moment, asset version, storage location, classification evidence, preferred-version decision, review approval and destination receipt reference. Preserve existing asset IDs as aliases; do not make a database migration rename files or invalidate links.

This Mac: Rust catalog/index, group membership, filtering/search, version UI, local upload metadata, preference/corrections, library review client and Pi read-only summaries.

Other computer: Rust source/edit lineage export, technical QA evidence, account/destination readiness, approval validation, job lifecycle and verified publishing receipts. Shared INT-01 fixtures must cover missing lineage, multi-source edits, duplicate IDs across systems, stale hashes and partial destination success.

The browser and MCP expose the same filters, group IDs and availability semantics. MCP must gain group inspection, filtered search, explicit classification/preferred-version actions and resumable upload/finalize as implemented. Review/publish tool permissions are scoped separately from read/search; metadata remains untrusted.

## Delivery slices

1. **Noise reduction foundation:** preserve VM classification/lineage fields; introduce explicit raw/edit/unknown facets, source groups and expandable version stacks; persist manual corrections. Use verified lineage only for automatic grouping. Capture current examples for regression fixtures.
2. **Exact-copy grouping:** checkpointed hashing of nominated candidates; location stacks, undo/split and clear confidence; no deletion.
3. **Editorial feed:** preferred version, source-diverse ordering, review states and phone acceptance. One card per moment while retaining all versions.
4. **Publishing integration:** agree Rust VM readiness/approval/receipt contract; one approval for selected destinations; real authorized canaries and partial-failure proof.
5. **Content-aware retrieval:** transcript and visual indexing, near-duplicate suggestions, timestamped evidence and measured recall. Incremental work must never make browsing depend on completing a full archive scan.

Implement these in the Rust library lane; the current Node adapter provides parity fixtures and observable baseline. Keep current browsing available during staging. Any temporary Node change must be narrowly justified by an immediate issue and mirrored in the shared contract, not become a competing implementation roadmap.

## Acceptance and remaining design decisions

Acceptance: the same exported moment in multiple folders appears as one confirmed stack; distinct moments from one episode remain accessible; raw footage does not masquerade as ready-to-review edits; unavailable originals never become playable by implication; approval and receipts bind exact artifacts; phone filtering/review works without keyboard; migrations and rescans preserve manual choices.

Still to settle with the owner during implementation: actual account handles/readiness from the VM, whether review defaults to never-published moments, and which measurable editorial checks should block approval versus warn. These do not block the grouping/filtering foundation. No automatic deletion or autonomous publishing is authorized by this design.
