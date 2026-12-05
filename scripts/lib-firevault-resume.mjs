import {readFile, writeFile, rename, stat, statfs, appendFile, unlink} from 'node:fs/promises';
import {createReadStream} from 'node:fs';
import path from 'node:path';
import {randomUUID} from 'node:crypto';
import {uploadName} from './lib-firevault-upload.mjs';

export const uploadChunkBytes = 8 * 1024 ** 2;
export function validateUploadSession(input) {
  if (!input || Object.keys(input).some((key) => !['id', 'name', 'bytes', 'sha256'].includes(key)))
    throw new Error('Invalid upload session.');
  if (!/^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/.test(input.id))
    throw new Error('Use a UUID v4 upload ID.');
  if (!Number.isSafeInteger(input.bytes) || input.bytes < 1 || input.bytes > 25 * 1000 ** 3)
    throw new Error('Choose a video up to 25 GB.');
  if (!/^[a-f0-9]{64}$/.test(input.sha256)) throw new Error('Supply the full video SHA256.');
  return {id: input.id, name: uploadName(input.name), bytes: input.bytes, sha256: input.sha256};
}
export function createResumableUploads({directory, catalog, uploads}) {
  let busy = false;
  const paths = (id) => ({
    manifest: path.join(directory, '.resume-' + id + '.json'),
    partial: path.join(directory, '.resume-' + id + '.part'),
  });
  async function exclusive(work) {
    if (busy) throw new Error('Upload operation in progress. Retry shortly.');
    busy = true;
    try {
      await catalog.online();
      return await work();
    } finally {
      busy = false;
    }
  }
  async function save(file, data) {
    const temporary = file + '.' + randomUUID() + '.tmp';
    await writeFile(temporary, JSON.stringify(data), {flag: 'wx', mode: 0o600});
    await rename(temporary, file);
  }
  async function read(id) {
    if (!/^[a-f0-9-]{36}$/.test(id)) throw new Error('Invalid upload ID.');
    const files = paths(id),
      state = JSON.parse(await readFile(files.manifest, 'utf8'));
    if (state.version !== 1) throw new Error('Unsupported upload state.');
    validateUploadSession(state.input);
    if (state.input.id !== id) throw new Error('Upload state mismatch.');
    const info = await stat(files.partial).catch((error) => {
      if (error.code === 'ENOENT') return null;
      throw error;
    });
    const offset = info?.size ?? 0;
    if (offset > state.input.bytes) throw new Error('Upload state exceeds expected size.');
    return {files, state, offset};
  }
  function status(record) {
    return {
      id: record.state.input.id,
      offset: record.state.result ? record.state.input.bytes : record.offset,
      bytes: record.state.input.bytes,
      chunkBytes: uploadChunkBytes,
      result: record.state.result ?? null,
    };
  }
  async function begin(input) {
    input = validateUploadSession(input);
    return exclusive(async () => {
      const files = paths(input.id);
      try {
        const existing = await read(input.id);
        if (JSON.stringify(existing.state.input) !== JSON.stringify(input))
          throw new Error('Upload ID belongs to different content.');
        return status(existing);
      } catch (error) {
        if (error.code !== 'ENOENT') throw error;
      }
      const disk = await statfs(directory);
      // Finalization streams into the ordinary verified uploader, requiring a second copy.
      if (disk.bavail * disk.bsize < input.bytes * 2 + 10 * 1024 ** 3)
        throw new Error('Not enough space for verified upload staging and 10 GiB reserve.');
      await save(files.manifest, {version: 1, input});
      return {
        id: input.id,
        offset: 0,
        bytes: input.bytes,
        chunkBytes: uploadChunkBytes,
        result: null,
      };
    });
  }
  async function chunk(id, offset, req) {
    return exclusive(async () => {
      const record = await read(id),
        length = Number(req.headers['content-length']);
      if (record.state.result) throw new Error('Upload already finalized.');
      if (!Number.isSafeInteger(offset) || offset !== record.offset)
        throw new Error('Upload offset changed. Reopen the session before retrying.');
      if (
        !Number.isSafeInteger(length) ||
        length < 1 ||
        length > uploadChunkBytes ||
        offset + length > record.state.input.bytes
      )
        throw new Error('Invalid upload chunk size.');
      const disk = await statfs(directory);
      if (disk.bavail * disk.bsize < length + 10 * 1024 ** 3)
        throw new Error('Not enough space for upload chunk.');
      const chunks = [];
      let received = 0;
      for await (const data of req) {
        received += data.length;
        if (received > length) throw new Error('Chunk exceeds declared size.');
        chunks.push(data);
      }
      if (received !== length) throw new Error('Incomplete chunk. Retry.');
      await catalog.online();
      await appendFile(record.files.partial, Buffer.concat(chunks), {mode: 0o600});
      return {id, offset: offset + received, bytes: record.state.input.bytes};
    });
  }
  async function finish(id) {
    return exclusive(async () => {
      const record = await read(id);
      if (record.state.result) return {...record.state.result, reused: true};
      if (record.offset !== record.state.input.bytes)
        throw new Error('Upload incomplete. Resume first.');
      const {input} = record.state,
        stream = createReadStream(record.files.partial);
      stream.headers = {
        'content-length': String(input.bytes),
        'x-firevault-upload-id': id,
        'x-firevault-sha256': input.sha256,
      };
      try {
        const result = await uploads.receive(stream, input.name);
        await save(record.files.manifest, {...record.state, result});
        await unlink(record.files.partial);
        return result;
      } finally {
        stream.destroy();
      }
    });
  }
  return {begin, chunk, finish};
}
