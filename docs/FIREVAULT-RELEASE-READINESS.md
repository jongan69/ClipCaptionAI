# FireVault release readiness

Status date: December 5, 2026. This document is the current release gate index; older dated checkpoints are historical evidence. A synchronized branch is not a commercial release.

See [shared system ownership and contract](CONTENT-SYSTEM-BOUNDARIES.md) for the cross-repository boundary and repeatable loopback verifier.

## Architecture and source ownership

| Component | Authority and current implementation |
| --- | --- |
| Mac FireVault | This repository: Bun/Node host, catalog and verified ingestion; Rust media-analysis utilities under rust/firevault. Originals and durable human review remain host-owned. |
| Windows processor | Separate Windows worker installation, scoped TLS endpoint on the Mac. Only canonical quality is cross-machine qualified. Source and operational handoff must remain versioned and independently reproducible before customer delivery. |
| VM streams and publishing | ClipCaptionAI-Cloud / Rust migration workstream. Owns capture, stream editing and provider delivery. This repository's passing tests do not certify VM deployment or social publishing. |
| Pi | Optional monitor; not a required production processor or availability dependency. |

The complete backend is not yet Rust. Preserve compatible revisions, receipts and schemas while migrating. Never substitute a second writable catalog or claim an accepted worker result is a verified published post.

## Verified and pending evidence

| Lane | Current evidence | Remaining release gate |
| --- | --- | --- |
| Cached Windows quality | One canonical cross-machine result matched persisted catalog evidence; subsequent readback retained it. | Uncached source download, interrupted resume and exactly one canonical result on Windows. |
| Worker transport | Pinned TLS, token/address restrictions, bounded ranges, leases, checksum binding and idempotent projection tested locally. | Windows restart, revocation, editing hold and cache-pressure recovery with recorded evidence. |
| Transfer policy | Owner-confirmed no-streams window expires after two hours; explicit pause; rate cap retained. Router mode remains available. | Operator must pause when a stream starts; automatic stream detection/router telemetry is not implemented. VM offloads retain their separate gate. |
| Transcription | Mac small.en reference and read-only reference delivery prepared. | Same source/model/audio/settings comparison on Windows. Production transcription remains disabled. |
| Other Windows processing | Not qualified. | Visual indexing, rendering, grading and stabilization are not Windows capabilities yet. Do not claim majority offload. |
| Footage review | Source-bound metadata, corrections, grading and review tools implemented. | All-footage coverage, visual color approval and cross-machine grading remain asset-specific; no blanket approval. |
| Deployment | Existing LAN installation operates from the development checkout. | Reproducible pinned install, isolated upgrade, rollback and real backup/restore drill. Git does not back up footage or receipts. |
| Social delivery | Separate VM ownership and approval/receipt contract. | Fresh provider account, public-post and retry/no-resend evidence; this sync performs no real sends. |
| Customer access | Trusted-LAN web workspace, separately authenticated worker endpoint. | Explicit supported deployment model, customer identity/roles and tenant isolation if selling hosted/shared accounts. CSRF tokens are not user authentication. |
| Distribution | Existing CLI release-candidate documentation. | Supported-platform installer smoke, dependency/license/media rights review, signing where applicable, customer setup and support/privacy documentation. |

## Release procedure

1. Work against an issue on dev. Review changes and outgoing history; keep private installation state, credentials, models, receipts and media out of Git.
2. Run `bun run firevault:check` on an idle-enough host. It serializes Rust checks, Node suites, Bun SQLite worker suites and the Python qualification client. Run lint/type checks appropriate to other changed areas. Store detailed manifests privately and summarize outcomes in the PR.
3. Re-run the Windows checklist in [the worker handoff](FIREVAULT-WINDOWS-PRODUCTION-HANDOFF.md). Verify catalog readback, not only worker exit status. Keep unsupported capabilities disabled.
4. Qualify install/upgrade/restore on a separate test installation using synthetic media. Preserve immutable originals, job receipts, human reviews and provider no-resend state. Test mounted-volume loss and low disk space.
5. Obtain genuine PR review and merge only the qualified release scope into main. GitHub Actions is excluded as a blocker by owner instruction; it is not replaced by an unsupported claim that all local tests pass.
6. Publish a tagged artifact only after source hashes, dependencies, setup instructions, support boundaries and rollback evidence agree. Record the exact running revision separately from branch synchronization.

## Operations and documentation

- [Library and installation](FIREVAULT.md)
- [Windows host contract](FIREVAULT-WINDOWS-PRODUCTION-HANDOFF.md)
- [Qualification plan](FIREVAULT-WORKER-QUALIFICATION-PLAN.md)
- [Rust two-machine roadmap](RUST-TWO-MACHINE-ROADMAP.md)
- [Security boundaries](../SECURITY.md)
- Installation-specific fixture IDs, model hashes and commands: `/grading/worker-production` on the actual FireVault host. This private LAN route is not a public customer demo.

Use `/workers.html` for a fresh operator transfer confirmation or immediate pause; workers must not self-renew the owner's assertion. The main web interface is trusted-LAN only. Before restarting the host, wait for ingestion, uploads and processing to become idle. Restore compatible software without rolling durable receipts or review state back to stale copies.

Release coordination: GitHub issue #23. Open gates above remain release blockers until their evidence exists; no claim of complete test coverage, mutation coverage or whole-product security certification is made.

## Local validation for this sync

December 5, 2026: `bun run firevault:check` passed 205 Node tests (zero skipped), 14 Bun worker tests, 3 Python qualification tests and 14 Rust tests. Rust formatting, Clippy with warnings denied and the release learning binary build passed. Repository-wide ESLint, Remotion TypeScript and desktop TypeScript checks passed separately. The initial Rust formatting failure was corrected without changing behavior. The checkpoint now selects Bun for SQLite-backed worker suites and serializes Node suites.

A pattern scan of 805 unique blobs across the 50 outgoing commits found no private-key blocks or matching GitHub/OpenAI/AWS token patterns. No media files were newly introduced in that range. This is a bounded scan, not a full credential or license audit. Existing demo/music assets still require distribution-rights review. GitHub secret scanning, push protection and private vulnerability reporting were confirmed enabled. No paid Actions execution is required as acceptance evidence.

No Windows job was run, provider post sent, production release published or main branch merged by this sync. Source synchronization does not close the pending gates above.
