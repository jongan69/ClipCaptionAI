import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {Readable} from 'node:stream';
import {createUploads} from '../scripts/lib-firevault-upload.mjs';

test('upload admits 25 GB declarations and rejects larger files before streaming', async (t) => {
  const root = await mkdtemp(path.join(tmpdir(), 'firevault-limit-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const uploads = await createUploads({
    root,
    directory: path.join(root, 'uploads'),
    catalog: {online: async () => {}},
    probe: async () => assert.fail('Incomplete video must never be probed'),
  });
  const request = (size) => {
    const stream = Readable.from([]);
    stream.headers = {'content-length': String(size)};
    return stream;
  };
  await assert.rejects(uploads.receive(request(25_000_000_001), 'edit.mp4'), /up to 25 GB/);
  // No huge fixture: an accepted declaration must reach disk/stream validation.
  await assert.rejects(
    uploads.receive(request(25_000_000_000), 'edit.mp4'),
    /Upload was incomplete|Not enough space/,
  );
  await assert.rejects(uploads.receive(request(0), 'edit.mp4'), /up to 25 GB/);
});
