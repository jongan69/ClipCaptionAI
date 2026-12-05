import {test} from 'bun:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, rm, stat, readFile} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {execFileSync} from 'node:child_process';
import {createWorkerPilotStore, workerDigest} from '../scripts/lib-firevault-worker-pilot.mjs';
import {canonicalQuality, qualityFlags} from '../scripts/lib-firevault-worker-contracts.mjs';
import {createWorkerMedia} from '../scripts/lib-firevault-worker-media.mjs';
import {createWorkerSources} from '../scripts/lib-firevault-worker-sources.mjs';
import {createQuality} from '../scripts/lib-firevault-quality.mjs';
import {createFrameJobs} from '../scripts/lib-firevault-frame-jobs.mjs';
const version = 'firevault-quality/1';
function report(duration = 0.5) {
  const result = {
    algorithmVersion: 1,
    duration,
    coverage: 'Three sampled frames only',
    video: {width: 320, height: 180, color_transfer: 'bt709'},
    samples: [0.1, 0.5, 0.9].map((f) => ({
      seconds: Math.min(duration * f, Math.max(duration - 1, 0)),
      meanLuma: 100,
      darkFraction: 0.3,
      brightFraction: 0,
    })),
  };
  result.flags = qualityFlags(result);
  return result;
}
function submit(store, job, payload = report()) {
  const body = {...job, durationSeconds: payload.duration, payload};
  const raw = JSON.stringify(body),
    digest = workerDigest(raw);
  const receipt = store.accept(job.jobId, 'windows', raw, {
    digest,
    idem: workerDigest(`firevault-worker-v1\n${job.jobId}\n${job.leaseId}\n${job.attempt}`),
  });
  return {body, receipt};
}
test('canonical quality enforces short-clip timing and exact host thresholds', () => {
  assert.equal(canonicalQuality(report()).flags.includes('large-dark-areas'), true);
  const bad = report();
  bad.flags = ['human-review-required'];
  assert.throws(() => canonicalQuality(bad), /threshold/);
  const wrong = report();
  wrong.samples[2].seconds = 0.25;
  assert.throws(() => canonicalQuality(wrong), /timing/);
});
test('ingestion reconciliation, bound evidence, durable projection and owner state replay', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-production-'));
  let store;
  try {
    const file = path.join(dir, 'source.mp4');
    execFileSync('ffmpeg', [
      '-v',
      'error',
      '-f',
      'lavfi',
      '-i',
      'color=size=320x180:duration=0.5',
      '-c:v',
      'libx264',
      file,
    ]);
    const info = await stat(file),
      asset = {id: 'source', name: 'source.mp4', bytes: info.size, modified: info.mtimeMs};
    const catalog = {
      all: () => [asset],
      online: async () => {},
      resolve: async () => ({asset, file}),
    };
    store = createWorkerPilotStore(path.join(dir, 'jobs.db'));
    let sources = createWorkerSources({catalog, store, workerId: 'windows'});
    await sources.tick();
    await sources.tick();
    assert.equal(store.summary().jobs.length, 1);
    assert.equal(store.claim('windows', {quality: 'windows-luma-preview/1'}), null);
    const job = store.claim('windows', {quality: version});
    assert.equal(await sources.resolve(job), file);
    const {body, receipt} = submit(store, job);
    assert.equal(store.evidence(job.jobId, 'windows').canonical, false);
    store.close();
    store = createWorkerPilotStore(path.join(dir, 'jobs.db'));
    assert.equal(store.projections().length, 1);
    const reviews = {
      source: {
        assetId: asset.id,
        identity: body.identity,
        revision: 3,
        correction: {exposure: 0},
        updatedAt: '2026-12-05T00:00:00Z',
      },
    };
    await writeFile(
      path.join(dir, 'quality.json'),
      JSON.stringify({version: 1, assets: {}, reviews, history: []}),
    );
    const quality = await createQuality({
      stateDirectory: dir,
      directory: path.join(dir, 'previews'),
      catalog,
    });
    await quality.acceptExternal(body, receipt.resultSha256);
    await quality.acceptExternal(body, receipt.resultSha256);
    store.projected(job.jobId);
    assert.equal(store.evidence(job.jobId, 'windows').canonical, true);
    assert.equal(quality.inspect(asset).workerReceipt, receipt.resultSha256);
    assert.deepEqual(
      JSON.parse(await readFile(path.join(dir, 'quality.json'), 'utf8')).reviews,
      reviews,
    );
    const frames = await createFrameJobs({directory: path.join(dir, 'frames'), catalog});
    const transcript = {
      ...body,
      jobId: 'transcript',
      payload: {
        status: 'ready',
        error: null,
        model: 'small.en',
        segments: [{start: 0, end: 0.4, text: 'A searchable moment'}],
      },
    };
    await frames.acceptExternal(transcript, 'receipt');
    await frames.acceptExternal(transcript, 'receipt');
    assert.equal(frames.list().length, 1);
    assert.equal(frames.list()[0].report.contactSheet, null);
    assert.equal(frames.list()[0].report.transcript.segments[0].text, 'A searchable moment');
    sources = createWorkerSources({catalog, store, workerId: 'windows'});
    asset.modified++;
    await assert.rejects(sources.resolve(job), /revision/);
    asset.modified--;
    await writeFile(file, Buffer.alloc(info.size));
    await assert.rejects(sources.resolve(job), /checksum/);
  } finally {
    store?.close();
    await rm(dir, {recursive: true, force: true});
  }
});
test('media ranges require fresh network permission, checksum and live authorization', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-media-'));
  try {
    const file = path.join(dir, 'bytes');
    await writeFile(file, 'abcd');
    let allowed = false,
      now = 1000,
      revoked = false;
    const media = createWorkerMedia({
      clock: () => now,
      gate: async () => {
        if (!allowed) throw Object.assign(new Error('held'), {code: 'network-held'});
      },
    });
    const spec = {mediaSha256: workerDigest('abcd'), mediaBytes: 4};
    const req = {method: 'GET', headers: {range: 'bytes=0-3', 'if-match': `"${spec.mediaSha256}"`}};
    let received;
    const res = {
      writeHead: (code, headers) => {
        assert.equal(code, 206);
        assert.equal(headers['Content-Length'], 4);
      },
      end: (bytes) => {
        received = bytes.toString();
      },
    };
    const request = () =>
      media.serve({
        req,
        res,
        spec,
        file,
        authorize: async () => {
          if (revoked) throw new Error('revoked');
        },
      });
    await assert.rejects(request(), /held/);
    allowed = true;
    await request();
    assert.equal(received, 'abcd');
    await assert.rejects(request(), /rate/);
    now += 100;
    revoked = true;
    await assert.rejects(request(), /revoked/);
    now += 100;
    revoked = false;
    req.headers.range = 'bytes=0-5';
    await assert.rejects(request(), /bounds/);
    req.headers.range = 'bytes=0-3';
    req.headers['if-match'] = 'wrong';
    await assert.rejects(request(), /checksum/);
  } finally {
    await rm(dir, {recursive: true, force: true});
  }
});

