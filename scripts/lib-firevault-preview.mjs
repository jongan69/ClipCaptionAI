import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {stat, mkdir} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import path from 'node:path';
const exec = promisify(execFile);
export async function createPreviews({directory, catalog, busy = () => false}) {
  await mkdir(directory, {recursive: true});
  let tail = Promise.resolve();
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
  return {get};
}
