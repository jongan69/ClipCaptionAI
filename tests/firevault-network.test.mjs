import {contentRelease} from '../scripts/lib-firevault-release.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, writeFile, readFile, rm, readdir} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {createCatalog} from '../scripts/lib-firevault-catalog.mjs';
import {createCloudLibrary, normalizeCloudClip} from '../scripts/lib-firevault-cloud.mjs';
import {createSources} from '../scripts/lib-firevault-sources.mjs';
import {createUploads, uploadName} from '../scripts/lib-firevault-upload.mjs';
import {createFireVaultServer} from '../scripts/lib-firevault-http.mjs';
import {simplePlan} from '../scripts/lib-firevault-media.mjs';

const cloudId = '12345678-1234-1234-1234-123456789abc';
async function fixture(t) {
  const root = await mkdtemp(path.join(os.tmpdir(), 'firevault-net-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  return root;
}
async function serve(t, options) {
  const hosts = new Set(),
    server = createFireVaultServer({
      ...options,
      hosts,
      plan: simplePlan,
      probe: async () => 60,
      uiRoot: path.resolve('assets/firevault'),
    });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const host = `127.0.0.1:${server.address().port}`;
  hosts.add(host);
  t.after(() => new Promise((resolve) => server.close(resolve)));
  return `http://${host}`;
}
test('persisted catalog is immediately searchable before a new scan', async (t) => {
  const root = await fixture(t);
  await mkdir(path.join(root, 'Videos'));
  await writeFile(path.join(root, 'Videos', 'sample.mp4'), 'sample');
  const snapshot = path.join(root, 'catalog.json');
  const first = await createCatalog(root, ['Videos'], {snapshot});
  await first.scan();
  assert.equal(first.status.percent, 100);
  assert.equal(first.status.processed, 1);
  const restored = await createCatalog(root, ['Videos'], {snapshot});
  assert.equal(restored.search().total, 1);
  assert.equal(restored.status.phase, 'discovering');
  const different = await createCatalog(root, ['Other'], {snapshot});
  assert.equal(different.search().total, 0);
});
test('cloud normalization accepts only matching VM preview paths and minimal metadata', () => {
  assert.equal(normalizeCloudClip({id: '../secret', name: 'bad'}), null);
  const safe = normalizeCloudClip({
    id: cloudId,
    name: 'stream.mp4',
    preview: `/api/clips/${cloudId}/video`,
    status: 'completed',
    secret: 'never expose',
    percent: 200,
  });
  assert.equal(safe.source, 'vm');
  assert.equal(safe.percent, 100);
  assert.equal(safe.secret, undefined);
  assert.equal(
    normalizeCloudClip({id: cloudId, name: 'bad', preview: 'http://127.0.0.1/private'}).preview,
    null,
  );
});
test('cloud refresh coalesces concurrent requests and preserves cached clips on outage', async (t) => {
  const root = await fixture(t);
  let calls = 0,
    fail = false;
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    snapshot: path.join(root, 'cloud.json'),
    fetcher: async () => {
      calls++;
      if (fail) throw new Error('offline');
      return Response.json({
        ok: true,
        integration: {release: contentRelease},
        clips: [
          {
            id: cloudId,
            name: 'Mason clip',
            status: 'completed',
            preview: `/api/clips/${cloudId}/video`,
          },
        ],
      });
    },
  });
  await Promise.all([cloud.refresh(), cloud.refresh()]);
  assert.equal(calls, 1);
  assert.equal(cloud.all('Mason').length, 1);
  fail = true;
  await cloud.refresh();
  assert.equal(cloud.status.phase, 'offline');
  assert.equal(cloud.all().length, 1);
  const restored = await createCloudLibrary({
    origin: 'https://vm.example.test',
    snapshot: path.join(root, 'cloud.json'),
  });
  assert.equal(restored.all().length, 1);
  assert.equal(restored.status.phase, 'cached');
});
test('combined library paginates sources and proxies ranged VM video', async (t) => {
  const root = await fixture(t);
  await mkdir(path.join(root, 'Videos'));
  await writeFile(path.join(root, 'Videos', 'local.mp4'), 'local');
  const catalog = await createCatalog(root, ['Videos']);
  await catalog.scan();
  const requests = [];
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async (url, options) => {
      requests.push({url, range: options.headers?.Range});
      if (url.endsWith('/api/clips'))
        return Response.json({
          ok: true,
          integration: {release: contentRelease},
          clips: [
            {
              id: cloudId,
              name: 'VM video',
              status: 'completed',
              preview: `/api/clips/${cloudId}/video`,
            },
          ],
        });
      return new Response('abcd', {
        status: 206,
        headers: {
          'Content-Type': 'video/mp4',
          'Content-Range': 'bytes 0-3/100',
          'Content-Length': '4',
        },
      });
    },
  });
  await cloud.refresh();
  const base = await serve(t, {catalog, cloud, generations: {list: () => []}});
  const all = await (await fetch(base + '/api/library')).json();
  assert.equal(all.total, 2);
  const vm = await (await fetch(base + '/api/library?scope=vm')).json();
  assert.equal(vm.total, 1);
  assert.equal(vm.items[0].source, 'vm');
  const response = await fetch(base + `/cloud/${cloudId}/video`, {headers: {Range: 'bytes=0-3'}});
  assert.equal(response.status, 206);
  assert.equal(await response.text(), 'abcd');
  assert.equal(requests.at(-1).range, 'bytes=0-3');
  const status = await (await fetch(base + '/api/status')).json();
  assert.equal(status.cloud.count, 1);
});
test('uploads stay private until verified, then become catalog entries', async (t) => {
  const root = await fixture(t),
    directory = path.join(root, 'Uploads');
  const catalog = await createCatalog(root, ['Uploads']);
  await catalog.scan();
  const uploads = await createUploads({
    root,
    directory,
    catalog,
    probe: async (file) => {
      assert.equal(await readFile(file, 'utf8'), 'video');
      return 5;
    },
  });
  const base = await serve(t, {catalog, uploads, generations: {list: () => []}});
  const token = (await (await fetch(base + '/api/library')).json()).token;
  const response = await fetch(base + '/api/uploads?name=test.mp4', {
    method: 'POST',
    headers: {'X-FireVault-Token': token, 'Content-Type': 'application/octet-stream'},
    body: 'video',
  });
  assert.equal(response.status, 201);
  assert.equal(catalog.search().total, 1);
  assert.match((await response.json()).sha256, /^[a-f0-9]{64}$/);
  assert.equal((await readdir(directory)).filter((name) => name.endsWith('.part')).length, 0);
  assert.throws(() => uploadName('secret.txt'));
  assert.equal(uploadName('../../safe.mp4'), 'safe.mp4');
});
test('failed video validation removes partial upload and exposes no asset', async (t) => {
  const root = await fixture(t),
    directory = path.join(root, 'Uploads');
  const catalog = await createCatalog(root, ['Uploads']);
  const uploads = await createUploads({
    root,
    directory,
    catalog,
    probe: async () => {
      throw new Error('Invalid video');
    },
  });
  const base = await serve(t, {catalog, uploads, generations: {list: () => []}});
  const token = (await (await fetch(base + '/api/library')).json()).token;
  const response = await fetch(base + '/api/uploads?name=test.mp4', {
    method: 'POST',
    headers: {'X-FireVault-Token': token},
    body: 'bad',
  });
  assert.equal(response.status, 400);
  assert.equal(catalog.search().total, 0);
  assert.deepEqual(await readdir(directory), []);
});
test('device discovery adds sources and marks disconnected media offline', async (t) => {
  const root = await fixture(t),
    cardRoot = path.join(root, 'SD');
  await mkdir(cardRoot);
  let connected = true;
  const primary = {
    status: {online: true, count: 0, label: 'primary'},
    online: async () => {},
    all: () => [],
    has: () => false,
    scan: async () => {},
  };
  const factory = async () => ({
    status: {online: true, count: 1, label: 'SD card'},
    online: async function () {
      this.status.online = connected;
      if (!connected) throw new Error('Disconnected');
    },
    all: () => [{id: 'card-video', name: 'card.mp4'}],
    has: (id) => id === 'card-video',
    scan: async () => {},
    resolve: async () => ({file: 'card.mp4'}),
  });
  const sources = await createSources({
    primary,
    primaryRoot: root,
    stateDirectory: root,
    factory,
    discover: async () => (connected ? [{root: cardRoot, uuid: 'card', label: 'SD card'}] : []),
  });
  await sources.refresh();
  assert.equal(sources.all().length, 1);
  assert.equal(sources.all()[0].offline, false);
  connected = false;
  await sources.refresh();
  assert.equal(sources.all()[0].offline, true);
  connected = true;
  await sources.refresh();
  assert.equal(sources.all()[0].offline, false);
});

