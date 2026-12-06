import {readFile, appendFile, mkdir, realpath, stat} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import path from 'node:path';
import {parseArgs, requireArg, loadEnv, outputsRoot} from './lib.mjs';
const usage = `Usage: bun scripts/firevault-acquisition-audit.mjs --catalog FILE --audit FILE [--out DIR]
Serial, resumable metadata-only enrichment. Keeps original files untouched.
Output records.jsonl preserves prior profile evidence and adds acquisition metadata.
Use firevault:source-evidence to validate and publish the completed snapshot.`;
const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(usage);
  process.exit(0);
}
loadEnv();
const execute = promisify(execFile);
const catalog = JSON.parse(await readFile(requireArg(args, 'catalog', usage), 'utf8'));
const prior = (await readFile(requireArg(args, 'audit', usage), 'utf8'))
  .trim()
  .split('\n')
  .filter(Boolean)
  .map(JSON.parse);
const index = new Map(catalog.items.map((item) => [item.id, item]));
const root = await realpath(catalog.root);
const out = path.resolve(args.out || path.join(outputsRoot, 'acquisition-audit'));
await mkdir(out, {recursive: true});
const destination = path.join(out, 'records.jsonl');
if (destination === path.resolve(args.audit)) throw new Error('Never overwrite the input audit');
let completed = [];
try {
  completed = (await readFile(destination, 'utf8'))
    .trim()
    .split('\n')
    .filter(Boolean)
    .map(JSON.parse);
} catch (error) {
  if (error.code !== 'ENOENT') throw error;
}
const saved = new Map(completed.map((row) => [row.id, row]));
const allowed =
  /gamma|color|model|encoder|creation|whitebalance|make|software|lens|focal|aperture|fnumber|shutter|exposure|(?:^|[._])iso/i;
const privateTag = /serial|gps|location|owner|author/i;
const pictureProfileTag = /(?:^|[.:])picture[ _-]?profile$/i;
const extractor = 'ffprobe-format-tags-v2';
let scanned = 0,
  failed = 0,
  reused = 0;
for (const previous of prior) {
  const asset = index.get(previous.id);
  if (!asset) continue;
  const row = {...previous};
  try {
    const file = await realpath(path.resolve(root, asset.relative));
    if (!file.startsWith(root + path.sep)) throw new Error('Asset escapes catalog root');
    const before = await stat(file);
    const old = saved.get(asset.id);
    if (
      old?.acquisitionAudit?.status === 'complete' &&
      old.acquisitionAudit.extractor === extractor &&
      old.identity.bytes === before.size &&
      Math.abs(old.identity.mtimeNs / 1e6 - before.mtimeMs) < 1
    ) {
      reused++;
      continue;
    }
    if (
      before.size !== previous.identity?.bytes ||
      Math.abs(previous.identity?.mtimeNs / 1e6 - before.mtimeMs) >= 1
    )
      throw new Error('Source changed since profile audit; repeat profile audit first');
    const {stdout} = await execute(
      'ffprobe',
      [
        '-v',
        'error',
        '-analyzeduration',
        '0',
        '-probesize',
        '1048576',
        '-show_format',
        '-show_streams',
        '-of',
        'json',
        file,
      ],
      {timeout: 25000, maxBuffer: 8 * 1024 ** 2},
    );
    const probe = JSON.parse(stdout);
    const tags = probe.format?.tags ?? {};
    row.tags = Object.fromEntries(
      Object.entries(tags).filter(
        ([key]) => !privateTag.test(key) && (allowed.test(key) || pictureProfileTag.test(key)),
      ),
    );
    row.acquisitionAudit = {
      status: 'complete',
      at: new Date().toISOString(),
      extractor,
      limitation:
        'File-level metadata only; absent fields and time-varying settings are not inferred.',
    };
    const after = await stat(file);
    if (before.size !== after.size || before.mtimeMs !== after.mtimeMs)
      throw new Error('Source changed during probe');
  } catch (error) {
    failed++;
    row.acquisitionAudit = {status: 'error', message: error.message, at: new Date().toISOString()};
  }
  await appendFile(destination, JSON.stringify(row) + '\n', {mode: 0o600});
  scanned++;
  if (scanned % 250 === 0)
    console.log(JSON.stringify({scanned, reused, failed, total: prior.length}));
}
console.log(JSON.stringify({scanned, reused, failed, total: prior.length, destination}));
if (failed) process.exitCode = 2;
