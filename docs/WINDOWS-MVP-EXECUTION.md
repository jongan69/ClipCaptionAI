# Windows local-model execution contract

Start with [the ticket queue](WINDOWS-MVP-QUEUE.md) and its machine-readable
[`mvp-tickets.json`](mvp-tickets.json). Parent: Cloud issue #321. This is an execution
handoff, not an installed automation; no Windows agent or worker is started by it.

## Copy/paste prompt for Windows Codex

```text
Execute the creator SaaS MVP queue across jongan69/clipcaptionai-cloud and
jongan69/ClipCaptionAI. Use WSL2 and the existing approved local-model environment.
Locate both owned checkouts, inspect status and preserve all dirty/untracked source
before changing branches. Do not commit secrets, footage, models or runtime state.
Fetch actual origin/main in both repositories. Read each AGENTS.md, the shared
CREATOR-SAAS-MVP.md, WINDOWS-MVP-EXECUTION.md, WINDOWS-MVP-QUEUE.md and
mvp-tickets.json, plus current claims in Cloud #302 and FireVault #23.

Begin at MVP-01. Work on one dependency-eligible ticket at a time, in manifest
queue order (FV-FIND-01 immediately follows MVP-01). Read its live issue and dependencies; closed status alone is not proof.
Record exact file/symbol claim and both base SHAs before edits. Do not touch the
active public/publish/history.mjs C17 claim without a recorded handoff.

Use local models for bounded implementation and review. Choose a model that fits
available RAM/VRAM; do not assume an installed model is qualified. Preserve the
existing processing worker's editing mode and pause compute admission during heavy
builds. Start with one heavy process; benchmark before increasing concurrency.
Model inability is not permission to weaken types, tests, access or acceptance.

For each ticket: inspect existing implementation, write a short acceptance/failure
plan, reproduce relevant failures with the cheapest tests, implement the smallest
fix and run affected checks. New backend ownership targets Rust; preserve working
Node/Bun bridges until parity is proven. Use pinned toolchains, locked dependencies,
Bun for Node work and installation configuration instead of personal paths/accounts.
Do not replace existing queues, publisher or catalog with parallel mechanisms.

If a ticket is too large for a reliable focused PR, split it into linked child
issues with bounded paths and acceptance. Keep the parent open until every child
and original acceptance condition is satisfied. Preserve dependencies in the queue.

Commit reviewed source and open a bounded PR targeting main in the owning repo;
link companion PRs for shared changes. Do not push directly to main. Run an
independent standards/spec review in a separate context; record findings and fixes.
A second model agreeing is not sufficient: inspect actual diff and test evidence.
Merge only when repository policy and required review permit it. Never bypass
branch protection, use admin merge or force-push. GitHub Actions failures are not
a paid release gate; retain local verification and security checks.

Update the live issue and both execution ledgers with base/head SHAs, exact
commands/results, PR links, migration/rollback and remaining gaps. Distinguish
implemented, locally verified, reviewed/merged, deployed and operationally qualified.
Close local tickets only after acceptance and reviewed integration; gated tickets
remain open until the required external evidence exists. Fetch both main refs again
before selecting the next ticket; do not build dependent work on unmerged code.

When blocked by credentials, official provider access, current transfer permits,
real hardware, spending, reviewer availability or live deployment, record the exact
blocker and next action. Continue the earliest independent eligible ticket. Never
skip a dependency, invent a receipt, replay the original uncertain TikTok send,
change infrastructure, delete production media, or spend credits to unblock yourself.

Stop with a concise handoff when no eligible work remains. Do not claim the SaaS
MVP finished until MVP-34's complete two-creator, recovery, provider, storage and
capacity evidence is accepted. Your task is to execute and document the queue;
this prompt alone does not authorize real social posts or production cutovers.
```

## Local setup and checkpoints

- GitHub CLI must be authenticated locally with access to both repos. Never paste a
  token into a prompt or commit a worker config. Missing access is a setup blocker.
- Record Node/Bun, Rust, FFmpeg, GPU driver and local model versions in ticket 01.
  Derive commands from repository manifests; unsupported dependencies are not a pass.
- Keep checkout locations configurable. Read-only discovery may use
  `gh repo view jongan69/ClipCaptionAI` and `gh repo view jongan69/clipcaptionai-cloud`.
- Fetch with `git fetch origin refs/heads/main:refs/remotes/origin/main`. Never
  switch a dirty checkout; use a preserved checkpoint and clean worktree. Temporary
  task branches are permitted for protected PRs; main remains canonical. Delete only
  merged task branches after confirming recovery refs and remote integration.
- Source branches may be newer than the deployed paired tag. `--candidate` only
  checks compatibility. Never move an immutable content tag to bless a new commit.

Read a ticket with `gh issue view NUMBER --repo OWNER/REPO --comments`. Use its
actual URL from the manifest, not a guessed issue number. Mark dependency satisfaction
only after verifying acceptance evidence and that its code is on current main.

## Progress and result record

Each issue update must contain: machine/model; both base SHAs; claimed paths;
implementation SHA and PR; test command/exit status; sanitized evidence location;
review findings; migration and rollback; deployment/operational status; next step.
For blocked work include the external action and which independent ticket was selected.
Store durable source-level reports under docs/readiness/; private recordings and raw
receipts stay outside Git. A rejected or unavailable provider remains explicit in UI.

## Final acceptance boundary

The pipeline must support scoped workspaces, local-original availability, immutable
assets, bounded capture, resumable transfers, recoverable jobs, usable edit review,
correct approval/receipt handling and tested restore. Fifty creators and 25 streams
are workload targets, not guaranteed service levels. The final ticket also requires
actual authorized provider results and workload evidence; local-model completion of
source work alone cannot close it. No public sale-readiness claim before these gates.
