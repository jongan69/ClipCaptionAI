import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, readFile} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {assembleStory} from '../scripts/lib-firevault-story-render.mjs';
import {probe} from '../scripts/lib-firevault-media.mjs';
const exec = promisify(execFile);
test('real assembly preserves mixed portrait/silent and landscape/audio sources and creates a decodable timeline', async (t) => {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-story-render-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const a = path.join(dir, 'portrait.mp4'),
    b = path.join(dir, 'landscape.mp4');
  await exec('ffmpeg', [
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'color=c=blue:s=90x160:r=24',
    '-t',
    '1',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    a,
  ]);
  await exec('ffmpeg', [
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'color=c=red:s=160x90:r=30',
    '-f',
    'lavfi',
    '-i',
    'sine=frequency=440:sample_rate=44100',
    '-t',
    '1',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    '-c:a',
    'aac',
    b,
  ]);
  const original = await readFile(a);
  const p = [];
  const output = await assembleStory({
    directory: dir,
    id: 'test-story',
    segments: [
      {file: a, duration: 1},
      {file: b, duration: 1},
    ],
    onProgress: (n) => p.push(n),
  });
  assert.ok(Math.abs((await probe(output)) - 2) < 0.2);
  assert.deepEqual(await readFile(a), original);
  assert.ok(p.length);
  const {stdout} = await exec('ffprobe', ['-v', 'error', '-show_streams', '-of', 'json', output]);
  const streams = JSON.parse(stdout).streams;
  assert.equal(streams[0].width, 1280);
  assert.equal(streams[0].height, 720);
  assert.equal(streams[1].codec_type, 'audio');
});
test('story intermediate renders use a hidden directory and resolve after restart', async (t) => {
  const {createGenerations} = await import('../scripts/lib-firevault-media.mjs');
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-hidden-segment-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const input = path.join(dir, 'input.mp4');
  await exec('ffmpeg', [
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'color=c=green:s=160x90:r=30',
    '-t',
    '1',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    input,
  ]);
  const catalog = {
    online: async () => {},
    resolve: async () => ({
      file: input,
      asset: {id: 'a'.repeat(32), name: 'input.mp4', bytes: 1, modified: 1},
    }),
  };
  const directory = path.join(dir, 'output');
  const service = await createGenerations({directory, catalog});
  const id = '11111111-1111-4111-8111-111111111111';
  await service.add('a'.repeat(32), 'Internal story part', {start: 0, end: 1, mute: false}, id, {
    storyId: '22222222-2222-4222-8222-222222222222',
  });
  const deadline = Date.now() + 10000;
  while (service.list()[0].status !== 'ready' && Date.now() < deadline) {
    if (service.list()[0].status === 'failed') throw new Error(service.list()[0].error);
    await new Promise((r) => setTimeout(r, 20));
  }
  const source = await service.resolve(id);
  assert.equal(path.dirname(source.file), path.join(directory, '.story-segments'));
  const restored = await createGenerations({directory, catalog});
  assert.equal((await restored.resolve(id)).file, source.file);
});
