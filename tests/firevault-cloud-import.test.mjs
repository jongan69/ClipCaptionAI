import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, readFile, rm, writeFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {createHash, randomUUID} from 'node:crypto';
import {createCatalog} from '../scripts/lib-firevault-catalog.mjs';
import {createCloudLibrary} from '../scripts/lib-firevault-cloud.mjs';
import {contentRelease} from '../scripts/lib-firevault-release.mjs';
import {createUploads} from '../scripts/lib-firevault-upload.mjs';
import {createCloudImport} from '../scripts/lib-firevault-cloud-import.mjs';
const id = '18db2dc2-c2dc-4b17-a162-a8c4c46f02a6';
const row = {
  id,
  preview: `/api/clips/${id}/video`,
  sourceUrl: 'https://www.tiktok.com/@masonwttt/live',
};
test('VM downloads resume across restart and reuse completed verified imports', async () => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'cloud-copy-'));
  let downloads = 0,
    allow = true,
    receive = 0;
  const bytes = Buffer.alloc(300000, 1),
    requests = [];
  const options = {
    directory,
    measureDisk: async () => ({bavail: 1000 * 1024 ** 3, bsize: 1}),
    online: async () => {},
    beforeTransfer: async () => {
      if (!allow) throw new Error('Network busy');
    },
    pace: async () => {
      allow = false;
    },
    fetcher: async (_url, opts) => {
      downloads++;
      const [, from, to] = /bytes=(\d+)-(\d+)/.exec(opts.headers.Range).map(Number);
      requests.push(from);
      const end = Math.min(to, bytes.length - 1);
      return new Response(bytes.subarray(from, end + 1), {
        status: 206,
        headers: {etag: '"version1"', 'content-range': `bytes ${from}-${end}/${bytes.length}`},
      });
    },
  };
  const uploads = {
    receive: async (input) => {
      receive++;
      let size = 0;
      for await (const chunk of input) size += chunk.length;
      assert.equal(size, bytes.length);
      assert.match(input.headers['x-firevault-sha256'], /^[a-f0-9]{64}$/);
      return {asset: {id: 'local'}, sha256: input.headers['x-firevault-sha256']};
    },
  };
  try {
    await assert.rejects(
      createCloudImport({origin: 'https://vm.example.test', ...options})(row, uploads, () => {}),
      /busy/,
    );
    allow = true;
    assert.equal(
      (
        await createCloudImport({
          origin: 'https://vm.example.test',
          ...options,
          pace: async () => {},
        })(row, uploads, () => {})
      ).id,
      'local',
    );
    allow = false;
    assert.equal(
      (
        await createCloudImport({origin: 'https://vm.example.test', ...options})(
          row,
          uploads,
          () => {},
        )
      ).id,
      'local',
    );
    assert.deepEqual(requests, [0, 262144]);
    assert.equal(downloads, 2);
    assert.equal(receive, 1);
  } finally {
    await rm(directory, {recursive: true, force: true});
  }
});
test('VM imports refuse media that changes while resuming', async () => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'cloud-change-'));
  let calls = 0;
  const importer = createCloudImport({
    origin: 'https://vm.example.test',
    directory,
    measureDisk: async () => ({bavail: 1000 * 1024 ** 3, bsize: 1}),
    online: async () => {},
    beforeTransfer: async () => {},
    pace: async () => {},
    fetcher: async () => {
      calls++;
      return new Response(Buffer.alloc(calls === 1 ? 262144 : 10), {
        status: 206,
        headers: {
          etag: calls === 1 ? 'old' : 'new',
          'content-range': calls === 1 ? 'bytes 0-262143/262154' : 'bytes 262144-262153/262154',
        },
      });
    },
  });
  try {
    await assert.rejects(
      importer(row, {}, () => {}),
      /changed/,
    );
  } finally {
    await rm(directory, {recursive: true, force: true});
  }
});

test('reviewed edits pin the producer and refuse changed bytes', async (t) => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'mirror-proof-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const input = Buffer.alloc(262145, 1);
  const sha256 = createHash('sha256').update(input).digest('hex');
  const proof = {version: 1, sha256};
  const edit = {...row, status: 'completed', editMirror: proof};
  let pause = true;
  const offsets = [];
  const start = (current) =>
    createCloudImport({
      origin: 'https://vm.example.test',
      directory,
      online: async () => {},
      beforeTransfer: async () => {},
      measureDisk: async () => ({bsize: 1, bavail: 100 * 1024 ** 3}),
      pace: async () => {
        if (pause) throw new Error('interrupted');
      },
      fetcher: async (url, {headers}) => {
        const offset = Number(headers.Range.slice(6).split('-')[0]);
        offsets.push(offset);
        const end = Math.min(offset + 262144, input.length);
        return new Response(input.subarray(offset, end), {
          status: 206,
          headers: {etag: 'same', 'content-range': `bytes ${offset}-${end - 1}/${input.length}`},
        });
      },
    })(
      current,
      {receive: () => assert.fail('unexpected registration')},
      () => {},
      async () => {},
    );
  await assert.rejects(start(edit), /interrupted/);
  pause = false;
  const file = path.join(directory, '.cloud-' + id + '.json');
  const saved = await readFile(file, 'utf8');
  const held = {code: 'edit-mirror-held'};
  await assert.rejects(start(row), held);
  await assert.rejects(start({...edit, editMirror: {...proof, sha256: '0'.repeat(64)}}), held);
  assert.equal(await readFile(file, 'utf8'), saved);
  assert.deepEqual(offsets, [0]);
  input[input.length - 1] = 2;
  await assert.rejects(start(edit), held);
  await assert.rejects(start(edit), held);
  assert.deepEqual(offsets, [0, 262144]);
});

