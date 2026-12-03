import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, rm, readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {Readable} from 'node:stream';
import {createHash} from 'node:crypto';
import {createResumableUploads} from '../scripts/lib-firevault-resume.mjs';
import {createUploads} from '../scripts/lib-firevault-upload.mjs';

async function fixture(t) {
  const root = await mkdtemp(path.join(tmpdir(), 'firevault-resume-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const directory = path.join(root, 'Uploads');
  await mkdir(directory);
  const catalog = {online: async () => {}, addFile: async (file) => ({id: 'saved', file})};
  const uploads = await createUploads({root, directory, catalog, probe: async () => 1});
  return {root, directory, catalog, uploads};
}
const id = '11111111-1111-4111-8111-111111111111';
const input = (bytes) => ({
  id,
  name: 'edit.mp4',
  bytes: bytes.length,
  sha256: createHash('sha256').update(bytes).digest('hex'),
});
function request(bytes, declared = bytes.length) {
  const stream = Readable.from([bytes]);
  stream.headers = {'content-length': String(declared)};
  return stream;
}
test('upload resumes after service restart and finalization is idempotent', async (t) => {
  const options = await fixture(t),
    bytes = Buffer.from('a real sequence of bytes');
  let service = createResumableUploads(options);
  const intent = input(bytes);
  assert.equal((await service.begin(intent)).offset, 0);
  await service.chunk(id, 0, request(bytes.subarray(0, 7)));
  service = createResumableUploads(options);
  assert.equal((await service.begin(intent)).offset, 7);
  await assert.rejects(service.chunk(id, 0, request(bytes)), /offset changed/);
  await service.chunk(id, 7, request(bytes.subarray(7)));
  const result = await service.finish(id);
  assert.equal(result.sha256, intent.sha256);
  assert.deepEqual(await readFile(path.join(options.root, result.asset.file)), bytes);
  service = createResumableUploads(options);
  assert.equal((await service.begin(intent)).offset, bytes.length);
  assert.equal((await service.finish(id)).reused, true);
  await assert.rejects(service.begin({...intent, sha256: '0'.repeat(64)}), /different content/);
});
test('incomplete chunks do not advance offset and checksum mismatch cannot register media', async (t) => {
  const options = await fixture(t),
    bytes = Buffer.from('abcdef');
  const service = createResumableUploads(options),
    intent = input(bytes);
  await service.begin(intent);
  await assert.rejects(service.chunk(id, 0, request(Buffer.from('a'), 2)), /Incomplete chunk/);
  assert.equal((await service.begin(intent)).offset, 0);
  await assert.rejects(service.finish(id), /incomplete/);
  await service.chunk(id, 0, request(Buffer.from('ghijkl')));
  await assert.rejects(service.finish(id), /checksum mismatch/);
});
