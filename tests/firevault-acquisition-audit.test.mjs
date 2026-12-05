import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, readFile, rm, stat} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
const run = promisify(execFile);
test('acquisition audit resumes unchanged evidence and records stale sources without probing', async () => {
  const root = await mkdtemp(path.join(tmpdir(), 'acquisition-'));
  try {
    const video = path.join(root, 'source.mp4');
    await writeFile(video, 'original');
    const info = await stat(video),
      id = 'a'.repeat(32);
    const row = {
      id,
      relative: 'source.mp4',
      identity: {bytes: info.size, mtimeNs: info.mtimeMs * 1e6},
      tags: {encoder: 'camera'},
      acquisitionAudit: {status: 'complete'},
    };
    const catalog = path.join(root, 'catalog.json'),
      audit = path.join(root, 'prior.jsonl');
    await writeFile(catalog, JSON.stringify({root, items: [{id, relative: 'source.mp4'}]}));
    await writeFile(audit, JSON.stringify(row) + '\n');
    await writeFile(path.join(root, 'records.jsonl'), JSON.stringify(row) + '\n');
    const args = [
      'scripts/firevault-acquisition-audit.mjs',
      '--catalog',
      catalog,
      '--audit',
      audit,
      '--out',
      root,
    ];
    const result = await run(process.execPath, args);
    assert.equal(JSON.parse(result.stdout).reused, 1);
    await writeFile(video, 'original changed');
    await assert.rejects(run(process.execPath, args), (error) => error.code === 2);
    const rows = (await readFile(path.join(root, 'records.jsonl'), 'utf8'))
      .trim()
      .split('\n')
      .map(JSON.parse);
    assert.equal(rows.length, 2);
    assert.match(rows[1].acquisitionAudit.message, /Source changed/);
    assert.equal(await readFile(video, 'utf8'), 'original changed');
  } finally {
    await rm(root, {recursive: true, force: true});
  }
});

test('acquisition scan retains safe camera settings and excludes private metadata', async () => {
  const {mkdir, chmod} = await import('node:fs/promises');
  const root = await mkdtemp(path.join(tmpdir(), 'acquisition-probe-'));
  try {
    const video = path.join(root, 'source.mp4'),
      bin = path.join(root, 'bin');
    await mkdir(bin);
    await writeFile(video, 'fixture');
    const info = await stat(video),
      id = 'b'.repeat(32);
    const probe = path.join(bin, 'ffprobe');
    await writeFile(
      probe,
      '#!/bin/sh\nprintf \'%s\\n\' \'{"format":{"tags":{"com.dji.camera.LensType":"20mm F2","com.dji.camera.WhiteBalanceKelvin":"5600","serial":"private","location":"private","comment":"private"}}}\'\n',
    );
    await chmod(probe, 0o700);
    const catalog = path.join(root, 'catalog.json'),
      audit = path.join(root, 'prior.jsonl');
    await writeFile(catalog, JSON.stringify({root, items: [{id, relative: 'source.mp4'}]}));
    await writeFile(
      audit,
      JSON.stringify({
        id,
        relative: 'source.mp4',
        identity: {bytes: info.size, mtimeNs: info.mtimeMs * 1e6},
        evidence: [{source: 'retained sidecar'}],
      }) + '\n',
    );
    await run(
      process.execPath,
      [
        'scripts/firevault-acquisition-audit.mjs',
        '--catalog',
        catalog,
        '--audit',
        audit,
        '--out',
        root,
      ],
      {env: {...process.env, PATH: `${bin}:${process.env.PATH}`}},
    );
    const row = JSON.parse((await readFile(path.join(root, 'records.jsonl'), 'utf8')).trim());
    assert.equal(row.acquisitionAudit.status, 'complete');
    assert.equal(row.tags['com.dji.camera.LensType'], '20mm F2');
    assert.deepEqual(row.evidence, [{source: 'retained sidecar'}]);
    assert.equal(JSON.stringify(row).includes('private'), false);
    assert.equal(await readFile(video, 'utf8'), 'fixture');
  } finally {
    await rm(root, {recursive: true, force: true});
  }
});