test('production TLS host claims real source, serves ranges and projects accepted quality', async () => {
  const https = await import('node:https');
  const {createWorkerHost} = await import('../scripts/lib-firevault-worker-host.mjs');
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-host-'));
  let host;
  try {
    const key = path.join(dir, 'key.pem'),
      cert = path.join(dir, 'cert.pem');
    execFileSync(
      'openssl',
      [
        'req',
        '-x509',
        '-newkey',
        'rsa:2048',
        '-nodes',
        '-keyout',
        key,
        '-out',
        cert,
        '-days',
        '1',
        '-subj',
        '/CN=localhost',
        '-addext',
        'subjectAltName=DNS:localhost',
      ],
      {stdio: 'ignore'},
    );
    const file = path.join(dir, 'source.mp4');
    execFileSync('ffmpeg', [
      '-v',
      'error',
      '-f',
      'lavfi',
      '-i',
      'color=size=320x180:duration=0.5',
      '-c:v',
      'libx264',
      file,
    ]);
    const info = await stat(file),
      asset = {id: 'source', name: 'source.mp4', bytes: info.size, modified: info.mtimeMs};
    const catalog = {
      all: () => [asset],
      online: async () => {},
      resolve: async () => ({asset, file}),
    };
    const credentialFile = path.join(dir, 'credential.json');
    await writeFile(
      credentialFile,
      JSON.stringify({
        workerId: 'windows',
        tokenSha256: workerDigest('test-only-token'),
        revoked: false,
      }),
    );
    const configFile = path.join(dir, 'host.json');
    await writeFile(
      configFile,
      JSON.stringify({
        enabled: true,
        key,
        cert,
        credentialFile,
        database: path.join(dir, 'queue.db'),
        host: '127.0.0.1',
        port: 0,
        allowedAddresses: ['127.0.0.1'],
      }),
    );
    const quality = await createQuality({
      stateDirectory: dir,
      directory: path.join(dir, 'previews'),
      catalog,
    });
    host = await createWorkerHost({
      configFile,
      catalog,
      quality,
      frameJobs: {list: () => []},
      gate: async () => {},
      busy: () => false,
    });
    await host.tick();
    const ca = await readFile(cert);
    const request = (route, body, extra = {}) =>
      new Promise((resolve, reject) => {
        const req = https.request(
          {
            host: '127.0.0.1',
            servername: 'localhost',
            port: host.address().port,
            path: '/api/worker/v1' + route,
            ca,
            method: body === null ? 'GET' : 'POST',
            headers: {
              authorization: 'Bearer test-only-token',
              'content-type': 'application/json',
              ...extra,
            },
          },
          (res) => {
            const chunks = [];
            res.on('data', (b) => chunks.push(b));
            res.on('end', () => resolve({code: res.statusCode, bytes: Buffer.concat(chunks)}));
          },
        );
        req.on('error', reject);
        req.end(body === null ? undefined : JSON.stringify(body));
      });
    const response = await request('/claim', {
      version: 1,
      capabilities: {quality: version, cpuSlots: 1, gpuSlots: 0, transcribe: null},
    });
    assert.equal(response.code, 200);
    const job = JSON.parse(response.bytes);
    assert.equal(job.transfer.allowed, true);
    const media = await request(`/jobs/${job.jobId}/media`, null, {
      'x-lease-id': job.leaseId,
      'x-attempt': String(job.attempt),
      'if-match': `"${job.mediaSha256}"`,
      range: 'bytes=0-3',
    });
    assert.equal(media.code, 206);
    assert.deepEqual(media.bytes, (await readFile(file)).subarray(0, 4));
    const body = {...job, durationSeconds: 0.5, payload: report()};
    const digest = workerDigest(JSON.stringify(body));
    const receipt = await request(`/jobs/${job.jobId}/result`, body, {
      'x-result-sha256': digest,
      'idempotency-key': workerDigest(
        `firevault-worker-v1\n${job.jobId}\n${job.leaseId}\n${job.attempt}`,
      ),
    });
    assert.equal(receipt.code, 201);
    await host.tick();
    assert.equal(quality.inspect(asset).workerReceipt, digest);
    const evidence = await request(`/jobs/${job.jobId}/evidence`, null);
    assert.equal(JSON.parse(evidence.bytes).canonical, true);
    const verification = await request(`/jobs/${job.jobId}/verification`, null);
    assert.equal(JSON.parse(verification.bytes).catalogMatchesReceipt, true);
    assert.equal(JSON.parse(verification.bytes).acceptedResultCount, 1);
    const transfers = await request(`/jobs/${job.jobId}/transfers`, null);
    assert.equal(JSON.parse(transfers.bytes).events[0].start, 0);
    assert.equal(JSON.parse(transfers.bytes).events[0].state, 'response-finished');
    const permission = await request('/transfer-state', null);
    assert.equal(JSON.parse(permission.bytes).allowed, true);
    assert.equal(
      (await request('/transfer-state', null, {authorization: 'Bearer wrong'})).code,
      401,
    );
  } finally {
    if (host) await host.close();
    await rm(dir, {recursive: true, force: true});
  }
});

test('repeated network or editing holds do not exhaust the processing retry budget', () => {
  let now = 100;
  const store = createWorkerPilotStore(':memory:', () => now);
  try {
    store.enqueue(
      {
        version: 1,
        jobId: 'held',
        task: 'quality',
        assetId: 'asset',
        identity: 'a',
        processingVersion: version,
      },
      'windows',
    );
    for (let i = 0; i < 6; i++) {
      const job = store.claim('windows', {quality: version});
      assert.ok(job);
      store.failure(job.jobId, 'windows', {...job, code: 'local-hold'});
      now += 301;
    }
    assert.ok(store.claim('windows', {quality: version}));
  } finally {
    store.close();
  }
});
