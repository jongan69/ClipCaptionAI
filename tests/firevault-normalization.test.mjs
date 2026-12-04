import test from 'node:test';
import assert from 'node:assert/strict';
import {normalizationPlan} from '../scripts/lib-firevault-normalization.mjs';
import {renderArguments} from '../scripts/lib-firevault-media.mjs';
const hdr = {
  color_transfer: 'arib-std-b67',
  color_primaries: 'bt2020',
  color_space: 'bt2020nc',
  color_range: 'tv',
};
test('HDR transform requires exact supported signal metadata and rejects stale or Dolby evidence', () => {
  const plan = normalizationPlan(hdr, null, 'identity');
  assert.match(plan.filter, /tin=arib-std-b67/);
  assert.equal(plan.outputProfile, 'rec709');
  assert.throws(
    () => normalizationPlan({...hdr, color_primaries: undefined}, null, 'x'),
    /explicit/,
  );
  assert.throws(() => normalizationPlan(hdr, {identity: 'old'}, 'new'), /stale/);
  assert.throws(() => normalizationPlan(hdr, {identity: 'x', dolbyVision: true}, 'x'), /Dolby/);
  assert.equal(normalizationPlan({color_transfer: 'bt709'}, null, 'x'), null);
  const args = renderArguments('source', 'out', {start: 0, end: 2, mute: false}, plan);
  assert.ok(args[args.indexOf('-vf') + 1].startsWith('zscale='));
  assert.equal(args[args.indexOf('-color_trc') + 1], 'bt709');
});
test('real HLG input becomes a tagged SDR review derivative without changing its source', async (t) => {
  const {mkdtemp, rm, readFile} = await import('node:fs/promises');
  const {execFile} = await import('node:child_process');
  const {promisify} = await import('node:util');
  const {createFinishing} = await import('../scripts/lib-firevault-finishing.mjs');
  const exec = promisify(execFile),
    root = await mkdtemp('/tmp/fv-hdr-test-');
  t.after(() => rm(root, {recursive: true, force: true}));
  const source = root + '/hlg.mp4',
    out = root + '/sdr.mp4';
  await exec('ffmpeg', [
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'testsrc2=size=320x180:rate=15',
    '-t',
    '1',
    '-vf',
    'setparams=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc:range=limited',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    '-pix_fmt',
    'yuv420p10le',
    '-color_primaries',
    'bt2020',
    '-color_trc',
    'arib-std-b67',
    '-colorspace',
    'bt2020nc',
    '-color_range',
    'tv',
    source,
  ]);
  const original = await readFile(source),
    finisher = createFinishing({stateDirectory: root});
  const plan = await finisher.preflight({file: source, asset: {id: 'fixture'}});
  assert.equal(plan.inputTransfer, 'arib-std-b67');
  await exec(plan.command, renderArguments(source, out, {start: 0, end: 1, mute: true}, plan));
  const report = await finisher.finish({
    file: out,
    asset: {id: 'fixture'},
    normalization: plan,
    render: (command, args) => exec(command, args),
  });
  assert.equal(report.normalization.method, 'linear-light-hable-v1');
  const {stdout} = await exec('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', out]);
  const stream = JSON.parse(stdout).streams[0];
  assert.equal(stream.color_transfer, 'bt709');
  assert.equal(stream.color_primaries, 'bt709');
  assert.equal(stream.pix_fmt, 'yuv420p');
  assert.deepEqual(await readFile(source), original);
});
