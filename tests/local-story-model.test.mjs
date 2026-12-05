import test from 'node:test';
import assert from 'node:assert/strict';
import {localStoryCompletion} from '../scripts/lib-local-story-model.mjs';
import {querySchema} from '../scripts/lib-firevault-story-schema.mjs';
const inventory = {
  models: [
    {
      name: 'qwen3-vl:2b',
      digest: '0635d9d857d497aeadba3d7d27485746c50554446f9f6ec01ef39788221adbe8',
    },
  ],
};
test('local story model uses pinned inventory and structural schema without paid fallback', async () => {
  const calls = [];
  const fetcher = async (url, opts) => {
    calls.push({url, opts});
    return {
      ok: true,
      json: async () =>
        url.endsWith('tags')
          ? inventory
          : {done: true, done_reason: 'stop', message: {content: '{"queries":["DJ performance"]}'}},
    };
  };
  const v = await localStoryCompletion('test', {prompt: 'show'}, querySchema, fetcher);
  assert.equal(v.queries[0], 'DJ performance');
  const body = JSON.parse(calls[1].opts.body);
  assert.deepEqual(body.format, querySchema);
  assert.equal(body.keep_alive, 0);
  assert.ok(calls.every((c) => c.url.startsWith('http://127.0.0.1:11434/')));
  await assert.rejects(
    localStoryCompletion('test', {}, querySchema, async () => ({ok: false})),
    /unavailable/,
  );
  await assert.rejects(
    localStoryCompletion('test', {}, querySchema, async (url) => ({
      ok: true,
      json: async () => (url.endsWith('tags') ? inventory : {done: false}),
    })),
    /incomplete/,
  );
});
