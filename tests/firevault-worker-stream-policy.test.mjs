import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, writeFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {
  createWorkerStreamPolicy,
  workerNetworkRoute,
} from '../scripts/lib-firevault-worker-stream-policy.mjs';

test('operator confirmation expires, pauses, survives recreation, and never changes fallback', async () => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'stream-policy-'));
  const file = path.join(dir, 'policy.json');
  let now = Date.now();
  const fallback = {
    inspect: async () => ({allowed: false, measurement: null, reason: 'No telemetry'}),
  };
  const create = () => createWorkerStreamPolicy({file, fallback, clock: () => now});
  try {
    const policy = create();
    assert.equal((await policy.gate.inspect()).mode, 'router-telemetry');
    await assert.rejects(policy.gate(), {code: 'network-held'});
    assert.equal((await policy.update('allow-no-streams')).allowed, true);
    assert.equal((await create().gate.inspect()).allowed, true);
    await policy.gate();
    assert.equal((await fallback.inspect()).allowed, false);
    now += 7200000;
    assert.equal((await policy.gate.inspect()).allowed, false);
    await policy.update('allow-no-streams');
    assert.equal((await policy.update('hold-streams')).allowed, false);
    now += 7200001;
    assert.equal((await policy.gate.inspect()).allowed, false);
    await policy.update('require-telemetry');
    assert.equal((await policy.gate.inspect()).mode, 'router-telemetry');
    await assert.rejects(policy.update('invalid'));
    await writeFile(file, '{');
    assert.equal((await policy.gate.inspect()).allowed, false);
    await writeFile(
      file,
      JSON.stringify({
        mode: 'operator-stream-state',
        streaming: false,
        confirmedAt: new Date(now + 1).toISOString(),
        expiresAt: new Date(now + 7200000).toISOString(),
      }),
    );
    assert.equal((await policy.gate.inspect()).allowed, false);
  } finally {
    await rm(dir, {recursive: true});
  }
});

test('owner authorization precedes policy mutation; reads do not mutate', async () => {
  let mutations = 0;
  const args = {
    req: {method: 'POST'},
    res: {},
    url: {pathname: '/api/worker-network'},
    workerHost: {
      setStreamState: async () => mutations++,
      transferStatus: async () => ({allowed: false}),
    },
    authorize: () => {
      throw new Error('Forbidden');
    },
    body: async () => ({action: 'allow-no-streams'}),
    json: () => {},
    token: 'test',
  };
  await assert.rejects(workerNetworkRoute(args), /Forbidden/);
  assert.equal(mutations, 0);
  await workerNetworkRoute({...args, req: {method: 'GET'}});
  assert.equal(mutations, 0);
  await workerNetworkRoute({...args, authorize: () => {}});
  assert.equal(mutations, 1);
});
