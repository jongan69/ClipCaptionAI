import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {sourceUrl, recordSource, readSource} from '../scripts/lib-firevault-provenance.mjs';

test('source URL receipts remain bound to exact transferred bytes', async (t) => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'firevault-provenance-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const result = {asset: {id: 'a'.repeat(32)}, sha256: 'b'.repeat(64)};
  await recordSource(directory, result, 'https://twitch.tv/mason');
  assert.equal(
    await readSource(directory, result.asset.id, result.sha256),
    'https://twitch.tv/mason',
  );
  await assert.rejects(readSource(directory, result.asset.id, 'c'.repeat(64)), /no longer matches/);
  assert.equal(await readSource(directory, 'd'.repeat(32), result.sha256), null);
  for (const url of [
    'https://kick.com.evil.test/mason',
    'file:///tmp/test',
    'https://user:password@youtube.com/watch?v=abc',
  ])
    assert.equal(sourceUrl(url), null);
});