test('VM copy uses approved media only, reports progress and coalesces completed copies', async () => {
  let downloads = 0;
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async (url) => {
      if (url.endsWith('/api/clips'))
        return Response.json({
          ok: true,
          integration: {release: contentRelease},
          clips: [{id: cloudId, name: 'stream.mov', preview: `/api/clips/${cloudId}/video`}],
        });
      downloads++;
      return new Response('video', {headers: {'Content-Length': '5'}});
    },
  });
  await cloud.refresh();
  const uploads = {
    receive: async (input, name, progress) => {
      assert.equal(name, 'stream.mp4');
      assert.equal(input.headers['content-length'], '5');
      let text = '';
      for await (const chunk of input) text += chunk.toString();
      assert.equal(text, 'video');
      progress(100);
      return {asset: {id: 'local-copy', source: 'local'}};
    },
  };
  await assert.rejects(cloud.importVideo('missing', uploads), /no available video/);
  assert.equal((await cloud.importVideo(cloudId, uploads)).id, 'local-copy');
  assert.equal((await cloud.importVideo(cloudId, uploads)).id, 'local-copy');
  assert.equal(downloads, 1);
  assert.equal(cloud.transfers()[0].percent, 100);
});

test('failed VM copies stay retryable and surface the failure', async () => {
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async (url) =>
      url.endsWith('/api/clips')
        ? Response.json({
            ok: true,
            integration: {release: contentRelease},
            clips: [{id: cloudId, name: 'clip.mp4', preview: `/api/clips/${cloudId}/video`}],
          })
        : new Response('gone', {status: 404}),
  });
  await cloud.refresh();
  await assert.rejects(cloud.importVideo(cloudId, {}), /404/);
  assert.equal(cloud.transfers()[0].status, 'failed');
  await assert.rejects(cloud.importVideo(cloudId, {}), /404/);
});

