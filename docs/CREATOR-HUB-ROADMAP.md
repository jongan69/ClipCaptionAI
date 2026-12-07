# ClipCaptions creator hub — paired delivery roadmap

**Decision (2026-12-07): make all supported footage findable first.** Then make
editing easier and opt-in automation useful. Cross-posting stays a parallel
release lane: it must consume reviewed outputs from the same library and must
not delay organizing footage. This is an overlay on the
[existing MVP ledger](CREATOR-SAAS-MVP.md) and [ticket graph](mvp-tickets.json),
not a new backlog, deploy authorization, or change to the shared release contract.

## Product promise

Download a signed installer. Create or join a workspace. Link only the sources,
devices, and social accounts you choose. New footage arrives in the right
workspace and becomes searchable without manual file sorting. On another
authorized device, preview it, use the original if available, or request an
editable draft. Review one export and its target accounts once; authorized
destinations then deliver independently. Show what each destination actually
did, including inbox delivery, rejection, unknown outcome, and confirmed post.

A source grant never grants publishing, sharing, or permission to send private
media to a cloud processor. Existing FireVault LAN installs remain LAN installs,
not multi-tenant hosted workspaces by implication.

## Shared boundaries

- **FireVault / desktop:** install, pair storage devices, capture file-based
  provenance, archive originals, expose fast previews, organize and search,
  and provide reversible editor handoff. Preserve compatibility with old asset
  and receipt IDs during migration.
- **ClipCaptionAI Cloud:** hosted workspace and entitlement policy, authorized
  live-stream capture, dispatch of eligible cloud processing, official account
  linking, one publishing state machine, and delivery reconciliation.
- **One media contract:** streams, camera cards, watched or contributed folders,
  manual uploads and picker selections converge on a workspace-owned immutable
  asset version. Retain source, revision, bytes, digest, capture interval where
  applicable, companions and observed provider receipt. Edits create derivatives
  with lineage. Do not create different catalogs or release paths per provider.
- **Local/cloud modes:** nominated local storage or explicitly selected private
  hosted storage. Local imports do not silently replicate originals to the VM.
  Collaboration roles separate contributor, viewer/editor, and publisher. Prefer
  scoped expiring links and proxy downloads; no public SMB, no public vault URL,
  and no sharing by guessing an asset ID.

## Ordered work and release gates

| Order | User-visible outcome | Existing ownership / tickets | Acceptance gate |
| --- | --- | --- | --- |
| 1A — Install and ingest | Fresh install opens one **Link Sources** flow, with an offline-safe local archive option. An approved phone drop, camera or card, uploaded file, and authorized live stream reach the same library. | FireVault #31 / MVP-08; FireVault #63 for Photos; Cloud #325–#328 for immutable/resumable intake, #330–#331 for capture continuity, #344–#345 for package and onboarding. | On a clean machine, a second creator installs without terminal setup and links a source. Two unrelated workspaces submit distinct footage; interrupt/restart one large file, submit one duplicate and one changed revision, and verify no lost footage, leaked asset, or duplicate. Document offline and revocation recovery. |
| 1B — Organize and find | Media appears before heavier work finishes; creators see which metadata is known, what was scanned, and why search matched. | FireVault #38/#42/#45/#46 and #34/#35; #59 and #52 for frame/queue blockers. | Capture time + original offset, actual camera/lens/profile where recorded, location/event and creator-supplied or reviewed people tags. Missing stays unknown; no guessing identities from faces. Preserve raw metadata and sidecars, transcribe audio, index timecoded moments, and show browse/preview availability. Run the existing retrieval gate plus live-stream and phone controls. |
| 2A — Collaborate and edit | Workspace members can find, preview, hand off, and return an edit without physically passing storage or losing the original. | FireVault #23, #36/#37; Cloud #333 and #345. | Authorized person on a second device retrieves a proxy or permitted original, returns a revision, and cannot see another workspace. Review references exact source versions, selected ranges and checked export. |
| 2B — Opt-in editing automation | Creator enables rule or prompt to turn accessible source moments into a reviewable draft. | FireVault #36/#37 and Cloud #329/#332/#333. | Default off. Explicit scope, budget and stop controls. Editable captions and recipes, preserved originals, meaningful progress, restart/retry, and manual fallback. Demonstrate camera, stream and mixed briefs without hurting live capture. No automatic publish from an AI draft. |
| Parallel P0 — Distribute | Approve one exact export with selected official destinations, then deliver independently. | Cloud #334, #335–#339 and #355; release proof under #348. | TikTok and YouTube Shorts prioritized within this lane; other destinations enabled only when qualified. No blind resend; a TikTok Inbox receipt is not a public post, a YouTube upload is not verified Shorts placement, and a closed ticket is not provider evidence. Respect provider limits and consent. |
| Release | The workflow can be handed to an unrelated creator, operated and restored without engineering access. | Cloud #342–#348, FireVault #23 / paired release process. | Signed installer, fresh-machine install/uninstall, two-workspace end-to-end proof, archive and receipt restore, verified actual runtime versions and rollback, measured capacity and support handoff. |

## Source-by-source onboarding sequence

1. **iPhone and team pilot:** contributors accept an invite once and save
   selected camera footage to an invited iCloud Drive drop folder or a scoped
   private upload link. Pilot with one real phone photo and one phone movie.
   Confirm capture evidence, original bytes where verifiable, searchable
   readback, and repeat/restart before enabling background work.
2. **Camera and file sources:** qualified local removable media and watched
   folders first. Sony Creators’ Cloud can forward to a scoped Drive folder
   once the camera account is linked. Verify 4K originals and what companions
   actually arrive; do not replace card ingest when the cloud omits metadata.
3. **Existing cloud libraries:** Apple Photos and Google Photos use native or
   provider selection; after selection, intake and processing are automatic.
   Do not market unattended access to an entire Photos library. iCloud Drive
   and Google Drive folder watches are different from Photos pickers.
4. **Live inputs:** preserve continuity and checkpoints for currently
   supported authorized sources. New adapters require separate evidence before
   the UI admits them. Completed capture produces the same source asset as a
   file import, with stream/interval provenance instead of camera tags.

## Status, measurements, and operating rules

- **Current baseline:** the existing production library and Node streaming
  system are distinct from the Apple/Sony/iCloud import pilots, native picker,
  and SQLite queue prototype. Local fixture success does not prove a linked
  customer account, a live ingest, or multi-creator capacity. The native
  one-click release, automated photo processing and verified multi-destination
  live posting are not being claimed here.
- **Measure ingestion first:** source-visible → catalog-visible; catalog →
  first preview; queue age; playable ranges; audio/frame/semantic coverage as
  separate counters with clear denominators. Log offline/unknown/missing
  independently. Measure worst and median/p95 on a real machine, rather than
  promising immediate indexing of a backlog.
- **Measure processing and distribution separately:** creator-approved usable
  drafts, latency and cost, missed footage during saturation, and verified
  destination-specific outcomes. Enforce workspace limits and stop conditions.
- **Coordination:** use the paired existing MVP parent issues (FireVault #23
  and Cloud #321), the shared ticket graph, and existing claims. One file or
  behavior per local-model task, exact base SHA, one independent verification.
  Time checkpoints are not kill timers. Keep git branches review-only until
  repository gates pass. Keep this roadmap byte-identical across repos;
  product roadmap edits are not release-tag or contract changes.

See the [paired architecture audit](ARCHITECTURE-AUDIT-2026-12-07.md) for measured scope, overlap, and retirement rules.
