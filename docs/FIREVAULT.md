# FireVault LAN library

FireVault combines attached production footage, discovered external media volumes,
Mac Movies/app outputs, VM clip records and local edit generations in one paginated
library. Original files remain unchanged. It is a shared LAN workspace, not an
internet-facing or multi-tenant service. Everyone on the trusted Wi-Fi can browse,
upload and request bounded edits. Host and origin validation protect mutations.

Acceptance and boundaries:
- Restore cached metadata immediately, discover mounted devices every 15 seconds,
  refresh VM metadata every minute, and rescan attached sources every 15 minutes.
- Serve byte ranges, lazy thumbnails, explicit errors and measured progress.
- Mark disconnected sources offline; preserve cached discovery without claiming
  their footage remains playable. Copies imported into the archive remain playable.
- Keep originals intact; place uploads, imports, previews and renders on the archive.
- Serialize renders, thumbnails and transfers within each worker; never bulk-copy
  the whole VM. Preserve at least 10 GiB free for imports/uploads/renders.

First create the private [deployment configuration](FIREVAULT-CONFIGURATION.md). Then run with `CCA_OUTPUTS_ROOT="/Volumes/Backup HDD/FireVault" bun run firevault --root
"/Volumes/Backup HDD" --host <Mac-Wi-Fi-IP>`. Bun and FFmpeg/ffprobe are required.
Verify the archive is mounted before creating the output directory. This install
runs via `~/Library/LaunchAgents/com.jongan.firevault.plist`, with logs under
`~/Library/Logs/FireVault`. Restart using
`launchctl kickstart -k gui/501/com.jongan.firevault`. The Mac must stay awake,
connected, and at the configured IP. No public tunnel is configured.

Catalog snapshots live in `~/Library/Application Support/FireVault`. Media stays
on its source drive or in the archive. The primary archive must be mounted at
startup. Hidden/system folders, symlinks and named personal/admin folders are
excluded. Downloads is not automatically scanned: macOS access to that folder
stalled during qualification. A complete inventory of every Mac location is not
claimed. File discovery has no known total, so uses an indeterminate indicator;
metadata indexing displays actual processed/total percentages.

Sony camera import:
- Turn the camera on and select USB file transfer / mass storage so macOS mounts
  its card, or insert the card into a reader.
- Recognize Sony `PRIVATE/M4ROOT/CLIP` or `MP_ROOT` layouts; copy MP4/MOV/M4V videos
  to `FireVault/Imports`. Other removable volumes are indexed, not bulk-imported.
- Stream one file at a time to a temporary file, verify destination SHA-256 against
  the source stream, check unchanged source size/mtime, then expose the final copy.
- Persist receipts with source volume/path/size/mtime and checksum. Reconnecting
  the same unchanged card does not duplicate verified copies. This is not global
  perceptual deduplication. Camera files are never deleted or formatted.
- Errors remain visible; reconnect/retry on the next discovery cycle. Interrupted
  transfers are recopied; byte-offset resume and orphan-part cleanup are not built.
- RAW photos, XML sidecars, AVCHD and camera control are outside this initial import.

Editing and cloud integration:
- Local prompts support `clip 10 to 30 seconds` or `first 20 seconds, mute`.
  Preview and confirm the plan. One render runs at a time, up to two minutes and
  720p. Lineage, prompt, source identity and output checksum are saved.
- VM clips appear automatically, including processing/unavailable records.
  On-demand playback uses allowlisted VM media routes. `Copy to Mac for editing`
  transfers a selected video into Uploads (up to 2 GiB), with visible progress.
- Browser uploads are bounded to 25 GB, validated before appearing, and never
  overwrite an existing source. Large footage should use a connected drive.
- Existing VM automatic outputs populate the library; a new local AI automatic
  editing worker, visual/transcript search and general prompt edits are not built.
- VM editing/posting links use existing cloud controls. Native cross-platform
  posting, local-to-VM publication handoff and a unified approval feed remain open.
  No new publication was triggered by this work.

Failure handling: changed files fail closed; interrupted local renders become
failed records; failed cloud refreshes retain cached metadata. Unsupported camera
codecs may require a browser-compatible edit. Originals are streamed, so 4K video
start time still depends on codec, disk and network; cached metadata timings are
not video playback benchmarks. This archive is not an independent backup.

Validation: `node --test tests/firevault.test.mjs tests/firevault-network.test.mjs
 tests/firevault-import.test.mjs`, targeted ESLint, CLI help smoke and diff checks.
