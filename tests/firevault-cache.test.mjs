import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, readdir, rm, symlink} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {prunePreviewCache} from '../scripts/lib-firevault-cache.mjs';

test('preview cleanup is bounded to generated thumbnails and preserves active files and originals', async (t) => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'firevault-cache-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const stale = 'a'.repeat(64) + '.jpg',
    active = 'b'.repeat(64) + '.jpg',
    link = 'c'.repeat(64) + '.jpg';
  await writeFile(path.join(directory, stale), 'cache');
  await writeFile(path.join(directory, active), 'active');
  await writeFile(path.join(directory, 'original.mp4'), 'original');
  await writeFile(path.join(directory, 'receipt.json'), 'receipt');
  await symlink(path.join(directory, 'original.mp4'), path.join(directory, link));
  const result = await prunePreviewCache(directory, {
    maxBytes: 0,
    protectedNames: new Set([active]),
  });
  assert.equal(result.removed, 1);
  assert.deepEqual(
    (await readdir(directory)).sort(),
    [active, link, 'original.mp4', 'receipt.json'].sort(),
  );
});
