import {readFile, writeFile, rename} from 'node:fs/promises';
import {randomUUID, createHash} from 'node:crypto';
export const reviewIdentity = (asset) =>
  createHash('sha256')
    .update(
      JSON.stringify([asset.id, asset.bytes ?? null, asset.modified ?? null, asset.sha256 ?? null]),
    )
    .digest('hex');
export function validateReview(input) {
  if (!input || typeof input !== 'object' || Array.isArray(input))
    throw new Error('Invalid review.');
  const keys = ['id', 'identity', 'revision', 'role', 'decision', 'notes'];
  if (Object.keys(input).some((key) => !keys.includes(key)))
    throw new Error('Unsupported review field.');
  if (!/^[a-f0-9-]{32,36}$/.test(input.id ?? '') || !/^[a-f0-9]{64}$/.test(input.identity ?? ''))
    throw new Error('Choose an indexed asset.');
  if (!Number.isSafeInteger(input.revision) || input.revision < 0)
    throw new Error('Invalid revision.');
  if (!['unknown', 'raw', 'edit', 'proxy'].includes(input.role))
    throw new Error('Choose a media role.');
  if (!['unreviewed', 'shortlisted', 'changes-requested', 'rejected'].includes(input.decision))
    throw new Error('Choose a review decision.');
  if (typeof input.notes !== 'string' || input.notes.length > 2000)
    throw new Error('Notes must be at most 2000 characters.');
  return input;
}
export async function createReviews({file}) {
  let state = {version: 1, assets: {}};
  try {
    state = JSON.parse(await readFile(file, 'utf8'));
    if (state.version !== 1 || !state.assets || Array.isArray(state.assets))
      throw new Error('Unsupported review state.');
    for (const [id, row] of Object.entries(state.assets)) {
      const {updatedAt, ...input} = row;
      validateReview(input);
      if (id !== row.id || !Number.isFinite(Date.parse(updatedAt)))
        throw new Error('Invalid saved review.');
    }
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  let tail = Promise.resolve();
  function decorate(asset) {
    const identity = reviewIdentity(asset),
      saved = state.assets[asset.id];
    return {
      ...asset,
      review: saved
        ? {...saved, stale: saved.identity !== identity}
        : {
            id: asset.id,
            identity,
            revision: 0,
            role: 'unknown',
            decision: 'unreviewed',
            notes: '',
            stale: false,
          },
      identity,
    };
  }
  async function update(input, resolve) {
    validateReview(input);
    const task = tail.then(async () => {
      const asset = await resolve(input.id),
        current = decorate(asset);
      if (input.identity !== current.identity)
        throw new Error('Source changed. Reload before reviewing.');
      if (input.revision !== current.review.revision)
        throw new Error('Review changed on another device. Reload first.');
      const record = {...input, revision: input.revision + 1, updatedAt: new Date().toISOString()};
      const next = {version: 1, assets: {...state.assets, [input.id]: record}};
      const temporary = file + '.' + randomUUID() + '.tmp';
      await writeFile(temporary, JSON.stringify(next), {mode: 0o600, flag: 'wx'});
      await rename(temporary, file);
      state = next;
      return decorate(asset);
    });
    tail = task.catch(() => {}); // Each caller receives its own error; later decisions may retry.
    return task;
  }
  return {decorate, update};
}
