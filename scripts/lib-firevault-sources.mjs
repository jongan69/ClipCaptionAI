import {excludedDevice} from './lib-firevault-policy.mjs';
import {readdir, stat, readFile, writeFile, rename} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {createHash} from 'node:crypto';
import path from 'node:path';
const exec = promisify(execFile);
async function archiveDevice(spec, excludedRoots) {
  if (excludedDevice(spec, {excludedRoots})) return true;
  try {
    await stat(path.join(spec.root, '.firevault-archive-only'));
    return true;
  } catch (error) {
    if (error.code === 'ENOENT') return false;
    throw error;
  }
}
export async function mountedMediaVolumes({excludedRoots = []} = {}) {
  const rows = [];
  for (const item of await readdir('/Volumes', {withFileTypes: true})) {
    if (
      item.name.startsWith('.') ||
      ['Macintosh HD', 'Time Machine'].includes(item.name) ||
      item.isSymbolicLink()
    )
      continue;
    const root = path.join('/Volumes', item.name);
    if (await archiveDevice({root}, excludedRoots)) continue;
    const {stdout} = await exec('/usr/sbin/diskutil', ['info', '-plist', root], {timeout: 10000});
    if (!/<key>Internal<\/key>\s*<false\s*\/>/.test(stdout)) continue;
    const uuid = stdout.match(/<key>VolumeUUID<\/key>\s*<string>([a-f0-9-]+)<\/string>/i)?.[1];
    if (uuid) rows.push({root, label: item.name, uuid});
  }
  return rows;
}
export async function createSources({
  primary,
  primaryRoot,
  primaryFolders,
  stateDirectory,
  factory,
  discover = mountedMediaVolumes,
  macRoots = [],
  excludedRoots = [],
}) {
  const sources = new Map([[primaryRoot, primary]]);
  let refreshing = false,
    lastScan = 0;
  const registryFile = path.join(stateDirectory, 'sources.json');
  let registry = [];
  let error = null;
  try {
    registry = JSON.parse(await readFile(registryFile, 'utf8'));
  } catch (problem) {
    if (problem.code !== 'ENOENT') error = 'Saved device list could not be read.';
  }
  for (const spec of registry) {
    if (spec.root === primaryRoot || (await archiveDevice(spec, excludedRoots))) continue;
    const key = createHash('sha256').update(spec.uuid).digest('hex').slice(0, 20);
    try {
      const saved = JSON.parse(
        await readFile(path.join(stateDirectory, `source-${key}.json`), 'utf8'),
      );
      const rows = saved.items;
      sources.set(spec.root, {
        placeholder: true,
        status: {label: spec.label, count: rows.length, phase: 'offline', online: false},
        all: (query) =>
          rows.filter((row) => row.relative.toLowerCase().includes(query.toLowerCase())),
        has: (id) => rows.some((row) => row.id === id),
        online: async () => {
          throw new Error('Drive disconnected.');
        },
        resolve: async () => {
          throw new Error('Drive disconnected. Reconnect it to use this footage.');
        },
      });
    } catch (problem) {
      if (problem.code !== 'ENOENT') error = 'An offline drive cache needs rebuilding.';
    }
  }
  async function attach(spec) {
    const existing = sources.get(spec.root);
    if (existing && !existing.placeholder) {
      try {
        await existing.online();
        return;
      } catch {
        /* Reattach with the mounted volume identity. */
      }
    }
    const key = createHash('sha256').update(spec.uuid).digest('hex').slice(0, 20);
    const isPrimary = spec.root === primaryRoot;
    const source = await factory(spec.root, isPrimary ? primaryFolders : ['.'], {
      snapshot: path.join(stateDirectory, isPrimary ? 'catalog.json' : `source-${key}.json`),
      namespace: isPrimary ? '' : spec.uuid + '/',
      label: spec.label,
    });
    sources.set(spec.root, source);
    void source.scan();
    if (!registry.some((row) => row.uuid === spec.uuid)) registry.push(spec);
  }
  async function refresh() {
    if (refreshing) return;
    refreshing = true;
    try {
      const devices = [...(await discover()), ...macRoots];
      for (const spec of devices)
        if (
          !(await archiveDevice(spec, excludedRoots)) &&
          (await stat(spec.root).catch(() => null))
        )
          await attach(spec);
      for (const source of sources.values()) await source.online().catch(() => {});
      if (Date.now() - lastScan > 15 * 60 * 1000) {
        lastScan = Date.now();
        for (const source of sources.values()) if (source.status.online) void source.scan();
      }
      await writeFile(registryFile + '.tmp', JSON.stringify(registry));
      await rename(registryFile + '.tmp', registryFile);
      error = null;
    } catch (problem) {
      error = problem.message;
    } finally {
      refreshing = false;
    }
  }
  const statuses = () => ({
    devices: [...sources.values()].map((source) => ({...source.status})),
    error,
  });
  function all(query = '') {
    const rows = [...sources.values()].flatMap((source) =>
      source.all(query).map((item) => ({...item, offline: !source.status.online})),
    );
    const unique = new Map();
    for (const row of rows) if (!unique.has(row.id) || !row.offline) unique.set(row.id, row);
    return [...unique.values()];
  }
  async function resolve(id) {
    const candidates = [...sources.values()].filter((item) => item.has(id));
    const source = candidates.find((item) => item.status.online) ?? candidates[0];
    if (!source) throw new Error('Video not found.');
    return source.resolve(id);
  }
  return {
    online: () => sources.get(primaryRoot).online(),
    resolve,
    all,
    get status() {
      return sources.get(primaryRoot).status;
    },
    statuses,
    refresh,
    addFile: (relative, metadata) => sources.get(primaryRoot).addFile(relative, metadata),
    save: () => sources.get(primaryRoot).save(),
  };
}
