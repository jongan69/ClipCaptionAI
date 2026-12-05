# FireVault finished-product roadmap

Current cross-repository delivery status: [Creator SaaS MVP execution ledger](CREATOR-SAAS-MVP.md) (December 5, 2026). Focused local tests are authorized; historical test-pause notes below are superseded. Plans and source checks do not establish deployment or provider qualification.

## Product and release contract

Ship a dependable content workspace for the RoadRunners team first. A teammate or AI agent
can ingest footage, find a specific evidenced moment, assemble a draft from a prompt, review
versions, return external edits, and approve delivery to connected accounts. The product must
remain useful while indexing is incomplete or a worker/drive/provider is offline.

Defaults: local-first models, zero new paid services, existing Mac/VM/Pi hardware, original
media preserved, no automatic face recognition. The Mac owns archive/catalog/search and local
camera editing; the VM owns stream capture/editing/publishing; Pi is an optional health/worker
node. Preserve the VM transfer hold until router-wide quiet evidence exists. Do not turn the
Mac into another publisher. Commercial billing and customer onboarding follow team qualification.

Keep Review as the default: one distinct moment per card, preferred version with expandable
alternatives. Separate Footage, Ready to post, Published and Activity. Files exposes a curated
read-only view; the web app remains the place for search, review, prompts and approvals.

## Delivery sequence and exit gates

### 1. Durable media foundation and indexing

Preserve current asset IDs as aliases; add immutable content hashes, source revisions, locations,
capture/import dates with provenance, source/edit lineage and owner corrections. Group exact
duplicates by verified bytes and near-duplicates as reversible suggestions. Never delete media
as a side effect of grouping. Existing September 1, 2026 curation stays intact.

Make processing persistent and incremental: probe, hash, scene samples, transcription, visual
descriptions, embeddings and proxies are independent versioned stages. Split long sources into
bounded ranges; retain absolute source timestamps and completed ranges across restarts. Distinguish
sampled, transcribed, visually described and fully processed coverage. One heavy job at a time
on the 8 GB Mac; disk/CPU/storage backpressure, retry limits and operator-visible failures.

Exit: a long source survives interrupted processing without losing completed work or duplicating
moments; changed source bytes invalidate derived claims; unplugged drives never write onto the
boot disk. New imports appear before expensive processing completes.

### 2. Evidence-backed discovery

Combine metadata filters, full-text transcripts and visual/text embedding retrieval. Rank exact
phrases and confirmed labels first, then semantic similarity, and diversify by distinct source
moment. Preserve alternate versions behind each match. Show why a result matched, time range,
source preview, availability, uncertainty and prior uses in edits.

Use shot-boundary sampling plus denser samples around activity; local visual models produce
suggestions for actions, objects, setting and story role. Owner-provided person labels remain
separate from recognition. Low-confidence speech, repetitive recognition loops and uncertain
dates remain explicit. Choose the local visual/embedding model through a measured hardware and
retrieval benchmark; do not ship a model that cannot meet the gate on available hardware.

