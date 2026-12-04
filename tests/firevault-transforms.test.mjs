import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, rm} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {
  validateCube,
  registerTransform,
  sourceTransform,
} from '../scripts/lib-firevault-transforms.mjs';
const cube = 'LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n';
test('camera LUTs require exact source confirmation, valid data and unchanged content', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'fv-lut-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const lut = path.join(root, 'identity.cube');
  await writeFile(lut, cube);
  assert.equal(validateCube(Buffer.from(cube)).size, 2);
  assert.throws(() => validateCube(Buffer.from('LUT_3D_SIZE 2\n0 0 0')), /Incomplete/);
  const input = {
    stateDirectory: root,
    assetId: 'a'.repeat(32),
    identity: 'b'.repeat(64),
    profile: 'sony-slog3',
    gamut: 's-gamut3.cine',
    notes: 'Synthetic identity LUT fixture only',
    lut,
    confirmed: true,
  };
  await assert.rejects(registerTransform({...input, confirmed: false}), /Explicit/);
  await assert.rejects(registerTransform({...input, gamut: 'd-gamut'}), /families/);
  const row = await registerTransform(input);
  const plan = await sourceTransform(root, input.assetId, input.identity, {profile: 'sony-slog3'});
  assert.equal(plan.lutHash, row.lutHash);
  assert.match(plan.filter, /lut3d=/);
  await assert.rejects(sourceTransform(root, input.assetId, 'c'.repeat(64), null), /stale/);
  await assert.rejects(
    sourceTransform(root, input.assetId, input.identity, {profile: 'dji-dlog'}),
    /contradicts/,
  );
  await writeFile(
    path.join(root, 'Transforms', row.lutHash + '.cube'),
    cube.replace('1 1 1', '0.9 1 1'),
  );
  await assert.rejects(sourceTransform(root, input.assetId, input.identity, null), /hash changed/);
});
test('registered LUT renders through a path with spaces before SDR encoding', async (t) => {
  const {execFile} = await import('node:child_process');
  const {promisify} = await import('node:util');
  const {renderArguments} = await import('../scripts/lib-firevault-media.mjs');
  const exec = promisify(execFile),
    root = await mkdtemp(path.join(os.tmpdir(), 'fv lut-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const lut = path.join(root, 'identity.cube');
  await writeFile(lut, cube);
  const assetId = 'a'.repeat(32),
    identity = 'b'.repeat(64);
  await registerTransform({
    stateDirectory: root,
    assetId,
    identity,
    profile: 'sony-slog3',
    gamut: 's-gamut3.cine',
    notes: 'Synthetic fixture identity transform only',
    lut,
    confirmed: true,
  });
  const plan = await sourceTransform(root, assetId, identity, {profile: 'sony-slog3'});
  const input = path.join(root, 'source.mp4'),
    out = path.join(root, 'review.mp4');
  await exec('ffmpeg', [
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'testsrc2=size=160x90:rate=15',
    '-t',
    '1',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    input,
  ]);
  await exec('ffmpeg', renderArguments(input, out, {start: 0, end: 1, mute: true}, plan));
  const {stdout} = await exec('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', out]);
  assert.equal(JSON.parse(stdout).streams[0].color_transfer, 'bt709');
});
