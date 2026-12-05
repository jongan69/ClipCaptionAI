# Content system ownership and release contract

Version 1; December 5, 2026. This document is intentionally identical in the local and Cloud repositories. `contracts/content-system-v1.json` is the machine-readable boundary. Change both copies together; the cross-repository verifier rejects drift. Neither repository alone is the complete deployable product.

## Single authoritative owner per responsibility

| Responsibility | Owner | Other side's role |
| --- | --- | --- |
| Camera/SD/drive ingestion and durable original archive | ClipCaptionAI / FireVault | VM receives only explicitly selected source copies, never the entire archive by default. |
| Catalog, source identities, metadata, transcripts, search, editorial corrections | FireVault | VM carries immutable source URL/hash lineage; it must not rewrite local source metadata. |
| Local footage edits, grading packs, story planning and device review | FireVault and qualified optional workers | VM owns stream-oriented edits; local output may be handed off deliberately for publication. |
| Windows job leases, capability qualification and canonical local result import | FireVault host | Windows executes supported jobs; it cannot approve posts or directly rewrite the catalog. |
| Livestream monitoring, capture, stream chat, clipping and stream editing | ClipCaptionAI-Cloud VM | FireVault reads metadata and mirrors eligible finished derivatives under its transfer policy. |
| Provider OAuth, account identity, destination preparation and final posting approval | Cloud publishing authority | A local shortlist or successful worker job is not publication approval. Approval binds destinations and exact reviewed bytes. |
| Social sends, uncertain outcomes, provider reconciliation and no-resend receipts | Cloud | FireVault displays derived status; it cannot invent success, replay an uncertain send or erase receipts. |
| Performance metrics | Cloud collects official results; FireVault can rank/search them | Observations do not prove causality or automatically authorize a new publish. |
| Storage retention | Each host owns its own files and receipts | A transfer or local review alone does not authorize deleting the original. Never remove active jobs, unverified copies or unresolved publication evidence. |
| Pi | Optional health display | No production dependency on LCD interaction. |

Do not create duplicate capture services, catalog writers, posting queues or provider credential stores to bridge repositories. Rust migration replaces one owner at a time behind the existing contract. Native media tools and the browser remain separate from the backend language choice.

## Data flow and protocol

1. Mac imports and verifies footage; original identity remains bound to bytes/revision. Local/Windows processing results return to the Mac catalog. Unsupported worker capabilities remain disabled.
2. Local VM transfers are selected by catalog asset ID in `deployment.json.vmSourceAssetIds`. The default is empty. Archive import is not a request to replicate it to the VM. Removing a pending selection holds the partial transfer; it does not delete either copy. Already completed uploads can still reconcile their verification.
3. The source bridge uses `/api/clips` with `librarySource:true`, stable uploadId and SHA-256 fingerprint; resumes from the server's received offset; then completes and waits for full-decode SHA-256/byte-count readback. A queued/HTTP-success result is not source verification. Raw library sources cannot publish.
4. Cloud catalog adds an `integration` capability declaration. Version 1 explicitly supports source attribution and prohibits raw-source publishing. Release 2026.12.05.1 additionally requires the exact release identity and SHA-256 of this contract before new cross-host transfers. Missing or mismatched identity holds transfers; catalog browsing and independent local work remain available. Every transfer request carries the identity and the VM rejects mismatched requests. Network permits are still required separately.
5. VM-generated finished edits may be mirrored to FireVault with stable IDs, full checksums, resumable bounded transfers and an active network permit. Do not feed mirrored VM edits back through source admission. VM source originals are not automatically mirrored by this lane.
6. Publishing remains a separate Cloud operation: approved output revision, selected account/destinations, durable provider attempt and reconciliation. Neither this contract nor source upload grants a publish permission. Unknown provider status remains unknown.

## Configuration and security

Each installation supplies its own roots, origins, addresses and account pins. No repository may default to the developer's services. Shared fixtures contain no credentials, footage, signed URLs or runtime receipts. Worker TLS credentials stay scoped to that endpoint; provider secrets stay Cloud-owned. Do not pass one credential to a different origin.

FireVault web access remains trusted-LAN, not tenant-isolated SaaS. The Cloud legacy app and newer authenticated publishing service are different security boundaries. Do not market their combination as a fully isolated customer product until access and two-user qualification pass. Existing access gates and Cloud deployment settings are preserved by this work.

