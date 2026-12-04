import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, readFile, stat, rm} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
const exec = promisify(execFile);
test('evidence CLI binds sources, preserves media and refuses output collisions', async (t) => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'fv-source-evidence-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const media = path.join(directory, 'source.mp4');
  await writeFile(media, 'original bytes');
  const info = await stat(media),
    id = 'a'.repeat(32);
  const catalog = path.join(directory, 'catalog.json'),
    audit = path.join(directory, 'audit.jsonl'),
    out = path.join(directory, 'evidence.json');
  await writeFile(
    catalog,
    JSON.stringify({
      root: directory,
      items: [{id, relative: 'source.mp4', bytes: info.size, modified: info.mtimeMs}],
    }),
  );
  await writeFile(
    audit,
    JSON.stringify({
      id,
      identity: {bytes: info.size, mtimeNs: info.mtimeMs * 1e6},
      tags: {encoder: 'DJI OsmoAction6'},
      video: [{color_transfer: 'bt709'}],
      status: 'unknown',
    }) + '\n',
  );
  const args = [
    'scripts/firevault-source-evidence.mjs',
    '--catalog',
    catalog,
    '--audit',
    audit,
    '--out',
    out,
    '--json',
  ];
  const {stdout} = await exec(process.execPath, args);
  assert.equal(JSON.parse(stdout).audited, 1);
  assert.equal(JSON.parse(await readFile(out, 'utf8')).assets[id].source, 'Action 6');
  assert.equal(await readFile(media, 'utf8'), 'original bytes');
  await writeFile(media, 'changed');
  await exec(process.execPath, args);
  assert.equal(JSON.parse(await readFile(out, 'utf8')).assets[id].status, 'source-changed');
  for (const collision of [media, catalog]) {
    const bad = [...args];
    bad[bad.indexOf('--out') + 1] = collision;
    await assert.rejects(exec(process.execPath, bad), /separate JSON evidence/);
  }
  await writeFile(out, JSON.stringify({version: 1, records: {owner: 'keep'}}));
  await assert.rejects(exec(process.execPath, args), /Refusing to replace/);
  assert.equal(JSON.parse(await readFile(out, 'utf8')).records.owner, 'keep');
});
