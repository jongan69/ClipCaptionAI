# Footage discovery checkpoint

Acceptance: explicit import sorting, timezone-aware inclusive date bounds, folder/shoot and storage filters run before pagination; UI and MCP use the same contract; rescans preserve import timestamps; missing timestamps remain missing. Originals and existing IDs are unchanged.

Implemented on the existing LAN service: `sort=modified|ingested|oldest|name`, `dateField=modified|ingested|recorded`, `after` and `before` ISO timestamps with timezone, exact `storage` label, case-insensitive `folder` substring. Import receipts backfill timestamps only when filename, size and modification identity match. New camera imports and browser uploads record intake time. Unknown ingest dates sort last and are excluded by ingest-date ranges. Modification date is explicitly not capture date. Storage labels are explicitly not geographic locations.

Rollout: focused tests and lint, idle-service check, restart LAN service, verify controls and real API result ordering. No VM transfers or media mutations. Rust migration should preserve this additive wire contract; this increment uses the existing JavaScript service and does not claim Rust implementation.

Remaining work, in order:
1. Extend the identity-bound embedded-date audit to continuous camera/container extraction, timezone provenance and corrections. The current audit is a snapshot, not a continuous metadata worker.
2. Durable batch shoot/location/person/event tags with revision checks. Seed Salt Lake City aliases Utah/SLC only on confirmed shoot membership. Geographic location and storage remain separate.
3. Timestamped transcript search, manual moment bookmarks and jump-to-time previews; return match evidence and indexing coverage in UI/MCP.
4. Bounded scene/object indexing, shot similarity and source/version grouping; processing must be resumable, prioritized by recent ingestion, and preserve originals.
5. Saved filter views and shareable moment links; verify mobile usability with a real editor.

Do not claim exact-moment or semantic search until those indexes are operational. Current filename search can miss unlabelled footage. Older upload times without receipts cannot be reconstructed honestly.
