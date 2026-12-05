import {readFile, writeFile, mkdir, rename, open, rm, stat} from 'node:fs/promises';
import path from 'node:path';
import {createHash, randomUUID} from 'node:crypto';
const profiles = ['sony-slog2', 'sony-slog3', 'sony-cine3', 'dji-dlog', 'dji-dlog-m', 'dji-dlog2'];
export function validateCube(bytes) {
  if (bytes.length > 10 * 1024 * 1024) throw new Error('LUT exceeds 10 MiB');
  let size = null,
    values = 0;
  for (const raw of bytes.toString('utf8').split(/\r?\n/)) {
    const line = raw.split('#')[0].trim();
    if (!line || line.startsWith('TITLE ')) continue;
    if (line.startsWith('LUT_3D_SIZE ')) {
      if (size !== null) throw new Error('Duplicate LUT size');
      size = Number(line.split(/\s+/)[1]);
      continue;
    }
    if (line === 'DOMAIN_MIN 0 0 0' || line === 'DOMAIN_MAX 1 1 1') continue;
    const cells = line.split(/\s+/).map(Number);
    if (cells.length !== 3 || cells.some((x) => !Number.isFinite(x) || Math.abs(x) > 4))
      throw new Error('Unsupported LUT directive or values');
    values++;
  }
  if (!Number.isInteger(size) || size < 2 || size > 65 || values !== size ** 3)
    throw new Error('Incomplete or unsupported 3D LUT');
  return {size, sha256: createHash('sha256').update(bytes).digest('hex')};
}
async function registry(directory) {
  try {
    const value = JSON.parse(await readFile(path.join(directory, 'color-transforms.json'), 'utf8'));
    if (value.version !== 1 || !value.assets || Array.isArray(value.assets))
      throw new Error('Invalid transform registry');
    return value;
  } catch (e) {
    if (e.code === 'ENOENT') return {version: 1, assets: {}};
    throw e;
  }
}
export async function registerTransform({
  stateDirectory,
  assetId,
  identity,
  profile,
  gamut,
  notes,
  lut,
  confirmed,
}) {
  if (
    !confirmed ||
    !profiles.includes(profile) ||
    !['s-gamut3.cine', 's-gamut3', 's-gamut', 'd-gamut', 'camera-native'].includes(gamut) ||
    typeof notes !== 'string' ||
    notes.trim().length < 10 ||
    notes.length > 1000 ||
    !/^[a-f0-9-]{32,36}$/.test(assetId) ||
    !/^[a-f0-9]{64}$/.test(identity)
  )
    throw new Error(
      'Explicit source identity, verified profile/gamut and review notes are required',
    );
  if (
    (profile.startsWith('sony-') && !gamut.startsWith('s-gamut')) ||
    (profile.startsWith('dji-') && !['d-gamut', 'camera-native'].includes(gamut))
  )
    throw new Error('Profile and gamut families do not match');
  await mkdir(stateDirectory, {recursive: true});
  const lock = path.join(stateDirectory, 'color-transforms.lock');
  const guard = await open(lock, 'wx');
  try {
    if ((await stat(lut)).size > 10 * 1024 * 1024) throw new Error('LUT exceeds 10 MiB');
    const bytes = await readFile(lut),
      cube = validateCube(bytes),
      directory = path.join(stateDirectory, 'Transforms');
    await mkdir(directory, {recursive: true});
    await writeFile(path.join(directory, cube.sha256 + '.cube'), bytes);
    const saved = await registry(stateDirectory);
    const record = {
      identity,
      profile,
      gamut,
      notes: notes.trim(),
      lutHash: cube.sha256,
      outputProfile: 'rec709',
      qualification: 'operator-confirmed',
      revision: (saved.assets[assetId]?.revision ?? 0) + 1,
      at: new Date().toISOString(),
    };
    saved.history ??= [];
    if (saved.assets[assetId]) saved.history.push({assetId, ...saved.assets[assetId]});
    saved.assets[assetId] = record;
    const temp = path.join(stateDirectory, 'color-transforms.' + randomUUID() + '.tmp');
    await writeFile(temp, JSON.stringify(saved));
    await rename(temp, path.join(stateDirectory, 'color-transforms.json'));
    return record;
  } finally {
    await guard.close();
    await rm(lock);
  }
}
export async function sourceTransform(stateDirectory, assetId, identity, evidence) {
  const record = (await registry(stateDirectory)).assets[assetId];
  if (!record) return null;
  if (record.identity !== identity)
    throw new Error('Saved camera transform is stale; re-confirm source revision');
  if (
    !profiles.includes(record.profile) ||
    record.outputProfile !== 'rec709' ||
    record.qualification !== 'operator-confirmed' ||
    !/^[a-f0-9]{64}$/.test(record.lutHash)
  )
    throw new Error('Invalid saved camera transform');
  if (evidence?.profile && evidence.profile !== 'unverified' && evidence.profile !== record.profile)
    throw new Error('Camera transform contradicts source profile evidence');
  const file = path.join(stateDirectory, 'Transforms', record.lutHash + '.cube');
  if ([String.fromCharCode(92), "'", ':', ';', '[', ']', ','].some((char) => file.includes(char)))
    throw new Error('Transform directory contains unsupported filter path characters');
  const cube = validateCube(await readFile(file));
  if (cube.sha256 !== record.lutHash) throw new Error('Saved camera LUT hash changed');
  return {
    version: 1,
    method: 'verified-camera-lut-v1',
    sourceIdentity: identity,
    inputProfile: record.profile,
    inputGamut: record.gamut,
    lutHash: record.lutHash,
    revision: record.revision,
    outputProfile: 'rec709',
    reviewRequired: true,
    filter: `lut3d=file='${file}':interp=tetrahedral,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=limited`,
    outputArgs: [
      '-color_primaries',
      'bt709',
      '-color_trc',
      'bt709',
      '-colorspace',
      'bt709',
      '-color_range',
      'tv',
    ],
  };
}
