> Current release status and superseding worker transfer policy: [release readiness](FIREVAULT-RELEASE-READINESS.md). This checkpoint preserves historical evidence.

# FireVault checkpoint — December 3, 2026

This is a reproducible local integration checkpoint, not a completed collaborative
content-cloud release. It preserves the live service while providing a clear
handoff for the Rust migration and VM owner.

## Ownership and runtime

| Responsibility                                                  | Current runtime                         | Rust target                       |
| --------------------------------------------------------------- | --------------------------------------- | --------------------------------- |
| Drive discovery, camera import, catalog and ranged media        | Mac Node/Bun service                    | Library service on this Mac       |
| 25 GB uploads, MCP resume and verified finalize                 | Mac Node/Bun service                    | Library transfer service          |
| Notes, classification, shortlist and revisions                  | Node store; Rust compatibility tests    | Rust review core, one writer      |
| Performance evidence validation                                 | Rust release binary called by Node HTTP | Rust library API                  |
| Acquisition, production jobs, publication and provider receipts | Existing VM release                     | Other computer's VM Rust checkout |
| Browser interface                                               | HTML/CSS/JavaScript                     | Remains browser code              |
| Pi                                                              | Optional health/worker target           | Never required for production     |

The VM remains the publication authority. FireVault review decisions do not
approve posts. Neither checkout writes into the other's runtime tree.

## Reproduce the checkpoint

From the repository root after `bun install --frozen-lockfile`:

```sh
bun run firevault:check
```

This requires Node, FFmpeg and Rust 1.100.0 with rustfmt/clippy. It runs serially:
format check, Rust tests, Clippy with warnings denied, release binary build,
FireVault Node integration tests, and diff whitespace validation. It stops on
failure and refuses heavy work above the documented load/swap guardrails.
It does not deploy, publish, modify VM settings or touch production footage.

Cargo on PATH is used first. On this Mac only, the toolchain installed in
`~/Library/Caches/FireVaultRust` is a fallback; the existing T9 toolchain symlinks
are untouched. Install the pinned toolchain on another machine before checking.
No Rust VM-wide tests or deployments are invoked.

The manifest defaults to `outputs/firevault-checkpoint/verification.json`
(subject to CCA_OUTPUTS_ROOT); `--out` selects a different file. It records source
hashes, the exact Rust binary hash, verification time and starting Git HEAD.
Sources must remain unchanged during checks. Build output is ignored by Git;
the source, Cargo lockfile and toolchain pin are the portable checkpoint.
The learning panel must be rebuilt for the destination machine's architecture.

## Established acceptance

- Original footage remains searchable across mounted sources and mirrored VM
  metadata; unavailable sources fail visibly.
- Review grouping reduces visible versions without deleting alternatives.
- Local edits preserve originals; review notes and optimistic revisions persist.
- MCP uploads resume through service restart, reject conflicting IDs/offsets,
  verify full hashes and media validity, and finalize once. Maximum 25 GB.
- A real isolated MP4 traverses upload, retry, ranged playback and persisted review.
- Rust understands the version-1 review store; live state was read without writes.
- The Rust-backed learning report and browser panel distinguish small samples,
  stale metrics and errors; they never declare a causal winner.

## Operational state and recovery

The Mac LaunchAgent is `com.jongan.firevault`; the configured archive is
`/Volumes/Backup HDD`. Runtime metadata is under
`~/Library/Application Support/FireVault`; generated media and upload receipts
are on the archive. Preserve catalog/review state and hidden `.request-*` and
`.resume-*` receipts. These directories are not independently backed up by Git.

Before any service restart, check active uploads, imports and render jobs. A
restart interrupts browser uploads; MCP transfers can resume using their original
request ID. When the archive disconnects, reconnect the same volume; do not create
an internal-disk substitute. Failures must remain visible.

