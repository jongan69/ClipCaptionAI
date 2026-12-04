# Local visual indexing

## Acceptance and rollout

The worker describes existing source-bound previews on this host. It cannot download a model,
send footage to a cloud API, recognize identities, approve edits or publish. Every result remains
an unconfirmed `ai-visual-suggestion` with exact source revision, time and preview reference.
A still describes only its sampled instant; it does not establish the surrounding action.

Enable only after human inspection of representative real frames and blank/dark negative
controls. Require complete structured final answers, no unsupported named identities/venues,
and bounded latency and memory on the deployment host. Model presence alone is insufficient.
The larger 40-query discovery gate remains in `FIREVAULT-PRODUCT-ROADMAP.md`.

## Policy and progress

`~/Library/Application Support/FireVault/visual-indexing-policy.json` is an operator-owned
configuration file. Absence or `enabled: false` disables the worker. A qualified policy contains:

```json
{
  "enabled": false,
  "qualifiedDigest": "0635d9d857d497aeadba3d7d27485746c50554446f9f6ec01ef39788221adbe8",
  "contract": "visible-frame-v1",
  "maxFramesPerDay": 24
}
```

The allowed daily budget is 1–48 attempted frames (UTC day). Errors consume budget. There are
at most two automatic attempts per frame/model/contract; retries wait at least 24 hours.
The worker selects the least-sampled source first so one long episode cannot consume the entire
budget before other available footage receives a description. Existing archive exclusions apply.
`visual-indexing-state.json` retains attempts and failures across restarts. Interrupted work is
shown as failed, not silently successful. Investigate errors before resetting this operator state.

`GET /api/indexing` exposes a `visual` status with phase, message, described and failed counts.
The existing MCP `indexing_status` returns it too. The Moments page displays the same status;
descriptions are searchable through `GET /api/moments?q=...` and MCP `moment_search`.

Work pauses for active render/frame/transcription/preview work, load above 4 or macOS swap
above 5 GiB. Calls use only loopback Ollama, a pinned model digest, one preview below 1 MiB,
bounded context/output, two inference threads, a 120-second deadline and zero model keep-alive.
The native chat adapter rejects truncated, empty and malformed final answers; it never promotes
reasoning text into a description. Model-generated text is untrusted data.

## Durability and failure modes

Moment IDs derive from source ID/revision, frame time, model digest and prompt contract. The
Rust `suggest` action inserts once under the moment-store lock; repeated suggestions return the
existing row without modifying it. This preserves later human corrections even if a process
dies between saving a moment and recording job completion. A changed source invalidates old
descriptions and receives a different moment ID. Missing drives and stale artifacts fail closed.

No source migration is required. Existing moment rows and frame jobs remain compatible. The
new state and policy are separate files; back them up with other FireVault operator state.
Rollback: disable the policy, wait for `visual.phase` to stop describing, then restore the
previous host source and Rust worker. Do not remove original media or existing moment records.

## Verification lanes

Use isolated temporary state to check complete/incomplete provider responses, unavailable or
changed model digest, retry idempotence, human corrections, changed revisions, CPU/swap deferral,
daily budgets and interrupted work. Compile the Rust moment binary and lint touched host files.
The owner resumed focused local regression tests on December 4, 2026. Run
`node --test --test-concurrency=1 tests/firevault-visual-indexer.test.mjs` after building the
Rust moment binary. The focused suite exercises the real Rust store with isolated temporary state.
Real-frame quality, sustained memory behavior and live Files/device behavior are separate gates.

Qualification found that the pinned model may ignore `think: false` and exhaust short output
budgets. Assistant prefill plus a short physical-description prompt produced valid final answers.
Six controls passed manual review: platform/crowd, bottle toast, nightclub, motion-blurred scene,
dark walkway and a synthetic blank image. Real frames took approximately 10–12 seconds. Longer
prompts incorrectly promoted overlay text into event descriptions and were rejected. The pinned
contract deliberately asks for visible physical objects and excludes all written text.

This is a small pilot, not a guarantee of accurate descriptions on every scene. Keep suggestions
unconfirmed, inspect new examples and retain coverage warnings. Speech and owner labels remain
separate evidence. Run the broader cross-episode retrieval gate before claiming semantic-search
readiness or using these suggestions for unattended creative approval.

The model service is reproducible: `bun run firevault:vision-service -- --json` previews configuration;
`--install` registers the user LaunchAgent after verifying no other Ollama listener is active.
It never downloads models or enables indexing. Logs live under `~/Library/Logs/FireVault`.
