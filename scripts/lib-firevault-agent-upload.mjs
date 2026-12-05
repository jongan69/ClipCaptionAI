import {createReadStream} from 'node:fs';
import {stat, realpath} from 'node:fs/promises';
import path from 'node:path';
import {createHash} from 'node:crypto';

export async function uploadAgentFile({base, file, requestId, fetcher = fetch}) {
  if (
    typeof file !== 'string' ||
    !path.isAbsolute(file) ||
    !/\.(mp4|mov|m4v|webm|mkv)$/i.test(file)
  )
    throw new Error('Choose an absolute path to a finished video on this agent machine.');
  if (
    typeof requestId !== 'string' ||
    !/^[a-f0-9]{8}-[a-f0-9]{4}-4[a-f0-9]{3}-[89ab][a-f0-9]{3}-[a-f0-9]{12}$/.test(requestId)
  )
    throw new Error('Provide a UUID v4 requestId and reuse it on retries.');
  const canonical = await realpath(file),
    before = await stat(canonical);
  if (!before.isFile() || before.size <= 0 || before.size > 25 * 1000 ** 3)
    throw new Error(
      'Choose a video up to 25 GB. Reuse the request ID to resume an interrupted transfer.',
    );
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(canonical)) hash.update(chunk);
  const sha256 = hash.digest('hex'),
    after = await stat(canonical);
  if (before.size !== after.size || before.mtimeMs !== after.mtimeMs)
    throw new Error('File changed while hashing.');
  async function read(response) {
    const result = await response.json();
    if (!response.ok || !result.ok)
      throw new Error(result.error || `FireVault HTTP ${response.status}`);
    return result;
  }
  const session = await read(
    await fetcher(new URL('/api/library?offset=0', base), {
      redirect: 'error',
      signal: AbortSignal.timeout(15000),
    }),
  );
  async function post(route, body, headers = {}) {
    return read(
      await fetcher(new URL(route, base), {
        method: 'POST',
        headers: {'X-FireVault-Token': session.token, ...headers},
        body,
        duplex: 'half',
        redirect: 'error',
        signal: AbortSignal.timeout(4 * 60 * 60 * 1000),
      }),
    );
  }
  const intent = {id: requestId, name: path.basename(file), bytes: before.size, sha256};
  const progress = await post('/api/upload-sessions', JSON.stringify(intent), {
    'Content-Type': 'application/json',
  });
  let offset = progress.offset;
  if (
    !Number.isSafeInteger(offset) ||
    offset < 0 ||
    offset > before.size ||
    !Number.isSafeInteger(progress.chunkBytes) ||
    progress.chunkBytes < 1 ||
    progress.chunkBytes > 8 * 1024 ** 2
  )
    throw new Error('Invalid server upload progress.');
  while (offset < before.size) {
    const end = Math.min(before.size, offset + progress.chunkBytes);
    const stream = createReadStream(canonical, {start: offset, end: end - 1});
    try {
      const chunk = await post(`/api/upload-sessions/${requestId}/chunk?offset=${offset}`, stream, {
        'Content-Type': 'application/octet-stream',
        'Content-Length': String(end - offset),
      });
      if (chunk.offset !== end)
        throw new Error('Unexpected upload offset. Retry the same request ID.');
      offset = end;
    } finally {
      stream.destroy();
    }
  }
  const result = await post(`/api/upload-sessions/${requestId}/finish`, '{}', {
    'Content-Type': 'application/json',
  });
  if (result.sha256 !== sha256) throw new Error('Server checksum did not match.');
  return {
    server: new URL(base).origin,
    ...result,
    requestId,
    link: new URL('/?asset=' + result.asset.id, base).href,
  };
}
