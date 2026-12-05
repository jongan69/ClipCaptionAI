# Windows-only qualification prerequisites

Preserve the passed canonical receipt and production TLS origin. Acceptance: Windows can inspect the live gate without claiming, claim a uniquely staged small asset, inspect durable range-response evidence, and compare the final ledger receipt with the catalog owner. A pinned CPU small.en reference includes source/model/audio hashes, exact settings and segments. Model bytes remain behind the same transfer gate. Production transcription stays disabled.

Dependencies: authenticated router-wide WAN plus LAN/stream telemetry (currently absent), approved model already installed on Mac, one source with one moving video/audio stream, Windows worker capability already qualified. Do not invent quiet readings or infer Windows cache contents from Mac state. A newly generated unique fixture has never been distributed; Windows must still attest cache absence before downloading.

Failures: stale/busy/missing telemetry; source/model revision changed; partial response vs client-verified delivery; restart mid-transfer; duplicate result; projection pending/changed. SQLite response events distinguish begun/finished/interrupted and never imply client receipt. Read-only routes reuse scoped bearer/IP authentication. No credentials in exports. Tests use isolated network samples and loopback fixtures. Roll out only after focused tests and an idle main-service window; keep existing receipt and disabled transcription.


## Operator-confirmed stream window (December 5, 2026)

Owner authorized deferring router telemetry for Windows transfers. Acceptance: an explicit no-streams confirmation grants at most two hours, pause immediately blocks subsequent ranges, expiry/malformed state holds, and telemetry fallback remains available. VM offloads are unchanged. No schema migration or dependency is needed. The private policy file persists across restarts; missing file preserves the legacy router gate. Existing bearer authorization, bounded ranges, rate limits, checksums, leases and canonical receipts remain mandatory.

Implementation: worker-only gate wrapper plus existing owner-authorized web controls at `/workers.html` and `/api/worker-network`. Focused policy and TLS tests cover release. Rollout waits for idle ingestion/processing before restart, then verifies TLS readback, protected ranges and prior canonical receipt. Revert using “Require router telemetry”; this holds without a real measurement. Windows must not renew the confirmation autonomously.
