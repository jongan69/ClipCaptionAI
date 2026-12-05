import {test} from 'bun:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, rm} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {
  createWorkerPilotStore,
  workerDigest,
  workerVersion,
} from '../scripts/lib-firevault-worker-pilot.mjs';
const spec = {
  version: 1,
  jobId: 'pilot',
  task: 'quality',
  assetId: 'asset',
  identity: 'a'.repeat(64),
  sourceSha256: 'b'.repeat(64),
  mediaSha256: 'b'.repeat(64),
  mediaBytes: 4,
  processingVersion: workerVersion,
  limits: {maxProcessingSeconds: 120, maxDurationSeconds: 1800, maxPixels: 35389440, maxThreads: 2},
};
function result(job) {
  return {
    version: 1,
    jobId: job.jobId,
    leaseId: job.leaseId,
    attempt: job.attempt,
    task: job.task,
    assetId: job.assetId,
    identity: job.identity,
    sourceSha256: job.sourceSha256,
    mediaSha256: job.mediaSha256,
    processingVersion: job.processingVersion,
    durationSeconds: 10,
    payload: {
      coverage: 'Three sampled frames only',
      duration: 10,
      flags: ['human-review-required'],
      samples: [1, 5, 9].map((seconds) => ({
        seconds,
        meanLuma: 70,
        darkFraction: 0,
        brightFraction: 0,
      })),
      video: {width: 640, height: 360},
    },
  };
}
function submit(store, job, body = result(job)) {
  const raw = JSON.stringify(body);
  return store.accept(job.jobId, 'windows', raw, {
    digest: workerDigest(raw),
    idem: workerDigest(`firevault-worker-v1\n${job.jobId}\n${job.leaseId}\n${job.attempt}`),
  });
}
test('durable experimental result, exact replay after expiry and no changed replay', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'worker-store-'));
  let now = 100;
  let store = createWorkerPilotStore(path.join(dir, 'jobs.sqlite'), () => now);
  try {
    store.enqueue(spec, 'windows');
    const job = store.claim('windows');
    assert.equal(job.transfer.allowed, false);
    assert.equal(store.claim('windows'), null);
    assert.throws(() => store.spec('pilot', 'other'), /assigned/);
    assert.equal(submit(store, job).status, 'accepted');
    now = 300;
    store.close();
    store = createWorkerPilotStore(path.join(dir, 'jobs.sqlite'), () => now);
    assert.equal(submit(store, job).status, 'duplicate');
    const changed = result(job);
    changed.payload.samples[0].meanLuma = 90;
    assert.throws(() => submit(store, job, changed), /conflict/);
    assert.equal(store.evidence('pilot', 'windows').canonical, false);
    assert.throws(
      () => store.failure('pilot', 'windows', {...job, code: 'worker-error'}),
      /Lease mismatch/,
    );
  } finally {
    store.close();
    await rm(dir, {recursive: true, force: true});
  }
});
test('expiry reassigns attempt, stale leases and invalid results are refused', () => {
  let now = 100;
  const store = createWorkerPilotStore(':memory:', () => now);
  try {
    store.enqueue(spec, 'windows');
    const first = store.claim('windows');
    now = 161;
    assert.throws(() => submit(store, first), /expired/);
    const second = store.claim('windows');
    assert.equal(second.attempt, 2);
    assert.throws(() => submit(store, first), /mismatch/);
    const invalid = result(second);
    invalid.payload.samples[0].darkFraction = -1;
    assert.throws(() => submit(store, second, invalid), /Invalid quality sample/);
    store.failure('pilot', 'windows', {...second, code: 'processing-failed'});
    assert.equal(store.claim('windows'), null);
    now += 301;
    const third = store.claim('windows');
    store.failure('pilot', 'windows', {...third, code: 'worker-error'});
    now += 301;
    assert.equal(store.claim('windows'), null);
  } finally {
    store.close();
  }
});
test('TLS boundary authenticates, denies transfers, exposes accepted evidence and honors revocation', async () => {
  const {execFileSync} = await import('node:child_process');
  const https = await import('node:https');
  const {readFile} = await import('node:fs/promises');
  const {createPilotHandler} = await import('../scripts/lib-firevault-worker-pilot-http.mjs');
  const {reviewIdentity} = await import('../scripts/lib-firevault-review.mjs');
  const dir = await mkdtemp(path.join(os.tmpdir(), 'worker-tls-'));
  const store = createWorkerPilotStore(':memory:');
  let server;
  try {
    execFileSync(
      'openssl',
      [
        'req',
        '-x509',
        '-newkey',
        'rsa:2048',
        '-nodes',
        '-keyout',
        path.join(dir, 'key.pem'),
        '-out',
        path.join(dir, 'cert.pem'),
        '-days',
        '1',
        '-subj',
        '/CN=localhost',
        '-addext',
        'subjectAltName=DNS:localhost,IP:127.0.0.1',
      ],
      {stdio: 'ignore'},
    );
    await writeFile(path.join(dir, 'clip.mp4'), 'test');
    const {stat} = await import('node:fs/promises');
    const info = await stat(path.join(dir, 'clip.mp4'));
    const asset = {id: 'asset', relative: 'clip.mp4', bytes: 4, modified: info.mtimeMs};
    await writeFile(path.join(dir, 'catalog.json'), JSON.stringify({root: dir, items: [asset]}));
    const credentialFile = path.join(dir, 'credential.json');
    await writeFile(
      credentialFile,
      JSON.stringify({
        workerId: 'windows',
        tokenSha256: workerDigest('fixture-token'),
        revoked: false,
      }),
    );
    store.enqueue(
      {
        ...spec,
        identity: reviewIdentity(asset),
        sourceSha256: workerDigest('test'),
        mediaSha256: workerDigest('test'),
      },
      'windows',
    );
    const ca = await readFile(path.join(dir, 'cert.pem'));
    server = https.createServer(
      {key: await readFile(path.join(dir, 'key.pem')), cert: ca},
      createPilotHandler({
        store,
        credentialFile,
        catalogFile: path.join(dir, 'catalog.json'),
        allowedAddresses: ['127.0.0.1'],
      }),
    );
    await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
    const request = (route, body, token = 'fixture-token', extra = {}) =>
      new Promise((resolve, reject) => {
        const req = https.request(
          {
            hostname: '127.0.0.1',
            agent: false,
            port: server.address().port,
            path: '/api/worker/v1' + route,
            method: body === null ? 'GET' : 'POST',
            ca,
            headers: {
              authorization: 'Bearer ' + token,
              'content-type': 'application/json',
              ...extra,
            },
          },
          (res) => {
            let raw = '';
            res.on('data', (c) => (raw += c));
            res.on('end', () =>
              resolve({status: res.statusCode, body: raw ? JSON.parse(raw) : null}),
            );
          },
        );
        req.on('error', reject);
        req.end(body === null ? undefined : JSON.stringify(body));
      });
    const capabilities = {
      version: 1,
      capabilities: {quality: workerVersion, transcribe: null, gpuSlots: 0, cpuSlots: 1},
    };
    assert.equal((await request('/claim', capabilities, 'wrong')).status, 401);
    const claim = await request('/claim', capabilities);
    assert.equal(claim.status, 200);
    const job = claim.body;
    assert.equal((await request('/jobs/pilot/media', null)).status, 423);
    assert.equal(
      (
        await request('/jobs/pilot/heartbeat', {
          leaseId: job.leaseId,
          attempt: job.attempt,
          identity: job.identity,
        })
      ).status,
      200,
    );
    const payload = result(job),
      raw = JSON.stringify(payload);
    const headers = {
      'x-result-sha256': workerDigest(raw),
      'idempotency-key': workerDigest(
        `firevault-worker-v1\n${job.jobId}\n${job.leaseId}\n${job.attempt}`,
      ),
    };
    assert.equal(
      (await request('/jobs/pilot/result', payload, 'fixture-token', headers)).status,
      201,
    );
    assert.equal(
      (await request('/jobs/pilot/result', payload, 'fixture-token', headers)).status,
      200,
    );
    const accepted = await request('/jobs/pilot/evidence', null);
    assert.equal(accepted.body.resultSha256, workerDigest(raw));
    assert.equal(accepted.body.approved, false);
    await writeFile(
      credentialFile,
      JSON.stringify({
        workerId: 'windows',
        tokenSha256: workerDigest('fixture-token'),
        revoked: true,
      }),
    );
    assert.equal((await request('/jobs/pilot/evidence', null)).status, 401);
  } finally {
    if (server) {
      server.closeAllConnections();
      await new Promise((resolve) => server.close(resolve));
    }
    store.close();
    await rm(dir, {recursive: true, force: true});
  }
});
