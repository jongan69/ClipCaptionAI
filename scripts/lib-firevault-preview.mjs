import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {stat, mkdir, statfs} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import path from 'node:path';
import {prunePreviewCache} from './lib-firevault-cache.mjs';
const exec = promisify(execFile);
export async function createPreviews({directory, catalog, busy = () => false}) {
  await mkdir(directory, {recursive: true});
  let tail = Promise.resolve();
  let lastPruned = 0;
  const pending = new Map();
  async function get(id) {
    const {file, asset} = await catalog.resolve(id);
    const version = createHash('sha256')
      .update(`${id}:${asset.bytes}:${asset.modified}`)
      .digest('hex');
    const output = path.join(directory, version + '.jpg');
    if (await stat(output).catch(() => null)) return output;
    if (pending.has(version)) return pending.get(version);
    if (pending.size >= 48 || busy())
      throw new Error('Preview queued behind an edit; retry shortly.');
    const task = tail
      .catch(() => {})
      .then(async () => {
        if (busy()) throw new Error('Preview paused behind a media worker; retry shortly.');
        await catalog.online();
        if (Date.now() - lastPruned > 60000) {
          await prunePreviewCache(directory, {
            protectedNames: new Set([...pending.keys()].map((key) => key + '.jpg')),
          });
          lastPruned = Date.now();
        }
        const disk = await statfs(directory);
        if (disk.bavail * disk.bsize < 10 * 1024 ** 3 + 1024 ** 2)
          throw new Error('Preview paused to preserve 10 GiB of archive space.');
        await catalog.resolve(id);
        await exec(
          'ffmpeg',
          [
            '-nostdin',
            '-v',
            'error',
            '-threads',
            '1',
            '-filter_threads',
            '1',
            '-i',
            file,
            '-frames:v',
            '1',
            '-vf',
            'scale=320:-2',
            '-q:v',
            '5',
            '-y',
            output,
          ],
          {timeout: 20000, maxBuffer: 32768},
        );
        return output;
      });
    pending.set(version, task);
    tail = task;
    void task.finally(() => pending.delete(version)).catch(() => {});
    return task;
  }
  return {get, busy: () => pending.size > 0};
}
