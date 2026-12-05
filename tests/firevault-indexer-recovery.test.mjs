import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, rm, readFile} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {createIndexer} from '../scripts/lib-firevault-indexer.mjs';
test('successful silent-source recovery clears deferred backlog even while processing is busy', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-index-recovery-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  await writeFile(
    path.join(dir, 'indexing-state.json'),
    JSON.stringify({
      assets: {},
      deferred: {source: {identity: 'rev', at: '2026-12-01T00:00:00Z', reason: 'failed'}},
    }),
  );
  await writeFile(
    path.join(dir, 'indexing-policy.json'),
    JSON.stringify({
      enabled: true,
      maxAssetsPerDay: 1440,
      sampleCount: 12,
      maxDurationSeconds: 300,
      scope: 'curated',
    }),
  );
  const indexer = await createIndexer({
    stateDirectory: dir,
    catalog: {all: () => []},
    frameJobs: {
      list: () => [
        {
          assetId: 'source',
          identity: 'rev',
          status: 'ready',
          report: {transcript: {status: 'no-audio'}},
          completedAt: '2026-12-02T00:00:00Z',
        },
      ],
    },
    busy: () => true,
  });
  await indexer.tick();
  assert.equal(indexer.read().deferredAssets, 0);
  assert.equal(indexer.read().phase, 'waiting');
  assert.deepEqual(JSON.parse(await readFile(path.join(dir, 'indexing-state.json'))).deferred, {});
});
