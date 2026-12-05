import {contentRelease} from './lib-firevault-release.mjs';
import {serviceOrigin} from './lib-firevault-deployment.mjs';
import {readFile, writeFile, rename, stat, statfs, appendFile, unlink} from 'node:fs/promises';
import {createReadStream} from 'node:fs';
import {createHash, randomUUID} from 'node:crypto';
import path from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';

// One durable receipt and deterministic upload ID per VM clip. Partial downloads
// resume by byte range; a completed receipt never downloads the same clip again.
export function createCloudImport({
  directory,
  online,
  beforeTransfer,
  origin,
  fetcher = fetch,
  pace = delay,
  measureDisk = statfs,
}) {
  origin = serviceOrigin(origin, 'VM origin');
  let busy = false;
  return async (row, uploads, progress) => {
    if (busy) throw new Error('A VM transfer is already active.');
    busy = true;
    const file = path.join(directory, '.cloud-' + row.id + '.json');
    const partial = path.join(directory, '.cloud-' + row.id + '.part');
    let state;
    const save = async () => {
      await writeFile(file + '.tmp', JSON.stringify(state), {mode: 0o600});
      await rename(file + '.tmp', file);
    };
    try {
      await online();
      state = await readReceipt(file);
      if (state?.result) return state.result.asset;
      if (!state) {
        state = {id: randomUUID(), sourceId: row.id, route: row.preview};
        await save();
      }
      if (state.sourceId !== row.id || state.route !== row.preview)
        throw new Error('VM source changed; keep the existing transfer for review.');
      let offset =
        (
          await stat(partial).catch((error) => {
            if (error.code === 'ENOENT') return null;
            throw error;
          })
        )?.size ?? 0;
      while (state.total === undefined || offset < state.total) {
        await online();
        await beforeTransfer();
        const disk = await measureDisk(directory);
        if (disk.bavail * disk.bsize < 10 * 1024 ** 3 + (state.total ?? 25 * 1000 ** 3) * 2)
          throw new Error('VM copy held: not enough archive staging space.');
        const end = Math.min(offset + 256 * 1024 - 1, (state.total ?? Infinity) - 1);
        const response = await fetcher(origin + state.route, {
          headers: {
            Range: `bytes=${offset}-${end}`,
            'X-Content-Release': JSON.stringify(contentRelease),
          },
          redirect: 'error',
          signal: AbortSignal.timeout(30000),
        });
        if (response.status !== 206) {
          await response.body?.cancel();
          throw new Error('VM copy needs byte-range support; partial footage retained.');
        }
        const {etag, total, last} = await validateRange(response, state, offset, end);
        state.etag = etag;
        state.total = total;
        await save();
        const chunks = [];
        let length = 0;
        for await (const chunk of response.body) {
          length += chunk.length;
          if (length > 256 * 1024) throw new Error('VM range exceeded its limit.');
          chunks.push(chunk);
        }
        if (length !== last - offset + 1)
          throw new Error('Incomplete VM chunk; retry from the saved offset.');
        await online();
        await beforeTransfer();
        await appendFile(partial, Buffer.concat(chunks), {mode: 0o600});
        offset += length;
        progress(Math.floor((99 * offset) / total));
        // Conservative maximum 128 KiB/s plus request time, even during quiet traffic.
        await pace(2000);
      }
      if (offset !== state.total) throw new Error('VM copy size differs from its receipt.');
      return await finalize({partial, row, state, uploads, save, progress});
    } finally {
      busy = false;
    }
  };
}

async function finalize({partial, row, state, uploads, save, progress}) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(partial)) hash.update(chunk);
  const sha256 = hash.digest('hex');
  if (state.sha256 && state.sha256 !== sha256) throw new Error('VM staging file changed.');
  state.sha256 = sha256;
  await save();
  const input = createReadStream(partial);
  input.headers = {
    'content-length': String(state.total),
    'x-firevault-upload-id': state.id,
    'x-firevault-sha256': sha256,
  };
  try {
    const result = await uploads.receive(input, `vm-${row.id}.mp4`);
    await uploads.recordSource?.(result, row.sourceUrl);
    state.result = result;
    await save();
  } finally {
    input.destroy();
  }
  await unlink(partial);
  progress(100);
  return state.result.asset;
}
async function validateRange(response, state, offset, end) {
  const range = /^bytes (\d+)-(\d+)\/(\d+)$/.exec(response.headers.get('content-range') ?? '');
  const etag = response.headers.get('etag'),
    total = Number(range?.[3]),
    last = Number(range?.[2]);
  if (
    !range ||
    Number(range[1]) !== offset ||
    last > end ||
    last < offset ||
    last >= total ||
    !Number.isSafeInteger(total) ||
    total <= 0 ||
    total > 25 * 1000 ** 3 ||
    !etag ||
    (state.etag && (state.etag !== etag || state.total !== total))
  ) {
    await response.body?.cancel();
    throw new Error('VM media changed or returned an invalid range. Existing partial retained.');
  }
  return {etag, total, last};
}

async function readReceipt(file) {
  try {
    return JSON.parse(await readFile(file, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    return null;
  }
}
