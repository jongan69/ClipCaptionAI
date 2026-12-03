import path from 'node:path';
import {createReadStream} from 'node:fs';
import {mkdir, stat, statfs, writeFile, rename, rmdir} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {createHash, randomUUID} from 'node:crypto';
import {parseArgs} from './lib.mjs';
import {assetId} from './lib-firevault-catalog.mjs';
import {tiktokLiveUrl, liveFormat, captureSeconds} from './lib-firevault-live.mjs';
const exec = promisify(execFile),
  args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(
    'Record an active TikTok LIVE into FireVault.\nUsage: bun scripts/firevault-live.mjs --root <mounted-archive> --url <canonical-live-url> [--minutes 120]\nSaves five-minute original-quality segments; stops offline, on errors, low storage or the time limit. Never publishes directly.',
  );
  process.exit(0);
}
const url = tiktokLiveUrl(args.url),
  minutes = Number(args.minutes ?? 120);
if (!args.root || !Number.isInteger(minutes) || minutes < 1 || minutes > 720)
  throw new Error('Choose an archive and 1–720 minutes.');
const root = path.resolve(args.root),
  creator = new URL(url).pathname.split('/')[1].slice(1);
const identity = await stat(root);
if (identity.dev === (await stat('/')).dev)
  throw new Error('Use a mounted external archive, not internal storage.');
const directory = path.join(root, 'FireVault/Uploads'),
  control = path.join(root, 'FireVault/LiveCaptures', creator);
await mkdir(control, {recursive: true});
await mkdir(directory, {recursive: true});
const lock = path.join(control, 'active.lock');
await mkdir(lock);
const session = randomUUID(),
  statusFile = path.join(control, 'status.json');
const state = {
  session,
  creator,
  url,
  phase: 'starting',
  startedAt: new Date().toISOString(),
  segments: [],
  error: null,
};
const controller = new AbortController();
process.once('SIGINT', () => controller.abort());
process.once('SIGTERM', () => controller.abort());
async function save() {
  await writeFile(statusFile + '.tmp', JSON.stringify(state, null, 2), {mode: 0o600});
  await rename(statusFile + '.tmp', statusFile);
}
async function online() {
  const current = await stat(root);
  if (current.dev !== identity.dev || current.ino !== identity.ino)
    throw new Error('Archive disconnected; capture stopped.');
}
async function capture(seconds) {
  await online();
  const disk = await statfs(root);
  if (disk.bavail * disk.bsize < 10 * 1024 ** 3 + 512 * 1024 ** 2)
    throw new Error('Capture paused to preserve archive space.');
  const {stdout} = await exec(
    'yt-dlp',
    ['--skip-download', '--dump-single-json', '--socket-timeout', '15', '--retries', '1', url],
    {timeout: 45000, maxBuffer: 16 * 1024 ** 2, signal: controller.signal},
  );
  const metadata = JSON.parse(stdout),
    format = liveFormat(metadata);
  if (!format) return false;
  const name = `tiktok-${creator}-${session}-${String(state.segments.length).padStart(4, '0')}.mp4`;
  const partial = path.join(control, name + '.part'),
    output = path.join(directory, name);
  state.phase = 'recording';
  state.currentFile = name;
  await save();
  await exec(
    'ffmpeg',
    [
      '-nostdin',
      '-hide_banner',
      '-loglevel',
      'error',
      '-rw_timeout',
      '15000000',
      '-user_agent',
      metadata.http_headers?.['User-Agent'] ?? 'Mozilla/5.0',
      '-i',
      format.url,
      '-t',
      String(seconds),
      '-fs',
      String(512 * 1024 ** 2),
      '-map',
      '0:v:0',
      '-map',
      '0:a:0?',
      '-c',
      'copy',
      '-movflags',
      '+faststart',
      '-f',
      'mp4',
      partial,
    ],
    {timeout: (seconds + 90) * 1000, maxBuffer: 32768, signal: controller.signal},
  );
  await online();
  state.phase = 'verifying';
  await save();
  const probe = JSON.parse(
    (
      await exec(
        'ffprobe',
        ['-v', 'error', '-show_format', '-show_streams', '-of', 'json', partial],
        {timeout: 20000, maxBuffer: 1024 ** 2},
      )
    ).stdout,
  );
  if (
    !probe.streams.some((stream) => stream.codec_type === 'video') ||
    Number(probe.format.duration) < 2
  )
    throw new Error('Recorded segment has no usable video.');
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(partial)) hash.update(chunk);
  const sha256 = hash.digest('hex'),
    id = assetId('FireVault/Uploads/' + name);
  // Attribution is durable before the final filename becomes visible to the catalog.
  await writeFile(
    path.join(directory, '.source-' + id + '.json'),
    JSON.stringify({sha256, sourceUrl: url}),
    {flag: 'wx', mode: 0o600},
  );
  await rename(partial, output);
  state.segments.push({
    id,
    file: name,
    sha256,
    bytes: (await stat(output)).size,
    seconds: Number(probe.format.duration),
    roomId: metadata.id,
    completedAt: new Date().toISOString(),
  });
  await save();
  console.log(
    JSON.stringify({creator, phase: 'saved', file: name, seconds: probe.format.duration}),
  );
  return true;
}
try {
  const deadline = Date.now() + minutes * 60000;
  await save();
  while (!controller.signal.aborted && captureSeconds(deadline) >= 2) {
    if (!(await capture(captureSeconds(deadline)))) break;
  }
  state.phase = controller.signal.aborted ? 'stopped' : 'finished';
  state.currentFile = null;
  await save();
} catch (error) {
  state.phase = 'error';
  state.error = controller.signal.aborted
    ? 'Capture stopped.'
    : String(error.message)
        .replace(/https?:\/\/[^\s'"<>]+/g, '[stream URL]')
        .slice(0, 1000);
  await save();
  console.error(state.error);
  process.exitCode = 1;
} finally {
  await rmdir(lock);
}
