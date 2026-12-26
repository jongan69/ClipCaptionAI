// One fresh process per observation. Only the disconnected Cloud fixture
// supplies an endpoint and an empty, temporary archive for this command.
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile, realpath, stat} from 'node:fs/promises';
import {networkInterfaces, tmpdir} from 'node:os';
import {join} from 'node:path';
import {createCatalog} from './lib-firevault-catalog.mjs';
import {createCloudLibrary} from './lib-firevault-cloud.mjs';
import {createCloudImport} from './lib-firevault-cloud-import.mjs';
import {probe} from './lib-firevault-media.mjs';
import {readSource} from './lib-firevault-provenance.mjs';
import {contentRelease} from './lib-firevault-release.mjs';
import {createUploads} from './lib-firevault-upload.mjs';

assert.equal(process.env.CCA_OFFLINE_PAIR, 'generated-only');
assert.equal(process.env.TIKTOK_AUTO_POST, 'false');
assert.deepEqual(Object.keys(networkInterfaces()), ['lo']);
const {origin, id, digest, directoryName, interrupt, release} = JSON.parse(process.argv[2]);
assert.deepEqual(release, contentRelease);
assert.match(origin, /^http:\/\/127\.0\.0\.1:[1-9]\d{3,4}$/);
assert.match(id, /^[a-f0-9-]{36}$/);
assert.match(digest, /^[a-f0-9]{64}$/);
assert.match(directoryName, /^cca-generated-mirror-[a-zA-Z0-9]{6}$/);
const root = join(tmpdir(), directoryName);
assert.equal(await realpath(root), root);
assert.equal((await stat(root)).mode & 0o077, 0);
const directory = join(root, 'Uploads');
const catalog = await createCatalog(root, ['Uploads'], {snapshot: join(root, 'catalog.json')});
const uploads = await createUploads({root, directory, catalog, probe});
const ranges = [];
const fetcher = async (url, init) => {
  assert.equal(init.method ?? 'GET', 'GET');
  assert.equal(init.redirect, 'error');
  if (url !== origin + '/api/clips') {
    assert.equal(url, origin + '/api/clips/' + id + '/video');
    const range = /^bytes=(\d+)-\d+$/.exec(init.headers.Range);
    assert.ok(range);
    ranges.push(Number(range[1]));
  }
  return fetch(url, init);
};
let busy = false;
const beforeTransfer = async () => {
  if (busy) throw new Error('Generated interruption');
};
const importer = createCloudImport({
  origin,
  directory,
  online: catalog.online,
  beforeTransfer,
  fetcher,
  ...(interrupt
    ? {
        pace: async () => {
          busy = true;
        },
      }
    : {}),
});
const cloud = await createCloudLibrary({
  origin,
  beforeTransfer,
  fetcher,
  importer,
  requireEditMirror: true,
});
await cloud.refresh();
await cloud.archiveReady(uploads);
assert.equal(cloud.status.phase, 'ready');
assert.ok(cloud.status.release.compatible);
const transfer = cloud.transfers().find((item) => item.id === id);
const state = await readFile(join(directory, '.cloud-' + id + '.json'), 'utf8')
  .then(JSON.parse)
  .catch((error) => {
    if (error.code !== 'ENOENT') throw error;
  });
const verified = transfer?.status === 'ready' && Boolean(transfer.verifiedAt);
if (verified) {
  const {file, asset} = await catalog.resolve(transfer.asset.id);
  assert.equal(asset.id, state.result.asset.id);
  assert.equal(
    createHash('sha256')
      .update(await readFile(file))
      .digest('hex'),
    digest,
  );
  assert.equal(await readSource(directory, asset.id, digest), state.sourceUrl);
  assert.equal(state.editMirror.sha256, digest);
}
console.log(
  JSON.stringify({
    verified,
    ranges,
    local: catalog.all().length,
    uploadId: state?.id,
    held: Boolean(cloud.status.transferHold),
  }),
);