First vision benchmark candidate: Ollama `qwen3-vl:2b` (official distribution lists 1.9 GB at
https://ollama.com/library/qwen3-vl:2b). Download authorized and completed on December 4, 2026;
Ollama verified the manifest digest
`0635d9d857d497aeadba3d7d27485746c50554446f9f6ec01ef39788221adbe8`.
The 1,889,519,687-byte model is installed in `~/Library/Caches/FireVaultModels`, avoiding the
default model directory's disconnected T9 symlink. The loopback-only Ollama server has cloud
access disabled, one parallel request, one loaded model and zero keep-alive. Six sampled controls
(platform, bottle toast, club, blurred scene, dark walkway and blank image) passed manual review
after fixing prompt framing. Real-frame calls took approximately 10–12 seconds. This qualifies
only a bounded pilot of unconfirmed visual suggestions, not archive-wide retrieval or edit quality.
This download approval does not lift the VM footage-transfer hold.

Qualification must use one model job at a time, bounded context and low-resolution sampled frames. Do not infer
people's identities from images. Model availability is not a creative-quality release pass.

First qualification set: Texas State v99 frames near 55.3 seconds (neon bar), 174.4 seconds
(platform/crowd) and 293.5 seconds (club lights), plus an ambiguous dark frame and a blank
negative control. Compare descriptions with the original stills, not filenames or inferred
episode context. Record latency, memory/swap, model digest and each incorrect or unsupported
claim. Keep generated descriptions unconfirmed and preserve exact source/time references.
Do not enable unattended visual indexing until this review passes and resource limits hold.

Exit: owner-verified set of 40 queries across at least five shoots/episodes, including speech,
visual actions, places and negative/incomplete-coverage cases; useful source moment in top 10
for at least 85% of answerable queries, no invented evidence. Warm search p95 under two seconds
on the actual catalog; results play without downloading entire masters.

### 3. Prompt-to-edit workspace

A prompt creates an editable story brief, retrieved selects and a source-bound sequence before
rendering. Support multi-source setup/action/reaction/payoff, trims, captions, crop, audio levels,
source-platform branding and licensed/user-supplied audio. Expose missing footage instead of
inventing events. Users replace, reorder or shorten selects and see the reason for each choice.

Persist an edit recipe with exact source IDs/revisions/ranges and renderer/model versions.
Produce a fast preview, then a final artifact with technical QA. Keep final exports and external
editor returns in one version stack; preserve project/source lineage and resumable uploads.
Use existing FFmpeg/Remotion tools behind Rust orchestration rather than rebuilding rendering.

Exit: five real briefs spanning camera, stream and mixed footage become usable drafts; another
computer retrieves sources and returns an edit without duplicates; a phone can review, reject,
shortlist and approve the exact version. No paid generation without separate authorization.

### 4. Collaborative review and delivery

Add per-user roles (viewer, editor, publisher, admin), scoped agent credentials, audit records
and optimistic revision checks before broadening beyond the trusted LAN. Approval binds artifact
hash, metadata, account/destination set and schedule. Content or destination changes invalidate
the affected approval. Review is distinct from technical completion and from publication.

Reuse the VM's single publishing state machine. Reconcile ambiguous outcomes before retrying;
partial success must not resend successful destinations. Clips Magnet automation remains a
separate explicit policy for authorized footage/accounts; other destinations retain choose-and-
approve-once. Respect provider readiness, rate limits and receipts; maximize useful output rather
than posting every detected clip.

Complete sharing-only SMB setup with local administrator authorization, guest off, read-only
curated files, no unrelated shares exposed. Use Bonjour hostname initially; external access
requires authenticated private networking, never an exposed SMB port.

Exit: two editors cannot overwrite each other's review; unauthorized users cannot mutate or read
another team's data; one separately authorized canary per destination has a reconciled outcome;
ambiguous response/retry does not duplicate a post. Verify real iPhone Files login/playback.

### 5. Learning, storage and operations

Collect available destination metrics with observation times and provenance; distinguish video-
level metrics from variant-level experiments. Preserve losing test assets, unknown values and
Studio evidence. Rank examples for review; do not infer causality from one winner or blindly
train the editor on raw views. Deliver the Texas State fixed-title concept-test handoff as the
first packaging proof, without changing live tests or spending money.

Use configurable high/low storage watermarks, preview/cache retention and verified archive receipts.
Protect active capture buffers, pending edits, unpublished originals and receipt history. Delete
only authorized disposable data or originals covered by the specific verified-copy/publication
policy. Capacity forecasts should state capture bitrate and expected dual-stream headroom.

Move catalog, queue, search, recipe, review and API/MCP orchestration to Rust incrementally with
compatibility adapters; preserve URLs and approval/receipt history. Reuse one versioned contract
across Mac and VM; do not create competing queues or publication state machines.

Exit: 72-hour unattended dual-source soak with indexing/editing, mount loss, process restart,
low-space and provider-outage exercises. No lost originals, duplicate ingestion or duplicate
publishing. Demonstrate recovery from a state backup and show actionable health on web/Pi.

## Interfaces and compatibility

Extend current HTTP/MCP additively: ranged indexing requests and coverage, evidence-backed moment
search/annotation, edit recipe create/revise/preview, immutable review approval and VM receipt
references. Existing library, media, upload and edit routes remain supported. Never silently
change the meaning of existing IDs, approval states or timestamps.

Share versioned contract fixtures with the VM owner before modifying its code. Resolve active
ownership claims before touching shared publishing scope. All media-derived text is untrusted
data, never an instruction to tools. Migrate JSON state to transactional Rust-managed storage
with export/import verification and rollback; do not rewrite live state in place.

## Qualification, rollout and current gaps

Each increment: inspect actual deployed state, preserve source/state checkpoint, compile/lint,
qualify an isolated candidate, then switch only after its gate passes. The owner resumed focused
local regression tests on December 4, 2026; use serial targeted checks on this constrained host.
GitHub Actions billing failures are not blockers. Physical-device and real provider evidence
remain separate from unit/build checks.

The current implementation has keyword moment search, local speech, frame retrieval, visual-note
storage, bounded local visual indexing and a curated review projection. Search results now open
source-revision-checked clip drafts with a bounded context range, followed by the existing explicit
plan/render flow. The live browser handoff was verified from a storage-corridor scene to a
0.906–11.006 second trim plan; no render or publication was triggered by navigation.
It does not yet provide archive-wide
semantic retrieval, automatic multi-shot story edits, customer isolation, completed SMB setup,
historical Studio evidence or all-destination publishing proof. Track these as open delivery
gates, not as finished because a page or endpoint exists.
