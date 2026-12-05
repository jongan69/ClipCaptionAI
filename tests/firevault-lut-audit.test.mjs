import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, readFile, stat, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
test('audit accounts for each file without approving unknown, stale or HDR inputs', async (t) => {
  const root = await mkdtemp(path.join(tmpdir(), 'lut-audit-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const items = [],
    assets = {};
  for (const [i, profile] of ['rec709', 'hlg', 'dji-dlog2', 'unverified', 'rec709'].entries()) {
    const relative = `${i}.mp4`;
    await writeFile(path.join(root, relative), 'unchanged');
    const info = await stat(path.join(root, relative));
    const asset = {
      id: String(i),
      name: relative,
      relative,
      bytes: info.size,
      modified: info.mtimeMs,
    };
    items.push(asset);
    assets[asset.id] = {
      identity: reviewIdentity(asset),
      profile,
      status: profile === 'unverified' ? 'needs-profile-review' : 'embedded-evidence',
    };
  }
  assets['4'].identity = 'stale';
  items.push({...items[0], id: 'offline', relative: 'missing.mp4'});
  await writeFile(path.join(root, 'catalog.json'), JSON.stringify({root, items}));
  await writeFile(path.join(root, 'evidence.json'), JSON.stringify({assets}));
  await writeFile(path.join(root, 'quality.json'), JSON.stringify({assets: {}}));
  const args = [
    'scripts/firevault-lut-audit.mjs',
    '--catalog',
    path.join(root, 'catalog.json'),
    '--evidence',
    path.join(root, 'evidence.json'),
    '--quality',
    path.join(root, 'quality.json'),
    '--out',
    path.join(root, 'result'),
  ];
  const result = spawnSync(process.execPath, args, {encoding: 'utf8'});
  assert.equal(result.status, 0, result.stderr);
  const rows = (await readFile(path.join(root, 'result/clips.jsonl'), 'utf8'))
    .trim()
    .split('\n')
    .map(JSON.parse);
  assert.equal(rows.length, 6);
  assert.equal(rows[0].readiness, 'sdr-creative-look-candidate');
  assert.equal(rows[1].readiness, 'hdr-normalization-required');
  assert.equal(rows[2].readiness, 'verified-input-transform-required');
  assert.equal(rows[3].readiness, 'needs-profile-review');
  assert.equal(rows[4].readiness, 'needs-metadata-audit');
  assert.equal(rows[5].availability, 'offline');
  assert.ok(rows.every((r) => r.approvedForAutomaticLut === false));
  assert.equal(await readFile(path.join(root, '0.mp4'), 'utf8'), 'unchanged');
  assert.notEqual(spawnSync(process.execPath, args, {encoding: 'utf8'}).status, 0);
});