VM bulk offload and Mac-to-VM replication use their existing router/traffic gate. The user-authorized expiring no-streams override is limited to Windows worker transfers. A change to that scope requires an explicit policy change, not a silent reuse of a permit.

## Verification and release pairing

Run in a Cloud checkout with its existing dependencies and FFmpeg installed:

```sh
node --test tests/content-system-contract.test.mjs
node tools/qualify-firevault-bridge.mjs /absolute/path/to/ClipCaptionAI
```

The verifier requires matching manifests, starts the real VM HTTP application on loopback with isolated temporary storage, uses the real local bridge and full source decoder, and injects only a synthetic capacity snapshot/nonexecuting queue. It tests explicit selection, an empty catalog with attribution, lost acknowledgement and restart resume, one canonical source receipt, no raw-source publishing, idempotent completion and unchanged originals. No provider call, caption render or real post is authorized. It does not qualify the Rust replacement, VM deployment, VM-to-local edit mirroring or multi-user publishing.

Use FireVault's `bun run firevault:check` for local regression coverage. Run only focused Cloud tests while respecting the current owner test authorization. Heavy Rust/ARM builds and provider qualification remain independent release lanes. GitHub Actions is not a required paid gate; local evidence must be explicit.

Record both repository SHAs, configuration schema, actual deployed image/binary digest, test outputs and rollback pair before deployment. A branch name is not a release version. Do not overwrite live state during rollback: preserve new receipts and reconcile them through the compatible owner.

## Open commercial-release gates

- Both repositories use `main` as their only canonical GitHub branch after consolidation. Preserved tags retain old tips; private dirty worktrees are recovery material, not deployment inputs.
- Fresh VM deployment and source-contract readback must match the reviewed image. The loopback check is not production evidence.
- Real approved cross-posts and provider receipt reconciliation remain separate per destination; unresolved original TikTok attempts must not be resent.
- Windows uncached transfer/resume, same-model transcription and startup recovery remain pending; only cached canonical quality has passed cross-machine qualification.
- Windows executor source/version packaging must become reproducible with the host release. The Mac host code is not the Windows executable source.
- Customer installation, two-user authorization/isolation, backup/restore and upgrade/rollback need independent operational proof.
- The full backend Rust migration is incomplete. Preserve the tested Node/Bun bridge until its replacement passes this same contract.

Current integration coordination is Cloud issue #302 and local issue #23. Keep this list evidence-based; no claim of fully production-grade sale readiness follows from a clean build or this document.

## Lockstep releases

`contracts/content-system-v1.json.release` is the shared system release, not either repository's unrelated package version. Bump it in both repositories for every paired release. The contract bytes must match exactly. Both services load their identity at process startup; changing a checkout does not update a running process. FireVault reports it at GET /api/status (`release`); Cloud at GET /api/clips (`integration.release`). Missing or mismatched peers hold transfers. They do not delete originals, receipts or partial files.

After focused checks and review, consolidate into `main` in each repo, tag both exact commits `content/<release>` and push those immutable tags. Never move a release tag. Two different Git SHAs belong to one shared release; write a new paired release rather than pretending their commit hashes should match.

```sh
# Pre-merge source comparison; explicitly NOT deployment approval:
node tools/verify-content-release.mjs /path/to/ClipCaptionAI /path/to/ClipCaptionAI-Cloud --candidate
# Release gate: clean checkouts, matching contracts, exact immutable tags:
node tools/verify-content-release.mjs /path/to/ClipCaptionAI /path/to/ClipCaptionAI-Cloud
# Post-deployment read-only verification (origins supplied by installation):
node tools/verify-content-release.mjs /path/to/ClipCaptionAI /path/to/ClipCaptionAI-Cloud --live "$FIREVAULT_ORIGIN" "$CLOUD_ORIGIN"
```

Run the strict gate before rollout and live readback afterward. Roll out both independently qualified services with transfers held; mismatch is a safe pause during a rolling upgrade. Keep the previous tagged pair for rollback and preserve newer receipts. Git tags and this gate verify source provenance; image digests, service restart, credentials and provider qualification remain separate evidence. No GitHub Actions or paid service is required. The Node source/media bridge is the current deployment surface; a future Rust replacement must expose and enforce this same contract before cutover.

## Creator SaaS delivery tracking

The [MVP execution ledger](CREATOR-SAAS-MVP.md) tracks the cloud-authority target,
ordered cards, acceptance criteria, verification lanes and migration constraints.
The target does not change the current deployed ownership above.
