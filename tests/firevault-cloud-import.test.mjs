import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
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
