import test from 'node:test';
import assert from 'node:assert/strict';
import {
  learningInput,
  createLearningStatus,
  runLearning,
} from '../scripts/lib-firevault-learning.mjs';
const metrics = {
  headlineTest: {
    experiment: 'opening-quote-v1',
    enabled: true,
    checkedAt: 100,
    error: null,
    targetPerGroup: 20,
    groups: [
      {variant: 'control', measured: 3, medianViews: 1374},
      {variant: 'headline', measured: 9, medianViews: 4578},
    ],
  },
  formatTest: {
    enabled: true,
    checkedAt: 100,
    targetPerGroup: 20,
    groups: [
      {variant: 'setup-quote', measured: 2, medianViews: 1910},
      {variant: 'reaction-only', measured: 3, medianViews: 782},
      {variant: 'other', measured: 78, medianViews: 131},
    ],
  },
  runtime: {metricsError: null},
};
test('learning projection compares matching experiments and excludes unrelated formats', () => {
  const input = learningInput({autoPostAccount: 'clipmagnet69'}, metrics, 1000);
  assert.equal(input.experiments[1].groups.length, 2);
  assert.equal(input.experiments[0].measurementHours, 24);
  assert.equal(input.experiments[1].measurementHours, 72);
});
test('performance request coalesces, caches and surfaces refresh failure', async () => {
  let calls = 0,
    time = 1000,
    fail = false;
  const status = createLearningStatus({
    origin: 'https://vm.example.test',
    now: () => time,
    runner: async (input) => input,
    fetcher: async (url) => {
      calls++;
      if (fail) throw Error('Offline');
      return {
        ok: true,
        json: async () => ({
          ok: true,
          ...(url.endsWith('/api/clips') ? {autoPostAccount: 'clipmagnet69'} : metrics),
        }),
      };
    },
  });
  const rows = await Promise.all([status(), status()]);
  assert.deepEqual(rows[0], rows[1]);
  assert.equal(calls, 2);
  await status();
  assert.equal(calls, 2);
  time += 60001;
  fail = true;
  await assert.rejects(status(), /Offline/);
});
test('Rust production binary classifies the VM projection without declaring a winner', async () => {
  const output = await runLearning(learningInput({autoPostAccount: 'clipmagnet69'}, metrics, 1000));
  assert.equal(output.account, 'clipmagnet69');
  assert.deepEqual(
    output.experiments.map((row) => row.state),
    ['collecting', 'collecting'],
  );
  assert.match(output.guidance, /not proof of causality/);
});