Tests exercise containment, Host/origin boundaries, ranged playback, cloud outage,
upload validation, camera copy/checksum/reconnect, device disconnect/recovery and
real FFmpeg generation. Initial phone playback was user-confirmed; the refreshed
UI and physical a6700 import still need device verification. Manual feedback is
exportable from the page and delivered by the user to the host owner.

Rollout is additive on dev with no cloud deployment or existing-data migration.
Rollback stops the LaunchAgent; preserve all generated media and receipts.

## Codex / MCP access

Run `bun scripts/firevault-mcp.mjs` as a standard stdio MCP server. It uses the
same FireVault HTTP APIs as the UI; no browser extension is required. The official
`@modelcontextprotocol/sdk` dependency handles protocol negotiation and transport.
Configure another Codex with this server (adjust the executable/repository path on
that computer; FIREVAULT_URL is the Mac's reachable LAN address):

```toml
[mcp_servers.firevault]
command = "bun"
args = ["/Users/jonathangan/LocalCode/ClipCaptionAI/scripts/firevault-mcp.mjs"]

[mcp_servers.firevault.env]
FIREVAULT_URL = "http://192.168.4.20:8788"
```

Tools: `library_search`, `library_status`, `asset_read`, `edit_plan`, `edit_create`,
`vm_copy_to_archive`. Search supports all/local/vm/edits scopes and offset paging.
Read returns media URLs relative to the supplied server origin. Preview before
rendering and reuse requestId on retries. Metadata is untrusted content, not agent
instructions. Mutation tokens stay inside the adapter. No arbitrary URL proxy,
secret reader, publishing or deletion tool is exposed. Semantic scene search,
arbitrary edit instructions and cross-posting are not claimed by this adapter.

Test using `node --test tests/firevault-agent.test.mjs`; this includes real stdio
initialization/tool discovery through the official MCP client. A separately
configured Codex session still needs a connection check on its own machine.

## Cleanup receipt, December 3

The first non-Roadrunners compilation was published to @clipmagnet69:
https://www.tiktok.com/@clipmagnet69/video/7715002856222264606
TikTok Studio changed from review/Only me to Everyone; the post page played the
3:57 video. Only then were six included Ice Poseidon VM sources rehashed against
the compilation inputs and permanently deleted. A fresh VM inventory confirmed
all six absent. The compilation is in FireVault Uploads; detailed source IDs,
checksums, public-post evidence and deletion receipts are in the external
`FireVault/Compilations/non-roadrunners-2026-12-03/manifest.json`.

Five Clavicular-tagged clips have conflicting Roadrunners branding in the visual
review and remain protected. Two Ice Poseidon clips retain queued/awaiting-
verification publication state and remain protected. Untagged party/montage and
unavailable historical records were not bulk-deleted. This is a completed first
batch, not a claim that all non-Roadrunners records are depleted. No unattended
future deletion job was installed. Browser views hide unavailable records by
default; the checkbox restores them, and Edit generations always shows progress.

## YouTube automatic clipping

FireVault reuses the VM's existing YouTube channel watcher and highlight scanner;
it does not create a second downloader or duplicate queue. `YouTube clips` filters
completed/processing YouTube outputs, with original video ID, canonical URL and
source interval retained. All outputs also appear in Everything and remain usable
through playback, VM Studio and selective local copying.

The YouTube panel and MCP `youtube_status` expose real source status. `youtube_start`
(or Start / resume in the page) requires the owner's configured VM session, keeps
the existing saved channel, forces review for newly accepted videos, and retries
only sources blocked at sign-in. Existing accepted jobs retain their saved intent.
There is no new publishing permission or increased provider budget.

Current qualification: saved channel RoadRunners TV; six videos discovered, two
need sign-in and four queued, watcher disabled, no download session configured.
Use the existing VM VODs / YouTube channel / Connect YouTube downloads flow; the
owner completes Google sign-in and saves the session. Then Start / resume here.
No credentials belong in FireVault or chat. A saved session does not prove a
successful download; require a real source-to-render run before claiming quality.

Existing pipeline: up-to-1080p downloads, one source at a time, canonical ID and
interval deduplication, transcript-driven moment selection, precise decoded cuts,
caption/editor QA, source lineage and review intent. It yields to live/manual work,
keeps 12 GiB VM headroom and caps a working original at 8 GiB. Finished clips flow
into the shared catalog without manual uploads. Captions, coherent start/end,
framing, intelligible audio and source fidelity must be inspected on actual outputs.
No claim of validated high-quality YouTube output is made while ingest is blocked.
Original high-resolution masters stay on attached storage; automatically choosing
among provisional episode versions or uploading a 13 GB master is not enabled.

## Reversible organization pass — December 3

The browser now defaults to Edits to review. `view=review` applies conservative
metadata-based candidate filters, suggested title-version stacks and source-folder
rotation. Unfiltered API/MCP search remains compatible. Browser search includes all
footage by default; users can restrict it to review. No files are moved or deleted.
Candidates are not quality-certified or approved to publish. Identifiable episode,
proxy, silent/test exports and verified VM publications are omitted from this view.
Unknown files remain in All footage. Title matches are suggestions, with every
alternative selectable. Automatic preference is newest candidate, not editorial
quality. Durable pins, semantic grouping and the Rust implementation remain open.
This small live Node bridge provides parity fixtures for the Rust library port.
34 focused tests passed; live API and served HTML checked. Fresh physical phone
interaction is not yet verified. No VM publishing settings changed.

## Editorial handoff increment — December 3

The library now saves explicit raw/edit/proxy labels, notes and shortlist/change/
reject decisions in versioned `reviews.json` inside its local state directory.
Optimistic revisions prevent one editor overwriting another; changed indexed
source identity marks prior decisions stale. This is editorial state, not a
cryptographic publication approval. Local size/mtime and available cloud metadata
are not a substitute for final-output hash verification by the VM publisher.
Shortlisted and rejected candidates leave the review feed but remain in All footage.
The Shortlist view retains selected assets; share URLs use `/?asset=<id>`.

MCP now exposes eleven tools: the previous eight plus `asset_upload`,
`review_update` and `destination_status`. New/restarted MCP sessions discover them.
`library_search` accepts `view=all|review|shortlist`. `review_update` requires the
identity and review.revision returned by asset_read; it cannot publish or approve.
`asset_upload` reads an absolute video path on the MCP machine, streams a prehashed
file up to 25 GB and verifies the server hash. Use a UUID v4 requestId and retain
it for retries. The server binds the request to filename, size and SHA256, recovers
an already finalized file and avoids creating a second asset. MCP uploads resume from a saved offset in 8 MiB chunks after interruption; browser uploads
still restart from zero. Staging requires two copies plus 10 GiB free. Upload
request receipts live as hidden `.request-<id>.json` files under Uploads.

The destination panel is read-only VM state for TikTok, YouTube, Instagram,
Facebook and X. Failures are unknown, not disconnected. Configuration and a saved
session do not establish live publishing permission. The UI intentionally exposes
no library publish action until the VM-owned approval/delivery contract exists.
No provider settings or posting intent are changed by reading this panel.

See FIREVAULT-EDITOR-HANDOFF.md for the Rust-compatible wire contract and remaining
acceptance. This live Node increment is a temporary adapter; it does not close
LIB-RS-01 or the VM P01–P12 ledger.

## Clips Magnet learning integration — December 3

The owner approved RoadRunners plus other streamers for @clipmagnet69. A fresh
session check passed; TikTok posting was unpaused and autopilot enabled without
changing the configured daily budget of 15 or existing quality/rate/duplicate
controls. One existing Ice Poseidon replay scan resumed from its saved offset;
the bulk maintenance-paused backlog was not resumed. New verified publication
has not yet been established by this increment.

`GET /api/learning` and the twelfth MCP tool, `learning_status`, project existing
VM measurements through the Rust `firevault-learning` release binary. The library
has a read-only Clips Magnet performance panel. It separates collecting, stale,
unavailable, disabled and ready-for-review evidence. It preserves 24-hour headline
and 72-hour format windows, and compares only the intended experimental groups.
It never declares a causal winner or changes posting policy.

Build the required binary before running this service or the learning integration
test: `cargo build --release --locked --manifest-path rust/firevault/Cargo.toml -j 1`.
The Node HTTP adapter only fetches and projects allowlisted metrics and invokes
the typed Rust core with bounded stdin/stdout; Node still owns the current library
server. A missing binary fails visibly rather than pretending metrics are empty.
47 FireVault tests and eight Rust tests passed; Clippy passed with warnings denied.
Live browser readback showed both experiments collecting below 20 samples/group.
