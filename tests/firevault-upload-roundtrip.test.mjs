import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, rm, readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {randomUUID} from 'node:crypto';
import {createCatalog} from '../scripts/lib-firevault-catalog.mjs';
import {createUploads} from '../scripts/lib-firevault-upload.mjs';
import {createResumableUploads} from '../scripts/lib-firevault-resume.mjs';
import {createReviews} from '../scripts/lib-firevault-review.mjs';
import {createFireVaultServer} from '../scripts/lib-firevault-http.mjs';
import {uploadAgentFile} from '../scripts/lib-firevault-agent-upload.mjs';
import {probe} from '../scripts/lib-firevault-media.mjs';

test('real exported video returns once, plays by range, and survives review restart', async (t) => {
  const root = await mkdtemp(path.join(tmpdir(), 'firevault-roundtrip-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const directory = path.join(root, 'Uploads'),
    file = path.join(root, 'editor-export.mp4');
  await mkdir(directory);
  await promisify(execFile)('ffmpeg', [
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'color=c=blue:s=160x90:r=10',
    '-t',
    '1',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    '-pix_fmt',
    'yuv420p',
    file,
  ]);
  const catalog = await createCatalog(root, ['Uploads']);
  const uploads = await createUploads({root, directory, catalog, probe});
  const reviewFile = path.join(root, 'reviews.json');
  const reviews = await createReviews({file: reviewFile});
  const hosts = new Set();
  const server = createFireVaultServer({
    catalog,
    uploads,
    reviews,
    resumable: createResumableUploads({directory, catalog, uploads}),
    generations: {list: () => []},
    hosts,
    probe,
    uiRoot: path.resolve('assets/firevault'),
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => server.close(resolve)));
  const host = `127.0.0.1:${server.address().port}`,
    base = `http://${host}`;
  hosts.add(host);
  const requestId = randomUUID();
  const first = await uploadAgentFile({base, file, requestId});
  const retry = await uploadAgentFile({base, file, requestId});
  assert.equal(first.asset.id, retry.asset.id);
  assert.equal(retry.reused, true);
  assert.equal(catalog.all().length, 1);
  const {asset, media} = await (await fetch(`${base}/api/assets/${first.asset.id}`)).json();
  const range = await fetch(base + media, {headers: {Range: 'bytes=0-31'}});
  assert.equal(range.status, 206);
  assert.deepEqual(Buffer.from(await range.arrayBuffer()), (await readFile(file)).subarray(0, 32));
  const token = (await (await fetch(base + '/api/library')).json()).token;
  const response = await fetch(base + '/api/review', {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-FireVault-Token': token},
    body: JSON.stringify({
      id: asset.id,
      identity: asset.identity,
      revision: 0,
      role: 'edit',
      decision: 'shortlisted',
      notes: 'Isolated fixture review',
    }),
  });
  assert.equal(response.status, 200);
  const shortlist = await (await fetch(base + '/api/library?view=shortlist')).json();
  assert.equal(shortlist.items[0].id, asset.id);
  const restored = await createReviews({file: reviewFile});
  assert.equal(restored.decorate(asset).review.decision, 'shortlisted');
  assert.equal(restored.decorate(asset).review.stale, false);
});
