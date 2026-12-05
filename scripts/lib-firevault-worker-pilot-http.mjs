import {readFile, stat} from 'node:fs/promises';
import {createReadStream} from 'node:fs';
import {createHash, timingSafeEqual} from 'node:crypto';
import path from 'node:path';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {workerDigest, workerError, workerVersion} from './lib-firevault-worker-pilot.mjs';
async function readBody(req) {
  if (!req.headers['content-type']?.startsWith('application/json'))
    throw workerError(400, 'JSON required');
  const parts = [];
  let bytes = 0;
  for await (const chunk of req) {
    bytes += chunk.length;
    if (bytes > 4 * 1024 * 1024) throw workerError(413, 'Body too large');
    parts.push(chunk);
  }
  return Buffer.concat(parts).toString('utf8');
}
export function createPilotHandler({
  store,
  credentialFile,
  catalogFile,
  allowedAddresses,
  resolveSource,
  media,
  versions = [workerVersion],
  transcriptVersion = null,
  qualification,
  canonicalReadback = async () => null,
}) {
  const hashes = new Map();
  async function fresh(spec) {
    if (resolveSource) return resolveSource(spec);
    const c = JSON.parse(await readFile(catalogFile, 'utf8'));
    const a = c.items.find((a) => a.id === spec.assetId);
    if (!a || reviewIdentity(a) !== spec.identity)
      throw workerError(409, 'Source revision changed');
    const file = path.resolve(c.root, a.relative);
    if (!file.startsWith(path.resolve(c.root) + path.sep))
      throw workerError(409, 'Invalid catalog path');
    const s = await stat(file);
    if (s.size !== a.bytes || Math.abs(s.mtimeMs - a.modified) > 1)
      throw workerError(409, 'Source file changed');
    const key = JSON.stringify([s.dev, s.ino, s.size, s.mtimeMs, s.ctimeMs]);
    if (hashes.get(spec.sourceSha256) !== key) {
      const h = createHash('sha256');
      for await (const chunk of createReadStream(file)) h.update(chunk);
      const after = await stat(file);
      if (
        h.digest('hex') !== spec.sourceSha256 ||
        after.mtimeMs !== s.mtimeMs ||
        after.ctimeMs !== s.ctimeMs
      )
        throw workerError(409, 'Source bytes changed');
      hashes.set(spec.sourceSha256, key);
    }
    return file;
  }
  async function auth(req) {
    if (!allowedAddresses.includes(req.socket.remoteAddress))
      throw workerError(403, 'Worker address not allowed');
    const c = JSON.parse(await readFile(credentialFile, 'utf8'));
    const token = req.headers.authorization?.replace(/^Bearer /, '') || '';
    const digest = workerDigest(token);
    if (
      c.revoked ||
      !/^[a-f0-9]{64}$/.test(c.tokenSha256) ||
      !timingSafeEqual(Buffer.from(digest), Buffer.from(c.tokenSha256))
    )
      throw workerError(401, 'Worker credential required');
    return c.workerId;
  }
  function send(res, code, value) {
    res.writeHead(code, {'Content-Type': 'application/json', 'Cache-Control': 'no-store'});
    res.end(value === undefined ? undefined : JSON.stringify(value));
  }
  async function claim(req, res, worker) {
    const input = JSON.parse(await readBody(req));
    if (
      input.version !== 1 ||
      !versions.includes(input.capabilities?.quality) ||
      input.capabilities?.cpuSlots !== 1 ||
      (input.capabilities?.transcribe != null &&
        input.capabilities.transcribe !== transcriptVersion)
    )
      throw workerError(422, 'Unsupported worker capability');
    store.seen(worker, input.capabilities);
    const job = store.claim(worker, input.capabilities);
    if (job) {
      await fresh(job);
      if (media) job.transfer = await media.permit();
    }
    return send(res, job ? 200 : 204, job ?? undefined);
  }
  async function serveMedia(req, res, worker, id, spec) {
    if (!media) throw workerError(423, 'Bulk transfer held; cached-source pilot only');
    const lease = {
      leaseId: req.headers['x-lease-id'],
      attempt: Number(req.headers['x-attempt']),
      identity: spec.identity,
    };
    const authorize = async () => {
      if ((await auth(req)) !== worker) throw workerError(403, 'Worker changed');
      store.assertLease(id, worker, lease);
      await fresh(spec);
    };
    await authorize();
    const file = await fresh(spec);
    return await media.serve({
      req,
      res,
      spec,
      file,
      authorize,
      audit: {
        begin: (range) => store.beginRange(id, worker, lease, range),
        finish: store.finishRange,
      },
    });
  }
  async function readJob({req, res, url, action, id, worker, spec}) {
    if (action === 'transfers' && req.method === 'GET') {
      const after = Number(url.searchParams.get('after') || 0);
      if (!Number.isSafeInteger(after) || after < 0) throw workerError(400, 'Invalid event cursor');
      send(res, 200, store.rangeEvidence(id, worker, after));
      return true;
    }
    if (action === 'verification' && req.method === 'GET') {
      const state = store.jobState(id, worker);
      let receipt = null;
      try {
        receipt = store.evidence(id, worker);
      } catch (error) {
        if (error.status !== 404) throw error;
      }
      const catalog = receipt ? await canonicalReadback(spec) : null;
      const matches = Boolean(
        receipt?.canonical &&
        catalog?.workerReceipt === receipt.resultSha256 &&
        catalog?.identity === spec.identity &&
        JSON.stringify(catalog?.report) === JSON.stringify(receipt.result.payload),
      );
      send(res, 200, {
        ...state,
        assetId: spec.assetId,
        identity: spec.identity,
        sourceSha256: spec.sourceSha256,
        acceptedResultCount: receipt ? 1 : 0,
        receipt,
        catalog,
        catalogMatchesReceipt: matches,
      });
      return true;
    }
    if (action === 'evidence' && req.method === 'GET') {
      send(res, 200, store.evidence(id, worker));
      return true;
    }

    return false;
  }
  async function readRoot(req, res, url, worker) {
    if (qualification && (await qualification({req, res, url, worker, auth, send}))) return true;
    if (url.pathname === '/api/worker/v1/transfer-state' && req.method === 'GET') {
      send(
        res,
        200,
        media ? await media.status() : {allowed: false, reason: 'Pilot transfers disabled'},
      );
      return true;
    }
    return false;
  }
  return async (req, res) => {
    try {
      const worker = await auth(req);
      const url = new URL(req.url, 'https://worker.invalid');
      if (await readRoot(req, res, url, worker)) return;
      if (req.method === 'POST' && url.pathname === '/api/worker/v1/claim')
        return await claim(req, res, worker);
      if (url.pathname === '/api/worker/v1/status' && req.method === 'GET')
        return send(res, 200, store.summary());
      const match =
        /^\/api\/worker\/v1\/jobs\/([a-zA-Z0-9-]{1,96})\/(heartbeat|result|failure|media|evidence|verification|transfers)$/.exec(
          url.pathname,
        );
      if (!match) throw workerError(404, 'Route not found');
      const [, id, action] = match;
      const spec = store.spec(id, worker);
      // The legacy pilot has no media provider. Production delivery uses the same
      // fail-closed network gate plus live lease and revision checks.
      if (action === 'media') return await serveMedia(req, res, worker, id, spec);
      if (await readJob({req, res, url, action, id, worker, spec})) return;
      if (req.method !== 'POST') throw workerError(405, 'Method not allowed');
      const raw = await readBody(req),
        input = JSON.parse(raw);
      await fresh(spec);
      // Re-read revocation after potentially slow checksum validation.
      if ((await auth(req)) !== worker) throw workerError(403, 'Worker changed');
      if (action === 'heartbeat') {
        store.touch(worker);
        const reply = store.heartbeat(id, worker, input);
        if (media) reply.transfer = await media.permit();
        return send(res, 200, reply);
      }
      if (action === 'failure') {
        store.failure(id, worker, input);
        return send(res, 204);
      }
      if (action === 'result') {
        const receipt = store.accept(id, worker, raw, {
          digest: req.headers['x-result-sha256'],
          idem: req.headers['idempotency-key'],
        });
        return send(res, receipt.status === 'accepted' ? 201 : 200, receipt);
      }
      throw workerError(404, 'Route not found');
    } catch (error) {
      if (res.headersSent) {
        res.destroy();
        console.error('Worker response or audit failed:', error.message);
        return;
      }
      send(res, error.status || (error instanceof SyntaxError ? 400 : 500), {
        error: error.status ? error.message : 'Worker request failed',
      });
    }
  };
}