For rollback, restore the previous code/binary and its compatible configuration;
retain current media and receipts. Do not overwrite new provider receipts with an
older backup. No full restore drill has been completed for this checkpoint.

The owner authorized RoadRunners plus other streamers on @clipmagnet69. Posting
and autopilot were re-enabled with the existing daily budget of 15, duplicate,
caption, quality and provider pacing checks. One saved replay scan was resumed.
This configuration does not prove a new successful publication. Provider state
and last verified receipt must be refreshed when reporting production results.

## Remaining release gates, in order

1. Finish Rust catalog/media/transfer APIs using the current fixtures; resolve
   fractional timestamp identity without rounding existing metadata.
2. Add structured source-moment/edit lineage, preferred versions and durable
   editor ownership. Implement browser resume and upload cancel/expiry.
3. Establish a versioned library-to-VM job/artifact interface, then selected-account
   approval bound to exact output bytes and duplicate-safe delivery receipts.
4. Qualify per-user permissions and shared access, physical phone review and an
   actual second-machine editor return. The current workspace trusts the LAN.
5. Connect/qualify missing social destinations and reconcile uncertain provider
   submissions. No unverified submission may authorize deletion or replay.
6. Run exact Rust candidate soak, large-file interruption, backup/restore and
   rollback qualification before replacing the live Node service.

Authoritative companions: [editor contract](FIREVAULT-EDITOR-HANDOFF.md),
[two-machine roadmap](RUST-TWO-MACHINE-ROADMAP.md),
[library design](FIREVAULT-LIBRARY-DESIGN.md), and the VM checkout's existing
`docs/PORT-COMPLETION.md`. Earlier dated counts and settings are historical evidence.

## Camera gate at this checkpoint

The Sony card is now mounted at `/Volumes/256GB`. Its video inventory contains
84 MP4 files totaling 44,248,488,090 bytes. All 84 files now reconcile against verified import receipts with no missing
bytes. The first and last copies also passed a fresh SHA-256 check. The inventory
and reconciliation report are in the FireVault state directory. Preserve card
originals; this archive is not an independent backup.

See [automatic intake and production](FIREVAULT-AUTOMATION.md) for the new drive
intake, resumable VM bridge, bounded cache cleanup and rollout contracts. VM
production supervision is enabled with one pending job and automatic quality
approval. Platform banners must follow source URLs, with creator metadata retained through
transfers. `@clipmagnet69` is only an ordinary creator-tag fallback. These settings do not
prove a new public post; refresh provider receipts before reporting one.

## 2026-12-03: VM stream ownership and network protection

- Local LIVE recording is disabled. Dedicated VM containers own Mason/Jace
  discovery, capture and resumable admission into the existing VM source library.
- Automatic bulk transfers in both directions fail closed without recent
  whole-router quiet evidence. The router collector is not yet configured.
  Bigballer is the SSID; user photos identify eero hardware. Authenticated
  telemetry and LAN/radio measurements are not connected. Eero app data usage
  excludes LAN traffic, so WAN-idle data alone cannot open the gate. Metadata remains available while bulk transfers are held.
- VM finished-edit mirroring uses bounded/rate-limited ranges, durable per-clip
  receipts, source-change detection, restart resume and stable local upload IDs.
  Source originals are excluded; imported VM edits cannot loop back through the
  production uploader. Receipts and original media must be preserved.
- 71 focused FireVault tests pass. VM source/quality tests and a real local-ASR
  review draft are separate evidence in `ClipCaptionAI-Cloud/docs/TIKTOK-LIVE.md`.
- No claim of unattended high-quality publishing: long TikTok captures are being
  qualified after codec failures, the current paid editorial key is rejected,
  and the prior local chapter model failed qualification. Free technical QA and
  manual creative review work; unqualified models must not auto-approve posts.
- These are Node/Bun compatibility workers. Rust adoption must preserve the
  capture/transfer receipts and pass the same recovery and quality contracts.