test('available-only browsing hides unavailable VM records without deleting history', async (t) => {
  const root = await fixture(t),
    catalog = await createCatalog(root, ['Videos']);
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async () =>
      Response.json({
        ok: true,
        integration: {release: contentRelease},
        clips: [
          {id: cloudId, name: 'expired.mp4', status: 'completed', mediaRemovedAt: '2026-01-01'},
        ],
      }),
  });
  await cloud.refresh();
  const base = await serve(t, {catalog, cloud, generations: {list: () => []}});
  const available = await (await fetch(base + '/api/library?available=true')).json();
  assert.equal(available.total, 0);
  const history = await (await fetch(base + '/api/library')).json();
  assert.equal(history.total, 1);
  assert.equal(history.items[0].mediaRemoved, true);
});

test('YouTube clips retain canonical source lineage and filter separately', async (t) => {
  const root = await fixture(t),
    catalog = await createCatalog(root, ['Videos']);
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async () =>
      Response.json({
        ok: true,
        integration: {release: contentRelease},
        clips: [
          {
            id: cloudId,
            name: 'Roadrunners highlight',
            preview: `/api/clips/${cloudId}/video`,
            youtube: {
              id: 'NYJN6gQLCuo',
              url: 'https://evil.invalid',
              channel: 'RoadRunners TV',
              start: 12,
              end: 44,
              review: true,
            },
          },
        ],
      }),
  });
  await cloud.refresh();
  const base = await serve(t, {catalog, cloud, generations: {list: () => []}});
  const data = await (await fetch(base + '/api/library?scope=youtube')).json();
  assert.equal(data.total, 1);
  assert.equal(data.items[0].youtube.url, 'https://www.youtube.com/watch?v=NYJN6gQLCuo');
  assert.equal(data.items[0].youtube.start, 12);
  assert.equal(data.items[0].location, 'YouTube clips');
});
test('YouTube source status exposes the sign-in blocker and caches reads', async () => {
  let calls = 0;
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async () => {
      calls++;
      return Response.json({
        ok: true,
        settings: {
          enabled: false,
          review: true,
          title: 'RoadRunners TV',
          message: 'Sign-in required',
          privateField: 'not exposed',
        },
        sessionConfigured: false,
        videos: [{id: 'NYJN6gQLCuo', status: 'needs-signin'}],
      });
    },
  });
  const state = await cloud.youtubeStatus();
  assert.equal(state.settings.enabled, false);
  assert.equal(state.sessionConfigured, false);
  assert.equal(state.settings.privateField, undefined);
  assert.equal(state.videos[0].status, 'needs-signin');
  await cloud.youtubeStatus();
  assert.equal(calls, 1);
});

