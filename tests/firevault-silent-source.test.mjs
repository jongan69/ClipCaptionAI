import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, readFile} from 'node:fs/promises';
import {execFileSync, spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {indexingCoverage} from '../scripts/lib-firevault-coverage.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';

test('Rust inspects silent video without Whisper; real audio still reports missing model', async (t) => {
  const dir = await mkdtemp(path.join(tmpdir(), 'fv-silent-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const binary = path.resolve('rust/firevault/target/release/firevault-frames');
  for (const audio of [false, true]) {
    const source = path.join(dir, `${audio}.mp4`);
    const args = ['-v', 'error', '-f', 'lavfi', '-i', 'color=c=blue:s=320x180:r=10'];
    if (audio) args.push('-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=16000');
    execFileSync('ffmpeg', [...args, '-t', '1', '-c:v', 'libx264', '-threads', '1', source]);
    const before = createHash('sha256')
      .update(await readFile(source))
      .digest('hex');
    const asset = {id: 'a'.repeat(32), name: 'silent.mp4', bytes: 100, modified: 1};
    const result = spawnSync(binary, {
      encoding: 'utf8',
      input: JSON.stringify({
        source,
        output: path.join(dir, `frames-${audio}`),
        assetId: asset.id,
        identity: reviewIdentity(asset),
        times: [0.5],
        fullResolution: false,
        transcribe: true,
        model: null,
      }),
    });
    assert.equal(result.status, 0, result.stderr);
    const report = JSON.parse(result.stdout);
    assert.equal(report.transcript.status, audio ? 'failed' : 'no-audio');
    assert.deepEqual(report.transcript.segments, []);
    assert.equal(
      createHash('sha256')
        .update(await readFile(source))
        .digest('hex'),
      before,
    );
    if (!audio) {
      const c = indexingCoverage(
        [asset],
        [{assetId: asset.id, identity: reviewIdentity(asset), status: 'ready', report}],
      );
      assert.equal(c.complete, 1);
      assert.equal(c.silent, 1);
      assert.equal(c.transcribedSeconds, 0);
      assert.equal(c.rows[0].inspectedSeconds, 1);
    } else assert.match(report.transcript.error, /No local transcription model/);
  }
});
