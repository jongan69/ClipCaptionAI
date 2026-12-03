import test from 'node:test';
import assert from 'node:assert/strict';
import {transferDecision, createTransferGate} from '../scripts/lib-firevault-transfer-gate.mjs';
const now = Date.now();
const quiet = {
  measuredAt: new Date(now).toISOString(),
  scope: 'router-wan',
  lanBusy: false,
  streaming: false,
  uploadBps: 100,
  downloadBps: 100,
  quietSeconds: 120,
};
test('bulk transfer permission fails closed and requires fresh whole-network evidence', () => {
  assert.equal(transferDecision(quiet, now), null);
  for (const sample of [
    undefined,
    {...quiet, scope: 'mac'},
    {...quiet, lanBusy: true},
    {...quiet, lanBusy: undefined},
    {...quiet, streaming: true},
    {...quiet, streaming: null},
    {...quiet, quietSeconds: 119},
    {...quiet, uploadBps: 70000},
    {...quiet, downloadBps: -1},
    {...quiet, uploadBps: null},
  ])
    assert.ok(transferDecision(sample, now));
  assert.ok(transferDecision(quiet, now + 15001));
  assert.ok(transferDecision(quiet, now - 1));
});
test('missing router collector never permits a transfer', async () => {
  await assert.rejects(createTransferGate('/nonexistent/firevault-network.json')(), /held/);
});
