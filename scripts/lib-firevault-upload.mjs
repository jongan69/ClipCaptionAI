import {recordSource} from './lib-firevault-provenance.mjs';
import {createReadStream, createWriteStream} from 'node:fs';
import {mkdir, rename, statfs, unlink, stat, readFile, writeFile, open} from 'node:fs/promises';
import {Transform} from 'node:stream';
import {pipeline} from 'node:stream/promises';
import {randomUUID, createHash} from 'node:crypto';
import path from 'node:path';

export function uploadName(value) {
  if (
    typeof value !== 'string' ||
    value.length > 240 ||
    !/^.+\.(mp4|mov|m4v|webm|mkv)$/i.test(value)
  )
    throw new Error('Choose an MP4, MOV, M4V, WebM or MKV video.');
  return path.basename(value).replace(/[^a-zA-Z0-9._ -]/g, '_');
}
export async function createUploads({root, directory, catalog, probe}) {
  await catalog.online();
  await mkdir(directory).catch((error) => {
    if (error.code !== 'EEXIST') throw error;
  });
  let active = false;
  async function register(output, expected) {
    await catalog.online();
    const hash = createHash('sha256');
    for await (const chunk of createReadStream(output)) hash.update(chunk);
    const sha256 = hash.digest('hex');
    if (sha256 !== expected) throw new Error('Upload ID already belongs to different content.');
    await probe(output);
    const asset = await catalog.addFile(path.relative(root, output), {
      ingestedAt: new Date().toISOString(),
    });
    await catalog.save?.();
    return {asset, sha256};
  }
  async function receive(req, name, progress = () => {}) {
    if (active) throw new Error('Another upload is in progress. Try again when it finishes.');
    const safeName = uploadName(name),
      total = Number(req.headers['content-length']);
    if (!Number.isSafeInteger(total) || total <= 0 || total > 25 * 1000 ** 3)
      throw new Error(
        'Upload a video up to 25 GB. Larger footage can be connected on a drive or SD card.',
      );
    const requestId = req.headers['x-firevault-upload-id'];
    const expected = req.headers['x-firevault-sha256'];
    if (
      requestId !== undefined &&
      (!/^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/.test(requestId) ||
        !/^[a-f0-9]{64}$/.test(expected ?? ''))
    )
      throw new Error('Resubmitted uploads require a UUID and SHA-256.');
    if (requestId) {
      const receipt = path.join(directory, '.request-' + requestId + '.json');
      const intent = JSON.stringify({name: safeName, total, sha256: expected});
      try {
        await writeFile(receipt, intent, {flag: 'wx', mode: 0o600});
      } catch (error) {
        if (error.code !== 'EEXIST') throw error;
        if ((await readFile(receipt, 'utf8')) !== intent)
          throw new Error('Upload ID already belongs to a different file.', {cause: error});
      }
    }
    const output = path.join(directory, (requestId || randomUUID()) + '-' + safeName);
    await catalog.online();
    const existing = await stat(output).catch((error) => {
      if (error.code === 'ENOENT') return null;
      throw error;
    });
    if (existing && requestId) {
      if (existing.size !== total)
        throw new Error('Upload ID already belongs to a different size.');
      if (active) throw new Error('Another upload is in progress.');
      active = true;
      try {
        const result = await register(output, expected);
        req.resume?.();
        return {...result, reused: true};
      } finally {
        active = false;
      }
    }
    const disk = await statfs(directory);
    if (disk.bavail * disk.bsize < total + 10 * 1024 ** 3)
      throw new Error('Not enough space to upload while keeping 10 GiB free.');
    if (active) throw new Error('Another upload is in progress.');
    active = true;
    const partial = output + '.part';
    let received = 0;
    const hash = createHash('sha256');
    try {
      if (requestId)
        await unlink(partial).catch((error) => {
          if (error.code !== 'ENOENT') throw error;
        });
      const bounded = new Transform({
        transform(chunk, _encoding, done) {
          received += chunk.length;
          if (received > total) {
            done(new Error('Upload exceeded declared size.'));
            return;
          }
          hash.update(chunk);
          progress(Math.min(99, Math.floor((received / total) * 100)));
          done(null, chunk);
        },
      });
      await pipeline(req, bounded, createWriteStream(partial, {flags: 'wx'}));
      if (received !== total) throw new Error('Upload was incomplete. Retry the file.');
      const sha256 = hash.digest('hex');
      if (expected && sha256 !== expected)
        throw new Error('Upload checksum mismatch. Retry the unchanged file.');
      await catalog.online();
      await probe(partial);
      await rename(partial, output);
      const asset = await catalog.addFile(path.relative(root, output), {
        ingestedAt: new Date().toISOString(),
      });
      await catalog.save?.();
      progress(100);
      return {asset, sha256};
    } catch (error) {
      await unlink(partial).catch((problem) => {
        if (problem.code !== 'ENOENT') console.error('Incomplete upload retained:', problem.code);
      });
      throw error;
    } finally {
      active = false;
    }
  }
  // Reading a saved receipt never registers, repairs or rewrites its local asset.
  async function verifyArchived(saved, expected) {
    const {file, asset} = await catalog.resolve(saved.id);
    if (
      asset.name !== saved.name ||
      asset.bytes !== saved.bytes ||
      asset.relative !== saved.relative
    )
      throw new Error('Archived edit no longer matches the saved catalog entry.');
    const handle = await open(file, 'r');
    try {
      const before = await handle.stat({bigint: true});
      const hash = createHash('sha256');
      for await (const chunk of handle.createReadStream({autoClose: false})) hash.update(chunk);
      const after = await stat(file, {bigint: true});
      if (
        before.size !== BigInt(asset.bytes) ||
        ['dev', 'ino', 'size', 'mtimeNs', 'ctimeNs'].some((key) => before[key] !== after[key]) ||
        hash.digest('hex') !== expected
      )
        throw new Error('Archived edit changed. Keep the existing receipt for review.');
      return asset;
    } finally {
      await handle.close();
    }
  }
  return {
    receive,
    verifyArchived,
    recordSource: (result, url) => recordSource(directory, result, url),
  };
}
