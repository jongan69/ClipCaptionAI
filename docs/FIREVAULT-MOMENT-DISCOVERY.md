# Find footage before building an edit

The catalog is the source of file identity. The moment index adds source-bound time ranges,
speech, and evidence-backed descriptions. Neither filenames nor a contact sheet imply that
the entire video has been understood. Missing matches must never be reported as proof that
the footage is absent.

## Acceptance and current scope

- Local speech and visual notes return asset ID, source revision, time range, evidence kind,
  confidence boundary, availability and playback URL.
- Repeated extraction jobs do not duplicate speech search results. Changed/offline sources
  are excluded from current coverage; old annotations remain visibly stale.
- Annotation updates use optimistic revisions. Machine suggestions cannot mark themselves
  editor-confirmed. Names heard in speech never identify a visible person.
- Frames are extracted on the archive host, with content hashes, actual presentation timestamps,
  320×180 previews and optional full-resolution PNGs. Masters remain unchanged.
- Background work is serial, bounded by a daily asset budget, storage reserve and CPU/render
  availability. It never starts cloud transfers or paid model calls.

The current search is keyword matching across notes and transcripts, not embedding search or
exhaustive visual recognition. Frame sampling can miss a brief action. Inspect surrounding
video and request denser frames before making an editorial claim.

Machine speech is not a verified quotation. Search omits invalid/zero-length intervals and
flags phrases repeated three or more times as possible recognition loops. The original worker
report retains those segments for diagnosis. Review surrounding audio before choosing cut points.

## Agent workflow

For team annotation, open **Exact frames and source timecodes → Describe this moment** in the
web view. Set the actual interval, description, tags, known people/location and story role.
Confirmation is explicit; saving a note does not grant publishing approval. The source remains
unchanged and the note is searchable immediately. Reopening the page preserves saved notes.

1. `library_search` locates the source by episode, filename or existing catalog filters.
2. `asset_read` supplies the current identity. `moment_search` searches indexed content;
   `indexing_status` and `frame_jobs` show the remaining coverage.
3. `frame_create` requests chronological or dense samples. Use the same requestId for retries
   of the same payload. `transcribe: true` uses the local English Whisper model.
4. Inspect retrieved frames. Save observations using `moment_update`, evidence kind
   `ai-visual-suggestion`, `confirmed: false`, and revision 0 for a new UUID. Cite the frame
   URL and time. Use only the observed interval; a still does not establish a whole scene.
5. Build a sequence from setup, action, reaction, payoff and context. Open the surrounding
   source range before selecting edit boundaries. Retain source IDs/revisions in the handoff.
6. Use the existing edit-plan/confirmation workflow. Search/annotation never approves a
   render, social post, or deletion. Existing publishing approval and receipt rules still apply.

## HTTP without a browser

Read-only discovery requires no master download:

```sh
curl --fail 'http://192.168.4.20:8788/api/moments?q=pool'
curl --fail 'http://192.168.4.20:8788/api/indexing'
curl --fail 'http://192.168.4.20:8788/api/frame-jobs'
```

Frame jobs return artifact paths under `/frames/<job-id>/`. Prefix them with the same origin.
Source playback uses `/media/<asset-id>#t=<start>,<end>`. Mutations use the existing
`x-firevault-token` obtained from `/api/library`; never persist that token in source control.
POST `/api/frame-jobs` accepts `{assetId, identity, requestId, times, fullResolution, transcribe}`
and optional `range: {start, end}` (absolute seconds, at most 1800 seconds). Every requested frame
must be inside that range. Speech offsets are converted back to absolute source time.
POST `/api/moments` accepts the complete `moment_update` MCP schema. Conflicting annotation
revisions require a fresh read, not a blind overwrite.

## Operations and recovery

Policy lives outside Git at `~/Library/Application Support/FireVault/indexing-policy.json`:

```json
{"enabled": true, "maxAssetsPerDay": 12, "sampleCount": 12, "maxDurationSeconds": 900}
```

The service reads policy on each minute tick. Set enabled false to stop new automatic work;
already-running jobs finish. Priority asset ID is optional. Initial automatic scope is curated
episode Finals plus camera imports and uploads. Original raw archive footage remains accessible
for explicit frame requests, but is not silently claimed as indexed.

Long recordings are indexed in bounded ranges; `maxDurationSeconds` is the range length, not a
source-length exclusion. The legacy `maxAssetsPerDay` field bounds jobs, including segments.
Completed speech ranges persist; frame-only or failed-transcript jobs never count as speech
coverage. `scope: "curated"` expands processing from intake to all curated local catalog sources.
Failed jobs remain visible; retry the missing range with a new request ID after fixing its cause.
Service restarts preserve queued jobs and completed ranges, but mark interrupted running jobs
failed to avoid silently launching duplicate/orphan workers. No deletion of partial artifacts.

Repeated ranges can reuse an earlier source SHA-256 only when device, inode, byte count, mtime
and ctime (including nanoseconds) still match. Reports distinguish `fresh` hashing from
`cached-stat-match`. This is an indexing optimization, not a fresh bit-rot/backup verification;
destructive cleanup must continue to use its independent verified-copy policy.

The job UI shows extraction percentage separately from hashing/transcription phases, whose
completion percentage is not known. Source/model errors remain visible. Indexing should be
paused during disk maintenance when it competes with interactive work.

## Qualification and rollout

Build Rust bins serially; run targeted syntax/Clippy/ESLint checks and manual fixture loopbacks.
The host invokes optimized binaries; build them before deployment:

```sh
cargo build --manifest-path rust/firevault/Cargo.toml --release --offline -j 1 \
  --bin firevault-files --bin firevault-frames --bin firevault-moments --bin firevault-sharing
```

Automated project tests remain paused. Verify retrieval, stale-revision rejection, suggestion
labels and transcript search on a loopback candidate before restarting the LAN service.
Preserve state backups; rollback host code without touching original media. Physical iPhone
Files access and historical YouTube experiment evidence are separate acceptance lanes.

## Context prompts and local speech analysis

`GET /api/moments?q=<detail prompt>` now ranks adjacent transcript passages (up to 25 seconds unless an original segment itself is longer), strips common request words, handles a small explicit word-variant map, and exposes matched/unmatched terms. Quoted phrases require literal evidence. Results retain exact original segments plus bounded surrounding timecodes. This is grounded lexical retrieval, not an embedding model or proof that unindexed footage is absent.

The serial local speech analyzer enriches completed, current-source passages with topic summaries and search tags using the already qualified Qwen3-VL 2B model. Every accepted analysis must include verbatim supporting quotes from the supplied transcript. Summaries remain unconfirmed AI interpretations; spoken names do not establish visible identities. Model failures, interrupted work and source changes stay explicit. It never uses paid APIs or approves publication.

`/api/indexing` includes `speechAnalysis` readiness/failures; `/api/moments` includes `speechAnalysis`, `transcriptSegments`, `contextStart`, `contextEnd` and `relevance` on applicable matches. Existing MCP `moment_search` returns the same evidence. The UI exposes the summary, supporting quotes and uncertainty beside watch/context/draft links.

Background transcription retains serial CPU/render guards and successful-range resumption. The maximum configurable daily job allowance is now 288; a job may cover a segment rather than a whole asset. Local AI speech analysis has a separate 96-passage/day bound and yields to media workers. These budgets are capacity limits, not promises of completion; the 14k-plus-source archive takes sustained background processing. No-match claims must include coverage. Exact semantic paraphrases absent from summaries, tags or speech may still require broader queries or manual indexing.
