import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, writeFile, rm} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
const run = promisify(execFile);
const script = fileURLToPath(new URL('../tools/verify-content-release.mjs', import.meta.url));
test('paired release gate rejects untagged, dirty and divergent checkouts', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'content-release-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const repos = [path.join(root, 'local'), path.join(root, 'cloud')];
  for (const repo of repos) {
    await mkdir(path.join(repo, 'contracts'), {recursive: true});
    await writeFile(
      path.join(repo, 'contracts/content-system-v1.json'),
      JSON.stringify({id: 'clipcaptionai.content-system', version: 1, release: '2026.12.05.1'}),
    );
    await run('git', ['init', '-q', repo]);
    await run('git', ['-C', repo, 'add', '.']);
    await run('git', [
      '-C',
      repo,
      '-c',
      'user.name=Fixture',
      '-c',
      'user.email=fixture@example.invalid',
      'commit',
      '-qm',
      'fixture',
    ]);
  }
  const verify = (...args) => run(process.execPath, [script, ...repos, ...args]);
  await assert.rejects(verify(), /immutable tag/);
  const candidate = JSON.parse((await verify('--candidate')).stdout);
  assert.equal(candidate.releaseReady, false);
  for (const repo of repos) await run('git', ['-C', repo, 'tag', 'content/2026.12.05.1']);
  assert.equal(JSON.parse((await verify()).stdout).releaseReady, true);
  await writeFile(path.join(repos[0], 'unexpected'), 'dirty');
  await assert.rejects(verify(), /clean at immutable tag/);
  await rm(path.join(repos[0], 'unexpected'));
  await writeFile(
    path.join(repos[1], 'contracts/content-system-v1.json'),
    JSON.stringify({id: 'clipcaptionai.content-system', version: 1, release: '2026.12.05.2'}),
  );
  await assert.rejects(verify('--candidate'), /digests differ/);
});
