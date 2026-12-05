# Production worker host acceptance

The Mac owns immutable source revisions, committed ingestion, processing jobs, accepted evidence, review decisions and publication state. Windows is an authenticated executor. Rollout is additive: preserve pilot receipts and local processing; activate task offload only for a qualified processor version and a fresh worker heartbeat.

Required proofs: ingestion/backlog reconciliation without duplicate jobs; source-byte/revision binding; authenticated expiring media ranges under the existing fail-closed transfer gate; transactional result receipt and durable projection to existing quality/search APIs; no stale/expired commits; exact replay after commit; bounded retries; review preservation; restart/offline/cache/network recovery; visible task coverage and holds.

Implement in focused layers: source resolver and scheduler; transactional broker migrations/capability selection; transfer gate/range streaming; typed result contracts; canonical evidence outbox and main-service adapters; operator health surface; qualification fixtures and Windows handoff. Test these locally with isolated sources, then deploy without interrupting active ingestion. Never treat synthetic tests as the Windows acceptance run.

Production quality processor: firevault-quality/1 must use the shipped Mac Rust algorithm. windows-luma-preview/1 remains experimental: its threshold and short-clip timing differ. Transcription requires a registered model/configuration fingerprint before activation. Unknown/unimplemented worker stages stay held and do not count as completed. Existing model, transfer and human-review gates remain authoritative.

A durable broker receipt commits evidence and a projection outbox together. The existing state owners import projections idempotently; an acceptance receipt is not a UI visibility claim until projection acknowledgement exists. No second process may directly rewrite quality.json or frame-job state.