test('YouTube start refuses missing owner session without mutating the VM', async () => {
  let writes = 0;
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async (url, options) => {
      if (options.method) writes++;
      return Response.json({
        ok: true,
        settings: {url: 'https://www.youtube.com/@roadrunnerstvlive'},
        videos: [],
        sessionConfigured: false,
      });
    },
  });
  await assert.rejects(cloud.startYouTube(), /Connect YouTube/);
  assert.equal(writes, 0);
});
test('YouTube start retains the saved channel, forces review and retries blocked source IDs', async () => {
  const calls = [];
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async (url, options) => {
      if (options.method) {
        calls.push({url, method: options.method, body: JSON.parse(options.body)});
        return Response.json({ok: true});
      }
      return Response.json({
        ok: true,
        settings: {url: 'https://www.youtube.com/@roadrunnerstvlive'},
        sessionConfigured: true,
        videos: [{id: 'NYJN6gQLCuo', status: 'needs-signin'}],
      });
    },
  });
  await cloud.startYouTube();
  assert.deepEqual(calls[0].body, {
    url: 'https://www.youtube.com/@roadrunnerstvlive',
    enabled: true,
    review: true,
  });
  assert.match(calls[1].url, /NYJN6gQLCuo\/retry$/);
});

test('review endpoint groups versions while full search retains every source', async (t) => {
  const rows = [
    {id: 'a', name: 'Moment - v02.mp4', source: 'local', folder: 'Short Videos', modified: 2},
    {id: 'b', name: 'Moment - v01.mp4', source: 'local', folder: 'Short Videos', modified: 1},
    {id: 'c', name: 'C1132.MP4', source: 'local', folder: 'Camera', modified: 0},
  ];
  const origin = await serve(t, {
    catalog: {all: () => rows, status: {}},
    generations: {list: () => []},
  });
  const review = await (await fetch(origin + '/api/library?view=review')).json();
  assert.equal(review.total, 1);
  assert.equal(review.archiveTotal, 3);
  assert.equal(review.items[0].versions.length, 2);
  const all = await (await fetch(origin + '/api/library')).json();
  assert.equal(all.total, 3);
  assert.equal(
    all.items.some((item) => item.id === 'c'),
    true,
  );
});

