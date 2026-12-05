import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, readFile, rm, copyFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {
  colorPlan,
  motionEvidence,
  stabilizationPlan,
  candidateImproves,
} from '../scripts/lib-firevault-finishing-plan.mjs';
import {createFinishing} from '../scripts/lib-firevault-finishing.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
const exec = promisify(execFile);
const samples = Array.from({length: 7}, () => ({mean: 70, dark: 0, bright: 0, borderDark: 0}));
const evidence = {identity: 'source', profile: 'rec709', status: 'embedded-evidence'};
test('color decisions require current verified profiles and preserve difficult lighting', () => {
  const plan = (extra = {}) => colorPlan({evidence, identity: 'source', samples, ...extra});
  assert.equal(plan().status, 'applied-conservative-balance');
  assert.equal(plan({evidence: null}).status, 'needs-profile-review');
  assert.equal(plan({identity: 'changed'}).status, 'needs-profile-review');
  assert.equal(
    plan({evidence: {...evidence, profile: 'sony-slog3'}}).status,
    'needs-normalization',
  );
  assert.equal(plan({evidence: {...evidence, dolbyVision: true}}).status, 'needs-normalization');
  assert.equal(plan({samples: [{mean: 10, dark: 0.9, bright: 0}]}).status, 'needs-lighting-review');
  const correction = {
    inputProfile: 'rec709',
    decision: 'accepted',
    brightness: 0,
    contrast: 1,
    saturation: 1,
    gamma: 1.1,
  };
  assert.match(plan({review: {identity: 'source', correction}}).filter, /gamma=1.1/);
  assert.throws(
    () => plan({review: {identity: 'source', correction: {...correction, gamma: Infinity}}}),
    /invalid/,
  );
});
test('automatic balance holds mixed lighting and invalid exposure measurements', () => {
  for (const values of [
    [60, 65, 190],
    [70, 70, NaN],
  ]) {
    const plan = colorPlan({
      evidence,
      identity: 'source',
      samples: values.map((mean) => ({mean, dark: 0, bright: 0})),
    });
    assert.equal(plan.status, 'needs-lighting-review');
    assert.equal(plan.filter, null);
  }
  assert.equal(
    colorPlan({evidence, identity: 'source', samples: samples.map((s) => ({...s, dark: -0.2}))})
      .status,
    'needs-lighting-review',
  );
});
test('motion gate rejects insufficient evidence, overlay motion, excessive crop and regressions', () => {
  assert.equal(motionEvidence('bad').reliable, false);
  const csv =
    'header\n' +
    Array.from({length: 30}, (_, i) =>
      [i % 2 ? 3 : -3, 0, 2, 0, 0, 1, 0, 0, 0, 0, 0, 0].join(','),
    ).join('\n');
  const motion = motionEvidence(csv);
  assert.equal(motion.reliable, true);
  assert.equal(stabilizationPlan(motion, {height: 360}).apply, true);
  assert.equal(stabilizationPlan(motion, {height: 360, streamOverlay: true}).apply, false);
  assert.equal(stabilizationPlan({...motion, correctionX: 30}, {height: 360}).apply, false);
  assert.equal(stabilizationPlan({...motion, jitter: 0}, {height: 360}).status, 'not-needed');
  assert.equal(candidateImproves(motion, {reliable: true, jitter: 2}, samples, samples), true);
  assert.equal(candidateImproves(motion, {reliable: true, jitter: 6}, samples, samples), false);
  assert.equal(
    candidateImproves(
      motion,
      {reliable: true, jitter: 2},
      samples,
      samples.map((s) => ({...s, borderDark: 0.2})),
    ),
    false,
  );
});
test('real finishing applies an approved recipe to a derivative, preserves original and audio, blocks HDR', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'finishing-test-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const source = path.join(root, 'source.mp4'),
    output = path.join(root, 'edit.mp4');
  await exec('ffmpeg', [
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'testsrc2=size=320x180:rate=15',
    '-f',
    'lavfi',
    '-i',
    'sine=frequency=440',
    '-t',
    '2',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    '-c:a',
    'aac',
    source,
  ]);
  const original = await readFile(source);
  await copyFile(source, output);
  const asset = {id: 'test', name: 'TikTok source', bytes: original.length, modified: 1};
  const identity = reviewIdentity(asset);
  await writeFile(
    path.join(root, 'source-evidence.json'),
    JSON.stringify({version: 1, assets: {test: {...evidence, identity}}}),
  );
  await writeFile(
    path.join(root, 'quality.json'),
    JSON.stringify({
      reviews: {
        test: {
          identity,
          correction: {
            decision: 'accepted',
            inputProfile: 'rec709',
            brightness: 0,
            contrast: 1,
            saturation: 0.9,
            gamma: 1,
          },
        },
      },
    }),
  );
  const finishing = createFinishing({stateDirectory: root});
  await finishing.preflight({file: source, asset});
  const stages = [];
  const report = await finishing.finish({
    file: output,
    asset,
    render: (command, args) => exec(command, args),
    onStage: (s) => stages.push(s),
  });
  assert.equal(report.color.status, 'applied-approved-recipe');
  assert.equal(report.stabilization.status, 'preserved-stream-overlay');
  assert.equal(report.publicationAuthorized, false);
  assert.deepEqual(await readFile(source), original);
  assert.notDeepEqual(await readFile(output), original);
  const {stdout} = await exec('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', output]);
  assert.equal(
    JSON.parse(stdout).streams.some((s) => s.codec_type === 'audio'),
    true,
  );
  assert.ok(stages.includes('verifying-finished-video'));
  const hdr = path.join(root, 'hdr.mp4');
  await exec('ffmpeg', ['-v', 'error', '-i', source, '-c', 'copy', '-color_trc', 'smpte2084', hdr]);
  // A declared HDR input cannot silently enter the 8-bit SDR renderer.
  await writeFile(
    path.join(root, 'source-evidence.json'),
    JSON.stringify({version: 1, assets: {test: {...evidence, identity, dolbyVision: true}}}),
  );
  await assert.rejects(finishing.preflight({file: hdr, asset}), /normalization/);
});
test('real stabilization reduces bounded camera jitter and never authorizes posting', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'finishing-motion-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  let seed = 42;
  const cells = Array.from({length: 21}, () =>
    Array.from({length: 35}, () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed >>> 30 > 1 ? 40 : 210;
    }),
  );
  const pixels = Buffer.alloc(680 * 400 * 3);
  for (let y = 0; y < 400; y++)
    for (let x = 0; x < 680; x++) {
      pixels.fill(
        cells[Math.floor(y / 20)][Math.floor(x / 20)],
        (y * 680 + x) * 3,
        (y * 680 + x + 1) * 3,
      );
    }
  const still = path.join(root, 'texture.ppm'),
    file = path.join(root, 'edit.mp4');
  await writeFile(still, Buffer.concat([Buffer.from('P6\n680 400\n255\n'), pixels]));
  await exec('ffmpeg', [
    '-v',
    'error',
    '-loop',
    '1',
    '-framerate',
    '15',
    '-i',
    still,
    '-t',
    '3',
    '-vf',
    "crop=640:360:x='20+2*mod(n,2)':y=20",
    '-c:v',
    'libx264',
    '-threads',
    '1',
    file,
  ]);
  const report = await createFinishing({stateDirectory: root}).finish({
    file,
    asset: {id: 'camera', name: 'camera'},
    render: (command, args) => exec(command, args),
  });
  assert.equal(report.stabilization.status, 'applied');
  assert.ok(report.stabilization.afterJitter <= report.stabilization.beforeJitter * 0.8);
  assert.equal(report.color.status, 'needs-profile-review');
  assert.equal(report.publicationAuthorized, false);
});
