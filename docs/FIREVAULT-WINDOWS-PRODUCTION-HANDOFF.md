# Windows processing activation

The Mac remains the source and catalog authority. Connect drives to the Mac; the existing verified-ingestion process imports originals. The host reconciles committed catalog revisions into durable jobs. Windows never changes original media, human reviews or posting receipts.

## Host contract

Production uses the existing v1 protocol at `https://192.168.4.20:8790/api/worker/v1`. The earlier port 8789 remains the cached-source experimental pilot. Use the existing pinned CA and private worker token. Do not copy the token into documentation or chat. Check `/api/workers` and `/workers.html` on the FireVault web port 8788 to confirm the production listener is live before changing Windows startup.

Quality capability must be `firevault-quality/1`. Port 8790 rejects `windows-luma-preview/1`: that sampler used different short-clip timing and dark-area thresholds. Implement the exact algorithm in `rust/firevault/src/bin/firevault-quality.rs`: RGB24 320x180 samples at min(duration*fraction,max(duration-1,0)) for fractions 0.1,0.5,0.9; Rec.709 luma weights; dark pixel <8; bright pixel >247; large-dark-areas when any dark fraction >0.25; large-bright-areas when any bright fraction >0.10. Include algorithmVersion 1 and exact transfer/profile flags. Keep unknown picture profiles unknown. Canonical screening is not whole-clip approval or automatic grading.

Claim advertises one CPU slot and zero GPU slots. Preserve all existing bounded cache, editing holds, source hashes, range resume, lease and receipt safeguards. Do not enable GPU workloads just because an RTX is installed.

Media requires a current lease, X-Lease-Id, X-Attempt, a strong quoted If-Match checksum, and explicit ranges <=256 KiB. Current host cap is 256 KiB/s aggregate; follow the lower host/local cap. Worker transfers use either fresh router-wide quiet measurements or an explicit owner-confirmed no-streams window lasting at most two hours. Inspect `/api/worker/v1/transfer-state`: operator mode has measurement=null, streaming=false and a future expiresAt. Pause at `/workers.html` when streams start; expired or malformed confirmation holds. Windows must never renew owner confirmation automatically. VM bulk offloads retain their separate telemetry gate. Cached sources can still run. On 423, hold and heartbeat; on 429, back off rather than treating it as corrupted media. Expired/revoked leases cannot read or submit. Repeated local-hold reports do not exhaust the processing-failure budget. Source changes require a new catalog revision/job.

Accepted receipts and a projection outbox commit together. `evidence.canonical` becomes true only after the existing catalog state owner imports the result. Retry the exact result after lost acknowledgement. Changed payload with the same idempotency key is rejected. Source-bound stale projections are blocked, not silently relabeled.

## Transcription qualification

The host has transcript validation and import into existing frame-job/transcript search, but production transcription is disabled until the Windows small.en model/audio settings have been qualified. Do not simply rename base.en. Register a model-hash/config-bound processingVersion beginning `whisper-cpp/small.en/` in the private Mac worker-host.json only after a same-model comparison. Use mono 16 kHz PCM s16le, English, two threads, full-source coverage. Document audio-stream selection. Supply status ready, error null, model filename and ordered bounded start/end/text segments. A no-audio clip needs an explicitly supported no-audio contract before enabling that case.

Current v1 admission is full-source <=20 GiB and <=7200 seconds, with exactly one moving video stream first in video-stream order. Smaller, non-default attached poster images are permitted; equally large/default artwork and multiple moving video streams remain held. Exposure screening ignores audio tracks; transcription still requires exactly one audio stream. Silent-video handling and ambiguous track selection remain held for explicit qualification. Longer sources are held for a ranged-job extension. Never call a truncated transcript complete. Visual descriptions, proxies, stabilization, rendering and grading are not implemented Windows task capabilities yet; they remain on existing Mac processors.

## Windows acceptance and startup

1. Keep sign-in startup off. Update the quality implementation and retain the original pilot receipt.
2. Verify the production endpoint, CA and scoped token without printing credentials. Query worker status.
3. Run one already-cached source with the canonical capability. Supply jobId/resultSha256. Verify canonical readback on the host and exposure data in the existing Quality page.
4. With a current permitted transfer window, prove one uncached source downloads, resumes after interruption, hashes correctly, processes, submits and appears in the catalog once. A missing permit is a hold, never permission.
5. Prove restart, duplicate replay, revoked credential, editing hold and cache-pressure recovery. Record Windows resource use while editing.
6. Only then enable the Windows startup task and confirm it restarts after sign-in. One job/two threads initially. Model downloads require a clear-network window.

The Mac loopback tests are not a substitute for these cross-machine proofs. Do not report the majority of processing offloaded until actual completed jobs and resource measurements demonstrate it.


Cached-source canonical quality passed on December 5, 2026. Uncached transfer/resume, same-model transcription and Windows startup/recovery remain pending. The installation-specific shared handoff at `/grading/worker-production` contains fixture identifiers and private-network reference paths; no credentials belong in GitHub. See [commercial readiness](FIREVAULT-RELEASE-READINESS.md) for release gates.