test('saved review is token protected and appears in shortlist after restart', async (t) => {
  const {createReviews} = await import('../scripts/lib-firevault-review.mjs');
  const root = await fixture(t);
  await mkdir(path.join(root, 'Videos'));
  await writeFile(path.join(root, 'Videos', 'draft.mp4'), 'media');
  const catalog = await createCatalog(root, ['Videos']);
  await catalog.scan();
  const file = path.join(root, 'reviews.json'),
    reviews = await createReviews({file});
  const origin = await serve(t, {catalog, reviews, generations: {list: () => []}});
  const session = await (await fetch(origin + '/api/library')).json();
  const asset = session.items[0];
  const input = {
    id: asset.id,
    identity: asset.identity,
    revision: 0,
    role: 'edit',
    decision: 'shortlisted',
    notes: 'Keep this one',
  };
  const blocked = await fetch(origin + '/api/review', {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: JSON.stringify(input),
  });
  assert.equal(blocked.status, 400);
  const saved = await fetch(origin + '/api/review', {
    method: 'POST',
    headers: {'Content-Type': 'application/json', 'X-FireVault-Token': session.token},
    body: JSON.stringify(input),
  });
  assert.equal(saved.status, 200);
  const shortlist = await (await fetch(origin + '/api/library?view=shortlist')).json();
  assert.equal(shortlist.total, 1);
  assert.equal(shortlist.items[0].review.notes, input.notes);
  const restored = await createReviews({file});
  assert.equal(restored.decorate(catalog.all()[0]).review.decision, 'shortlisted');
  const review = await (await fetch(origin + '/api/library?view=review')).json();
  assert.equal(review.total, 0);
  assert.equal((await (await fetch(origin + '/api/library')).json()).total, 1);
});

test('automatic VM mirror waits for quiet and only copies completed edits once', async () => {
  let quiet = false;
  const imported = [];
  const rawId = '22345678-1234-1234-1234-123456789abc';
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    beforeTransfer: async () => {
      if (!quiet) throw new Error('Network busy');
    },
    importer: async (row) => {
      imported.push(row.id);
      return {id: 'local'};
    },
    fetcher: async () =>
      Response.json({
        ok: true,
        integration: {release: contentRelease},
        clips: [
          {
            id: rawId,
            name: 'raw.mp4',
            librarySource: true,
            status: 'completed',
            preview: `/api/clips/${rawId}/original`,
          },
          {
            id: cloudId,
            name: 'edit.mp4',
            status: 'completed',
            preview: `/api/clips/${cloudId}/video`,
          },
        ],
      }),
  });
  await cloud.refresh();
  await cloud.archiveReady({});
  assert.deepEqual(imported, []);
  assert.match(cloud.status.transferHold, /busy/);
  quiet = true;
  await cloud.archiveReady({});
  await cloud.archiveReady({});
  assert.deepEqual(imported, [cloudId]);
});

test('VM download streams attachment headers without changing playback or thumbnail responses', async (t) => {
  const root = await fixture(t);
  const catalog = await createCatalog(root, ['Videos']);
  const cloud = await createCloudLibrary({
    origin: 'https://vm.example.test',
    fetcher: async (url, options) =>
      url.endsWith('/api/clips')
        ? Response.json({
            ok: true,
            integration: {release: contentRelease},
            clips: [{id: cloudId, name: 'clip.mp4', preview: `/api/clips/${cloudId}/video`}],
          })
        : new Response(options.method === 'HEAD' ? null : 'video', {
            headers: {'Content-Length': '5', 'Content-Type': 'video/mp4'},
          }),
  });
  await cloud.refresh();
  const base = await serve(t, {catalog, cloud, generations: {list: () => []}});
  for (const kind of ['video', 'thumbnail']) {
    const response = await fetch(`${base}/cloud/${cloudId}/${kind}?download=1`);
    assert.equal(response.status, 200);
    assert.equal(
      response.headers.get('content-disposition'),
      kind === 'video' ? `attachment; filename="firevault-${cloudId}.mp4"` : null,
    );
    assert.equal(await response.text(), 'video');
  }
  const head = await fetch(`${base}/cloud/${cloudId}/video?download=1`, {method: 'HEAD'});
  assert.equal(head.headers.get('content-length'), '5');
  assert.equal(await head.text(), '');
  const inline = await fetch(`${base}/cloud/${cloudId}/video`);
  assert.equal(inline.headers.get('content-disposition'), null);
  await inline.text();
});
