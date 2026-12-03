import {readdir, lstat, unlink} from 'node:fs/promises';
import path from 'node:path';

// Only app-generated thumbnail names are eligible. Originals, receipts and
// partial uploads are deliberately outside this cache's authority.
export async function prunePreviewCache(
  directory,
  {
    protectedNames = new Set(),
    maxBytes = 1024 ** 3,
    maxAgeMs = 30 * 86400000,
    now = Date.now(),
  } = {},
) {
  const files = [];
  for (const name of await readdir(directory)) {
    if (!/^[a-f0-9]{64}\.jpg$/.test(name) || protectedNames.has(name)) continue;
    const file = path.join(directory, name),
      info = await lstat(file);
    if (info.isFile()) files.push({file, bytes: info.size, modified: info.mtimeMs});
  }
  let bytes = files.reduce((sum, file) => sum + file.bytes, 0),
    removed = 0;
  for (const file of files.sort((a, b) => a.modified - b.modified)) {
    if (bytes <= maxBytes && now - file.modified <= maxAgeMs) continue;
    await unlink(file.file);
    bytes -= file.bytes;
    removed++;
  }
  return {removed, bytes};
}
