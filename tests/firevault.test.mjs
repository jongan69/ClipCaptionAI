import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, writeFile, readFile, rm, symlink, rename} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {get} from 'node:http';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {createCatalog} from '../scripts/lib-firevault-catalog.mjs';
import {
  simplePlan,
  validatePlan,
  renderArguments,
  probe,
  createGenerations,
} from '../scripts/lib-firevault-media.mjs';
import {byteRange, createFireVaultServer} from '../scripts/lib-firevault-http.mjs';

const exec = promisify(execFile);
async function fixture(t) {
  const root = await mkdtemp(path.join(os.tmpdir(), 'firevault-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  await mkdir(path.join(root, 'Episodes'));
  await mkdir(path.join(root, 'Personal'));
  await writeFile(path.join(root, 'Episodes', 'Texas.mp4'), '0123456789');
  await writeFile(path.join(root, 'Personal', 'private.mp4'), 'private');
  await writeFile(path.join(root, 'Episodes', 'secret.txt'), 'secret');
  const catalog = await createCatalog(root, ['Episodes']);
  await catalog.scan();
  return {root, catalog};
}
test('catalog indexes only videos in configured folders and searches all words', async (t) => {
  const {catalog} = await fixture(t);
  assert.equal(catalog.search().total, 1);
  assert.equal(catalog.search('Texas Episodes').total, 1);
  assert.equal(catalog.search('private').total, 0);
  assert.equal(catalog.search('', 48).items.length, 0);
  assert.equal(catalog.status.phase, 'ready');
  await assert.rejects(catalog.resolve('../Personal/private.mp4'));
});
test('symlinks cannot expose excluded content', async (t) => {
  const {root} = await fixture(t);
  await symlink(path.join(root, 'Personal'), path.join(root, 'Episodes', 'escape'));
  await symlink(
    path.join(root, 'Personal', 'private.mp4'),
    path.join(root, 'Episodes', 'link.mp4'),
  );
  const catalog = await createCatalog(root, ['Episodes']);
  await catalog.scan();
  assert.equal(catalog.search().total, 1);
  const id = catalog.search().items[0].id;
  await rm(path.join(root, 'Episodes', 'Texas.mp4'));
  await symlink(
    path.join(root, 'Personal', 'private.mp4'),
    path.join(root, 'Episodes', 'Texas.mp4'),
  );
  await assert.rejects(catalog.resolve(id), /outside/);
});
test('changed sources and disconnected drive fail closed', async (t) => {
  const {root, catalog} = await fixture(t);
  const id = catalog.search().items[0].id;
  await writeFile(path.join(root, 'Episodes', 'Texas.mp4'), 'changed');
  await assert.rejects(catalog.resolve(id), /changed/);
  await rename(root, root + '-offline');
  t.after(() => rm(root + '-offline', {recursive: true, force: true}));
  await mkdir(root);
  await assert.rejects(catalog.online(), /disconnected/);
});
test('bounded prompts produce explicit plans and reject unsupported operations', () => {
  assert.deepEqual(simplePlan('Clip 10 to 30 seconds, mute', 60), {start: 10, end: 30, mute: true});
  assert.deepEqual(simplePlan('first 20 seconds', 60), {start: 0, end: 20, mute: false});
  for (const prompt of ['delete everything', 'clip 0 to 121', 'clip 50 to 100', 'clip 20 to 10'])
    assert.throws(() => simplePlan(prompt, 60));
  assert.throws(() => validatePlan({start: 0, end: 2, mute: 'false'}, 10));
});
test('byte ranges support browser playback without malformed or unsatisfiable reads', () => {
  assert.equal(byteRange(undefined, 10), null);
  assert.deepEqual(byteRange('bytes=2-5', 10), {start: 2, end: 5});
  assert.deepEqual(byteRange('bytes=8-', 10), {start: 8, end: 9});
  assert.deepEqual(byteRange('bytes=-3', 10), {start: 7, end: 9});
  assert.deepEqual(byteRange('bytes=0-100', 10), {start: 0, end: 9});
  for (const range of ['bytes=-', 'bytes=10-', 'bytes=4-2', 'bytes=0-1,3-4', 'bytes=-0'])
    assert.throws(() => byteRange(range, 10));
});
test('LAN HTTP serves media, blocks untrusted hosts and protects edit mutations', async (t) => {
  const {catalog} = await fixture(t);
  const hosts = new Set();
  const requests = [];
  const generations = {
    list: () => [],
    add: async (...args) => {
      requests.push(args);
      return {id: 'generation'};
    },
    resolve: async () => {
      throw new Error('Not ready');
    },
  };
  const server = createFireVaultServer({
    catalog,
    generations,
    plan: simplePlan,
    probe: async () => 60,
    uiRoot: path.resolve('assets/firevault'),
    hosts,
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => new Promise((resolve) => server.close(resolve)));
  const address = `127.0.0.1:${server.address().port}`;
  hosts.add(address);
  const base = `http://${address}`;
  const finishingModule = await fetch(base + '/finishing-label.js');
  assert.equal(finishingModule.status, 200);
  assert.match(await finishingModule.text(), /export function finishingLabel/);
  const response = await fetch(base + '/api/library');
  const library = await response.json();
  assert.equal(library.items.length, 1);
  const id = library.items[0].id;
  const partial = await fetch(base + '/media/' + id, {headers: {Range: 'bytes=2-5'}});
  assert.equal(partial.status, 206);
  assert.equal(await partial.text(), '2345');
  assert.equal(partial.headers.get('content-disposition'), null);
  const attachment = await fetch(base + '/media/' + id + '?download=1', {
    headers: {Range: 'bytes=2-5'},
  });
  assert.equal(attachment.status, 206);
  assert.match(attachment.headers.get('content-disposition'), /^attachment;.*Texas.mp4/);
  assert.equal(await attachment.text(), '2345');
  const headDownload = await fetch(base + '/media/' + id + '?download=1', {method: 'HEAD'});
  assert.equal(headDownload.headers.get('content-length'), '10');
  assert.equal(await headDownload.text(), '');
  for (const route of ['/mobile.js', '/mobile.css']) {
    const asset = await fetch(base + route);
    assert.equal(asset.status, 200);
    assert.ok((await asset.text()).length > 100);
  }

  assert.equal((await fetch(base + '/media/' + id, {headers: {Range: 'bytes=100-'}})).status, 416);
  assert.equal(
    (await fetch(base + '/media/' + id, {method: 'HEAD'})).headers.get('content-length'),
    '10',
  );
  const untrustedStatus = await new Promise((resolve, reject) => {
    get(base, {headers: {Host: 'evil.invalid'}}, (response) => {
      response.resume();
      resolve(response.statusCode);
    }).on('error', reject);
  });
  assert.equal(untrustedStatus, 403);
  const body = JSON.stringify({sourceId: id, prompt: 'clip 0 to 2'});
  assert.equal(
    (
      await fetch(base + '/api/plan', {
        method: 'POST',
        headers: {'Content-Type': 'application/json'},
        body,
      })
    ).status,
    400,
  );
  const headers = {'Content-Type': 'application/json', 'X-FireVault-Token': library.token};
  assert.equal(
    (
      await fetch(base + '/api/plan', {
        method: 'POST',
        headers: {...headers, Origin: 'https://evil.invalid'},
        body,
      })
    ).status,
    400,
  );
  const planned = await (await fetch(base + '/api/plan', {method: 'POST', headers, body})).json();
  assert.equal(planned.plan.end, 2);
  const created = await fetch(base + '/api/generations', {
    method: 'POST',
    headers,
    body: JSON.stringify({
      sourceId: id,
      prompt: 'clip 0 to 2',
      plan: planned.plan,
      requestId: planned.requestId,
    }),
  });
  assert.equal(created.status, 201);
  assert.equal(requests.length, 1);
  assert.equal((await fetch(base + '/missing')).status, 404);
  assert.equal((await fetch(base + '/api/library?offset=-1')).status, 400);
  assert.equal((await fetch(base + '/')).status, 200);
});
test('real FFmpeg edit creates a browser MP4 without altering its source', async (t) => {
  const {root} = await fixture(t);
  const source = path.join(root, 'sample.mp4'),
    output = path.join(root, 'edit.mp4');
  await exec('ffmpeg', [
    '-nostdin',
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'testsrc2=size=160x90:rate=10',
    '-t',
    '3',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    source,
  ]);
  const original = await readFile(source);
  await exec('ffmpeg', renderArguments(source, output, {start: 1, end: 2, mute: true}));
  assert.ok(Math.abs((await probe(output)) - 1) < 0.2);
  assert.deepEqual(await readFile(source), original);
});
test('generation restart preserves lineage and marks interrupted work failed', async (t) => {
  const {root, catalog} = await fixture(t);
  const directory = path.join(root, 'edits');
  await mkdir(directory);
  await writeFile(
    path.join(directory, 'generations.json'),
    JSON.stringify([{id: 'old', sourceId: 'source', status: 'rendering'}]),
  );
  const generations = await createGenerations({directory, catalog});
  assert.equal(generations.list()[0].status, 'failed');
  assert.equal(generations.list()[0].sourceId, 'source');
  await assert.rejects(generations.resolve('old'), /not ready/);
  await assert.rejects(generations.add('source', 'test', {}, '../escape'), /identity/);
});

test('ingest dates survive rescans and snapshot reload without inventing dates for old files', async (t) => {
  const {root, catalog} = await fixture(t);
  assert.equal(catalog.all()[0].ingestedAt, null);
  const snapshot = path.join(root, 'catalog.json');
  const saved = await createCatalog(root, ['Episodes'], {snapshot});
  await saved.addFile('Episodes/Texas.mp4', {ingestedAt: '2026-12-01T12:00:00Z'});
  await saved.scan();
  const restored = await createCatalog(root, ['Episodes'], {snapshot});
  assert.equal(restored.all()[0].ingestedAt, '2026-12-01T12:00:00Z');
  await restored.scan();
  assert.equal(restored.all()[0].ingestedAt, '2026-12-01T12:00:00Z');
});