test('cold readback checks local bytes and a new catalog invalidates warm proof', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'mirror-replay-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const directory = path.join(root, 'Uploads');
  const catalog = await createCatalog(root, ['Uploads']);
  const uploads = await createUploads({root, directory, catalog, probe: () => assert.fail()});
  const upload = randomUUID();
  const name = `${upload}-vm-${id}.mp4`;
  const media = path.join(directory, name);
  const receipt = path.join(directory, '.cloud-' + id + '.json');
  await writeFile(media, 'before');
  const asset = await catalog.addFile(path.join('Uploads', name));
  const sha256 = createHash('sha256').update('before').digest('hex');
  const proof = {version: 1, sha256};
  const state = {
    id: upload,
    route: row.preview,
    sourceId: id,
    sourceUrl: row.sourceUrl,
    sha256,
    total: asset.bytes,
    result: {asset, sha256},
  };
  const clip = {...row, name, status: 'completed', editMirror: proof};
  const origin = 'https://vm.example.test';
  const library = () =>
    createCloudLibrary({
      origin,
      requireEditMirror: true,
      importer: createCloudImport({
        directory,
        origin,
        online: catalog.online,
        fetcher: () => assert.fail('unexpected media request'),
      }),
      fetcher: async () =>
        Response.json({ok: true, integration: {release: contentRelease}, clips: [clip]}),
    });
  const held = {code: 'edit-mirror-held'};
  await writeFile(receipt, JSON.stringify(state));
  await assert.rejects((await library()).importVideo(id, uploads), held);
  const bound = JSON.stringify({...state, editMirror: proof});
  await writeFile(receipt, bound);
  await assert.rejects((await library()).importVideo(id, uploads), held);
  await uploads.recordSource({asset, sha256}, row.sourceUrl);
  const warm = await library();
  assert.equal((await warm.importVideo(id, uploads)).id, asset.id);
  assert.ok(warm.transfers()[0].verifiedAt);
  clip.editMirror = null;
  await warm.refresh();
  assert.deepEqual(warm.transfers(), []);
  await assert.rejects(warm.importVideo(id, uploads), held);
  clip.editMirror = proof;
  await writeFile(media, 'edited');
  await catalog.addFile(asset.relative);
  await assert.rejects((await library()).importVideo(id, uploads), held);
  assert.equal(await readFile(receipt, 'utf8'), bound);
  assert.equal(await readFile(media, 'utf8'), 'edited');
});

test('a stopped first chunk can resume but a lost registration reply cannot retry', async (t) => {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'mirror-range-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const data = Buffer.alloc(32768, 1);
  const sha256 = createHash('sha256').update(data).digest('hex');
  const edit = {...row, status: 'completed', editMirror: {version: 1, sha256}};
  const requests = [];
  let permits = 0;
  let registrations = 0;
  const attempt = () => {
    const importer = createCloudImport({
      origin: 'https://vm.example.test',
      directory,
      online: async () => {},
      beforeTransfer: async () => {
        if (++permits === 2) throw new Error('Permit expired');
      },
      measureDisk: async () => ({bsize: 1, bavail: 100 * 1024 ** 3}),
      pace: async () => {},
      fetcher: (_, {headers}) => {
        requests.push(headers.Range);
        return new Response(data, {
          status: 206,
          headers: {etag: 'fixed', 'content-range': 'bytes 0-32767/32768'},
        });
      },
    });
    const receive = async () => {
      registrations++;
      throw new Error('Lost reply');
    };
    return importer(
      edit,
      {receive},
      () => {},
      async () => {},
    );
  };
  const receipt = path.join(directory, '.cloud-' + id + '.json');
  await assert.rejects(attempt(), /Permit expired/);
  const first = JSON.parse(await readFile(receipt, 'utf8'));
  await assert.rejects(attempt(), /Lost reply/);
  const second = JSON.parse(await readFile(receipt, 'utf8'));
  assert.equal(second.id, first.id);
  assert.equal(second.sha256, sha256);
  await assert.rejects(attempt(), {code: 'edit-mirror-held'});
  assert.deepEqual(requests, ['bytes=0-262143', 'bytes=0-32767']);
  assert.equal(registrations, 1);
});
