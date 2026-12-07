import {createHash} from 'node:crypto';
import {readdir, realpath, stat, readFile, writeFile, rename} from 'node:fs/promises';
import path from 'node:path';
export const mediaTypes = {
  '.mp4': 'video/mp4',
  '.mov': 'video/quicktime',
  '.m4v': 'video/mp4',
  '.webm': 'video/webm',
  '.mkv': 'video/x-matroska',
};
const stillTypes = {
  '.jpeg': 'image/jpeg',
  '.jpg': 'image/jpeg',
  '.png': 'image/png',
  '.heic': 'image/heic',
  '.heif': 'image/heif',
};
export const assetId = (name) => createHash('sha256').update(name).digest('hex').slice(0, 32);
export const contained = (root, file) => file.startsWith(root + path.sep);
const excluded = new Set([
  'Personal and Older Files',
  'Admin',
  'node_modules',
  'Library',
  '.git',
  'FireVault',
]);
async function readDirectory(directory) {
  let timer;
  try {
    return await Promise.race([
      readdir(directory, {withFileTypes: true}),
      new Promise((resolve, reject) => {
        timer = setTimeout(
          () =>
            reject(
              new Error(
                `Folder did not respond: ${path.basename(directory)}. Cached footage is still searchable.`,
              ),
            ),
          30000,
        );
        timer.unref();
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}
export async function createCatalog(
  root,
  folders,
  {snapshot = null, namespace = '', label = path.basename(root), includeImages = false} = {},
) {
  if (includeImages && snapshot)
    throw new Error('Image pilot requires an isolated, unsaved catalog.');
  const canonical = await realpath(root),
    identity = await stat(canonical),
    entries = new Map();
  const status = {
    phase: 'discovering',
    count: 0,
    processed: 0,
    total: null,
    percent: null,
    skipped: 0,
    error: null,
    label,
    online: true,
  };
  let version = 0,
    sortedVersion = -1,
    sorted = [],
    searchCache = new Map();
  const knownType = (file) => {
    const extension = path.extname(file).toLowerCase();
    return mediaTypes[extension] ?? (includeImages ? stillTypes[extension] : undefined);
  };
  const allowed = (file) =>
    folders.some((folder) => contained(path.resolve(canonical, folder), file));
  async function online() {
    const current = await stat(root).catch(() => null);
    status.online = Boolean(
      current && current.dev === identity.dev && current.ino === identity.ino,
    );
    if (!status.online)
      throw new Error(
        'Archive disconnected. Reconnect the same drive; no fallback storage is used.',
      );
  }
  async function resolve(id) {
    await online();
    const asset = entries.get(id);
    if (!asset) throw new Error('Video not found.');
    const file = await realpath(path.join(root, asset.relative));
    if (!allowed(file)) throw new Error('File is outside the shared library.');
    const info = await stat(file);
    if (!info.isFile() || info.size !== asset.bytes || info.mtimeMs !== asset.modified)
      throw new Error('Source changed since indexing. Refresh the library scan.');
    return {file, asset, info};
  }
  async function addFile(relative, metadata = {}) {
    await online();
    const file = await realpath(path.join(root, relative));
    if (!allowed(file) || !knownType(file)) throw new Error('Unsupported library file.');
    const info = await stat(file);
    if (!info.isFile()) throw new Error('Not a file.');
    const id = assetId(namespace + relative);
    entries.set(id, {
      ingestedAt: entries.get(id)?.ingestedAt ?? metadata.ingestedAt ?? null,
      id,
      name: path.basename(relative),
      relative,
      folder: path.dirname(relative),
      bytes: info.size,
      modified: info.mtimeMs,
      source: 'local',
      ...(includeImages && {mediaKind: knownType(file).startsWith('image/') ? 'image' : 'video'}),
      location: label,
    });
    status.count = entries.size;
    version++;
    return entries.get(id);
  }
  async function save() {
    if (!snapshot) return;
    await online();
    const temporary =
      snapshot +
      '.' +
      createHash('sha256').update(String(Math.random())).digest('hex').slice(0, 12) +
      '.tmp';
    await writeFile(
      temporary,
      JSON.stringify({
        version: 1,
        root: canonical,
        folders,
        namespace,
        items: [...entries.values()],
      }),
    );
    await rename(temporary, snapshot);
  }
  if (snapshot) {
    try {
      const saved = JSON.parse(await readFile(snapshot, 'utf8'));
      if (
        saved.version === 1 &&
        saved.root === canonical &&
        saved.namespace === namespace &&
        saved.folders.every((folder) => folders.includes(folder))
      ) {
        for (const item of saved.items)
          if (
            allowed(path.resolve(canonical, item.relative)) &&
            item.id === assetId(namespace + item.relative)
          )
            entries.set(item.id, item);
        status.count = entries.size;
      }
    } catch (error) {
      if (error.code !== 'ENOENT') status.error = 'Cached index unavailable; rebuilding.';
    }
  }
  try {
    const receipts = JSON.parse(
      await readFile(path.join(root, 'FireVault/Imports/imports.json'), 'utf8'),
    );
    for (const receipt of Object.values(receipts)) {
      const id = assetId(namespace + path.join('FireVault/Imports', receipt.filename));
      const item = entries.get(id);
      if (
        item &&
        item.bytes === receipt.bytes &&
        item.modified === receipt.modified &&
        Number.isFinite(Date.parse(receipt.importedAt))
      )
        item.ingestedAt =
          item.ingestedAt && item.ingestedAt < receipt.importedAt
            ? item.ingestedAt
            : receipt.importedAt;
    }
  } catch (error) {
    if (error.code !== 'ENOENT')
      status.error = 'Import dates unavailable; file search remains available.';
  }
  async function discover(relative, files) {
    const directory = await realpath(path.join(root, relative));
    if (directory !== canonical && !contained(canonical, directory)) return;
    for (const child of await readDirectory(directory)) {
      if (child.name.startsWith('.') || child.isSymbolicLink() || excluded.has(child.name))
        continue;
      const name = path.join(relative, child.name);
      if (child.isDirectory()) await discover(name, files);
      else if (child.isFile() && knownType(name)) files.push(name);
    }
  }
  let scanning = false;
  async function scan() {
    if (scanning) return;
    scanning = true;
    status.phase = 'discovering';
    status.percent = null;
    status.processed = 0;
    status.total = null;
    status.error = null;
    try {
      await online();
      const originalIds = [...entries.keys()];
      const files = [];
      for (const folder of folders) {
        try {
          await discover(folder, files);
        } catch (error) {
          if (error.code === 'ENOENT') {
            status.skipped++;
            continue;
          }
          throw error;
        }
      }
      status.total = files.length;
      status.phase = 'indexing';
      const seen = new Set();
      for (let i = 0; i < files.length; i += 4) {
        await online();
        await Promise.all(
          files.slice(i, i + 4).map(async (name) => {
            try {
              const item = await addFile(name);
              seen.add(item.id);
            } catch (error) {
              if (error.code === 'ENOENT') {
                status.skipped++;
                return;
              }
              throw error;
            }
          }),
        );
        status.processed = Math.min(files.length, i + 4);
        status.percent = Math.floor((status.processed / Math.max(files.length, 1)) * 100);
      }
      for (const id of originalIds) if (!seen.has(id)) entries.delete(id);
      version++;
      status.count = entries.size;
      status.phase = 'ready';
      status.percent = 100;
      await save();
    } catch (error) {
      status.phase = 'error';
      status.error = error.message;
    } finally {
      scanning = false;
    }
  }
  function all(query = '') {
    if (sortedVersion !== version) {
      sorted = [...entries.values()].sort(
        (a, b) => b.modified - a.modified || a.id.localeCompare(b.id),
      );
      sortedVersion = version;
      searchCache.clear();
    }
    const key = query.toLowerCase().trim();
    if (!key) return sorted;
    if (searchCache.has(key)) return searchCache.get(key);
    const words = key.split(/\s+/);
    const hits = sorted.filter((item) =>
      words.every((word) => (item.relative + ' ' + label).toLowerCase().includes(word)),
    );
    if (searchCache.size >= 20) searchCache = new Map();
    searchCache.set(key, hits);
    return hits;
  }
  function search(query = '', offset = 0) {
    const matches = all(query);
    return {items: matches.slice(offset, offset + 24), total: matches.length, offset, status};
  }
  return {online, resolve, scan, search, all, addFile, save, status, has: (id) => entries.has(id)};
}
