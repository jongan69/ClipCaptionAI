# Windows quality worker pilot

## Scope and acceptance

This is a Bun HTTP compatibility adapter for the existing Rust Windows worker. It adds no dependency: bun:sqlite supplies transactional leases and experimental evidence receipts. It does not replace the Rust processing core, canonical quality records, or review decisions. Transcription and media transfers are disabled. One explicitly assigned, checksum-verified source already available on Windows is queued. Production startup on Windows remains disabled until a real claim/result/readback succeeds.

Acceptance requires valid TLS, a scoped revocable credential, current catalog identity and byte hash, owned unexpired lease, valid numeric report fields, transactional acceptance, exact duplicate replay after expiry, and rejected altered/stale attempts. SQLite WAL and FULL synchronization preserve committed receipts across restarts. Attempt cap is three; acknowledged failures back off five minutes. An operator must inspect failed/stale jobs before requeueing.

The host currently returns 423 for every media request, including requests carrying a transfer permit. Do not enable bulk processing or claim download support from this pilot. The production extension must implement the existing authoritative router-wide transfer gate, permit expiry, range limits and aggregate host rate enforcement before any media bytes are served.

## Host operation

Run `bun scripts/firevault-worker-pilot.mjs --config /absolute/path/host.json`. Config contains database, key, cert, credentialFile, catalogFile, allowedAddresses, host and port. Keep config, database and TLS private key in a private host state directory. Credential file contains workerId, tokenSha256 and revoked; only its SHA-256 is retained in the verifier. The separately provisioned token is a secret. Never place it in this repository, shared grading files or logs. Change revoked to true to immediately deny subsequent requests. Every request rechecks authorization; result submission rechecks after source hashing.

Only asset/revision/quality-version tuples explicitly enqueued by the operator can be claimed. No arbitrary shell command, path or URL is accepted from the worker. The initial handler exposes no general listing or catalog mutation route.

## Windows enrollment

1. Obtain the public CA PEM and verify its SHA-256 certificate fingerprint through the host handoff before trusting it. Keep hostname verification enabled.
2. Transfer the dedicated worker token through a trusted local channel into the WSL Linux tokenFile with mode 600. Do not paste it into chat. Existing SFTP is read-only and is not a credential upload mechanism.
3. Back up worker.json. Set origin to the supplied HTTPS origin, caPem to the verified PEM's absolute WSL path and tokenFile to the private token file. Keep whisper null.
4. Verify the pilot source already on Windows matches mediaSha256. Copy it into the dedicated worker cache under that digest with correct user ownership; retain the original. Do not download it from the host while transfers are held. Use an isolated pilot worker instance if supported.
5. Run the installed worker in the foreground. Leave sign-in startup disabled. Observe one accepted result, then stop the worker using its documented stop marker.
6. Report jobId and resultSha256 only. The host checks `/api/worker/v1/jobs/{jobId}/evidence` with the worker credential for the actual accepted payload, source revision and receipt. This record is explicitly experimental, canonical:false and approved:false. It is not yet part of the normal quality screen.

## Remaining production gates

- Actual Windows-to-host TLS/authentication, job, receipt and readback.
- Shared native algorithm/fixtures for broader quality parity.
- Matching Whisper model checksum, implementation and audio settings before canonical transcription.
- Canonical state-manager ingestion adapter and review UI integration.
- Authoritative live transfer permits, range resume and aggregate host throttling.
- Worker health UI, broader queue scheduling and startup only after pilot qualification.

Rollback: stop the separate pilot LaunchAgent, revoke its credential and preserve its database for receipts. The main FireVault service, originals, VM and Windows SFTP remain unchanged.
