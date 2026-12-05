import {test} from 'bun:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, stat, rm} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {EventEmitter} from 'node:events';
import {createTransferGate, readTransferState} from '../scripts/lib-firevault-transfer-gate.mjs';
import {createWorkerMedia} from '../scripts/lib-firevault-worker-media.mjs';
import {createWorkerPilotStore, workerDigest} from '../scripts/lib-firevault-worker-pilot.mjs';
import {
  createWorkerQualification,
  resourceSignature,
} from '../scripts/lib-firevault-worker-qualification.mjs';
test('read-only gate state preserves missing stale busy future and active-stream holds', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'gate-status-'));
  try {
    const file = path.join(dir, 'network.json'),
      now = Date.now();
    assert.equal((await readTransferState(file, now)).allowed, false);
    const quiet = {
      measuredAt: new Date(now).toISOString(),
      scope: 'router-wan',
      lanBusy: false,
      streaming: false,
      uploadBps: 0,
      downloadBps: 0,
      quietSeconds: 120,
    };
    for (const change of [
      {measuredAt: new Date(now - 16000).toISOString()},
      {measuredAt: new Date(now + 1000).toISOString()},
      {lanBusy: true},
      {streaming: true},
      {uploadBps: 65537},
      {quietSeconds: 119},
    ]) {
      await writeFile(file, JSON.stringify({...quiet, ...change}));
      assert.equal((await readTransferState(file, now)).allowed, false);
    }
    await writeFile(file, JSON.stringify(quiet));
    assert.equal((await readTransferState(file, now)).allowed, true);
    const media = createWorkerMedia({gate: createTransferGate(file)});
    assert.equal((await media.status()).allowed, true);
    await rm(file);
    assert.equal((await media.status()).allowed, false);
  } finally {
    await rm(dir, {recursive: true, force: true});
  }
});
test('pinned reference downloads are gated, ranged, audited, immutable and private-path free', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'qualification-'));
  const db = path.join(dir, 'jobs.db');
  let store = createWorkerPilotStore(db);
  let now = 1000,
    allowed = false;
  try {
    const file = path.join(dir, 'model.bin');
    await writeFile(file, 'abcdefgh');
    const configFile = path.join(dir, 'qualification.json'),
      sha = workerDigest('abcdefgh');
    await writeFile(
      configFile,
      JSON.stringify({
        manifest: {modelSha256: sha},
        resources: {
          model: {file, bytes: 8, sha256: sha, signature: resourceSignature(await stat(file))},
        },
      }),
    );
    const media = createWorkerMedia({
      clock: () => now,
      gate: async () => {
        if (!allowed) throw Object.assign(new Error('held'), {code: 'network-held'});
      },
    });
    const route = createWorkerQualification({configFile, media, store});
    function request(suffix, range) {
      const res = new EventEmitter();
      res.writeHead = (code) => {
        res.code = code;
      };
      res.end = (bytes) => {
        res.bytes = bytes;
        res.writableFinished = true;
        res.emit('finish');
      };
      const input = {
        req: {method: 'GET', headers: {range, 'if-match': `"${sha}"`}},
        res,
        url: new URL('https://test/api/worker/v1/qualification' + suffix),
        worker: 'windows',
        auth: async () => 'windows',
        send: (r, code, value) => {
          r.code = code;
          r.value = value;
        },
      };
      return {input, res};
    }
    const metadata = request('');
    await route(metadata.input);
    assert.deepEqual(metadata.res.value, {modelSha256: sha});
    await assert.rejects(route(request('/model', 'bytes=0-3').input), /held/);
    allowed = true;
    let r = request('/model', 'bytes=0-3');
    await route(r.input);
    assert.equal(r.res.bytes.toString(), 'abcd');
    now += 100;
    r = request('/model', 'bytes=4-7');
    await route(r.input);
    assert.equal(r.res.bytes.toString(), 'efgh');
    const events = store.rangeEvidence('qualification-model-' + sha, 'windows').events;
    assert.deepEqual(
      events.map((e) => [e.start, e.end, e.state]),
      [
        [0, 3, 'response-finished'],
        [4, 7, 'response-finished'],
      ],
    );
    assert.equal(store.rangeEvidence('qualification-model-' + sha, 'other').events.length, 0);
    store.close();
    store = createWorkerPilotStore(db);
    assert.equal(store.rangeEvidence('qualification-model-' + sha, 'windows').events.length, 2);
    await writeFile(file, 'changed!');
    now += 100;
    await assert.rejects(route(request('/model', 'bytes=0-3').input), /changed/);
  } finally {
    store.close();
    await rm(dir, {recursive: true, force: true});
  }
});
