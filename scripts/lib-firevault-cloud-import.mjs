import {contentRelease} from './lib-firevault-release.mjs';
import {readSource, sourceUrl} from './lib-firevault-provenance.mjs';
import {serviceOrigin} from './lib-firevault-deployment.mjs';
import {readFile, writeFile, rename, stat, statfs, appendFile, unlink} from 'node:fs/promises';
import {createReadStream} from 'node:fs';
import {createHash, randomUUID} from 'node:crypto';
import path from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';

export function editMirror(value) {
  if (
    value?.version !== 1 ||
    typeof value.sha256 !== 'string' ||
    !/^[a-f0-9]{64}$/.test(value.sha256) ||
    Object.keys(value).length !== 2
  )
    return null;
  return {version: 1, sha256: value.sha256};
}

export function mirrorHeld() {
  return Object.assign(
    new Error('VM edit identity is missing or changed. Keep both copies for review.'),
    {code: 'edit-mirror-held'},
  );
}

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
  return async (row, uploads, progress, confirm) => {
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
      const proof = editMirror(row.editMirror);
      if (row.editMirror !== undefined || state?.editMirror !== undefined) {
        if (
          !proof ||
          typeof confirm !== 'function' ||
          row.preview !== `/api/clips/${row.id}/video` ||
          !row.sourceUrl ||
          sourceUrl(row.sourceUrl) !== row.sourceUrl ||
          row.librarySource ||
          row.mediaRemoved ||
          row.status !== 'completed' ||
          (state &&
            (state.sourceId !== row.id ||
              state.route !== row.preview ||
              state.sourceUrl !== row.sourceUrl ||
              (state.sha256 !== undefined && state.sha256 !== proof.sha256) ||
              editMirror(state.editMirror)?.sha256 !== proof.sha256))
        )
          throw mirrorHeld();
        if (state?.result) return await verifiedCopy(directory, uploads, row, state, confirm);
      }
      if (state?.result) return state.result.asset;
      let offset =
        (
          await stat(partial).catch((error) => {
            if (error.code === 'ENOENT') return null;
            throw error;
          })
        )?.size ?? 0;
      // A detached partial cannot be attributed to a new upload ID. A saved
      // final hash without a result may already have reached the local catalog.
      if (
        proof &&
        (state?.sha256 !== undefined ||
          state?.result !== undefined ||
          ((offset || state?.total !== undefined || state?.etag !== undefined) &&
            (typeof state?.etag !== 'string' ||
              !state.etag ||
              !Number.isSafeInteger(state.total) ||
              state.total < 1 ||
              state.total > 25 * 1000 ** 3 ||
              offset > state.total)))
      )
        throw mirrorHeld();
      if (!state) {
        state = {id: randomUUID(), sourceId: row.id, route: row.preview};
        if (proof) Object.assign(state, {editMirror: proof, sourceUrl: row.sourceUrl});
        await save();
      }
      if (state.sourceId !== row.id || state.route !== row.preview)
        throw new Error('VM source changed; keep the existing transfer for review.');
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
      const asset = await finalize({partial, row, state, uploads, save, progress, confirm});
      if (!proof) return asset;
      return await verifiedCopy(directory, uploads, row, state, confirm);
    } finally {
      busy = false;
    }
  };
}

// A cold restart and the first registration need the same readback. Never
// register an existing file again or trust an old receipt after losing its bytes.
async function verifiedCopy(directory, uploads, row, state, confirm) {
  const {asset, sha256} = state.result;
  try {
    if (
      !/^[a-f0-9]{32}$/.test(asset?.id ?? '') ||
      !Number.isSafeInteger(state.total) ||
      state.total <= 0 ||
      state.sha256 !== state.editMirror.sha256 ||
      sha256 !== state.sha256 ||
      asset.bytes !== state.total ||
      asset.name !== `${state.id}-vm-${row.id}.mp4` ||
      (await readSource(directory, asset.id, sha256)) !== row.sourceUrl
    )
      throw mirrorHeld();
    const current = await uploads.verifyArchived(asset, sha256);
    await confirm();
    return {asset: current, verifiedSha256: sha256};
  } catch {
    throw mirrorHeld();
  }
}

async function finalize({partial, row, state, uploads, save, progress, confirm}) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(partial)) hash.update(chunk);
  const sha256 = hash.digest('hex');
  if (state.sha256 && state.sha256 !== sha256) throw new Error('VM staging file changed.');
  if (state.editMirror) {
    if (state.editMirror.sha256 !== sha256) throw mirrorHeld();
    await confirm();
  }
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
    if (state.editMirror && (result.sha256 !== sha256 || result.asset?.bytes !== state.total))
      throw mirrorHeld();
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
    if (state.editMirror) throw mirrorHeld();
    throw new Error('VM media changed or returned an invalid range. Existing partial retained.');
  }
  return {etag, total, last};
}

async function readReceipt(file) {
  try {
    const state = JSON.parse(await readFile(file, 'utf8'));
    if (!state || typeof state !== 'object' || Array.isArray(state)) throw mirrorHeld();
    return state;
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    if (error instanceof SyntaxError) throw mirrorHeld();
    throw error;
  }
}
