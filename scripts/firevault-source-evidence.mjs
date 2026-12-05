import {readFile, stat, realpath, writeFile, rename, mkdir} from 'node:fs/promises';
import path from 'node:path';
import {createHash, randomUUID} from 'node:crypto';
import {parseArgs, loadEnv, requireArg, outputsRoot, emitJsonResult} from './lib.mjs';
import {classifySourceEvidence} from './lib-firevault-source-profile.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
const usage = `Usage: bun run firevault:source-evidence -- --catalog FILE --audit FILE [--out FILE] [--json]
Build a source-evidence snapshot from a completed JSONL metadata audit.
Preserves originals and owner reviews. Does not probe, grade, transfer or publish footage.
Default output: outputsRoot/source-evidence.json; explicitly choose live state to activate.`;
const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(usage);
  process.exit(0);
}
loadEnv();
async function readBounded(file) {
  const resolved = path.resolve(file);
  if ((await stat(resolved)).size > 64 * 1024 ** 2)
    throw new Error('Evidence input exceeds 64 MiB');
  return readFile(resolved, 'utf8');
}
const catalogText = await readBounded(requireArg(args, 'catalog', usage));
const auditText = await readBounded(requireArg(args, 'audit', usage));
const catalog = JSON.parse(catalogText);
if (!Array.isArray(catalog.items) || !path.isAbsolute(catalog.root))
  throw new Error('Invalid catalog');
const root = await realpath(catalog.root);
const index = new Map(catalog.items.map((asset) => [asset.id, asset]));
const rows = new Map(
  auditText
    .trim()
    .split('\n')
    .filter(Boolean)
    .map((line) => {
      const row = JSON.parse(line);
      if (!/^[a-f0-9]{32}$/.test(row.id)) throw new Error('Invalid audit asset ID');
      return [row.id, row];
    }),
);
const assets = {};
for (const [id, row] of rows) {
  const asset = index.get(id);
  if (!asset) continue;
  const file = await realpath(path.resolve(root, asset.relative)).catch((error) => {
    if (error.code === 'ENOENT') return null;
    throw error;
  });
  if (file && !file.startsWith(root + path.sep)) throw new Error('Asset escapes catalog root');
  const info = file ? await stat(file) : null;
  const proof = classifySourceEvidence(row);
  if (
    !info ||
    info.size !== row.identity?.bytes ||
    Math.abs(info.mtimeMs - row.identity?.mtimeNs / 1e6) > 1
  ) {
    proof.status = 'source-changed';
    proof.handling = 'Source changed since audit; re-audit before correction.';
  }
  assets[id] = {identity: reviewIdentity(asset), ...proof};
}
const digest = (text) => createHash('sha256').update(text).digest('hex');
const summary = {
  audited: Object.keys(assets).length,
  total: catalog.items.length,
  catalogSha256: digest(catalogText),
  auditSha256: digest(auditText),
  updatedAt: new Date().toISOString(),
  transformsApplied: false,
  originalsModified: false,
  acquisition: {
    complete: Object.values(assets).filter((asset) => asset.acquisitionAudit.status === 'complete')
      .length,
    error: Object.values(assets).filter((asset) => asset.acquisitionAudit.status === 'error')
      .length,
    pending: Object.values(assets).filter(
      (asset) => asset.acquisitionAudit.status === 'not-audited',
    ).length,
  },
};
const out = path.resolve(args.out || path.join(outputsRoot, 'source-evidence.json'));
if (
  path.extname(out) !== '.json' ||
  [path.resolve(args.catalog), path.resolve(args.audit)].includes(out)
)
  throw new Error('Choose a separate JSON evidence output; never overwrite inputs or media');
try {
  const previous = JSON.parse(await readFile(out, 'utf8'));
  if (previous.version !== 1 || !previous.assets || !previous.summary)
    throw new Error('Refusing to replace a file that is not a source-evidence snapshot');
} catch (error) {
  if (error.code !== 'ENOENT') throw error;
}
await mkdir(path.dirname(out), {recursive: true});
const temp = `${out}.${randomUUID()}.tmp`;
await writeFile(temp, JSON.stringify({version: 1, summary, assets}), {flag: 'wx', mode: 0o600});
await rename(temp, out);
emitJsonResult({out, ...summary}, args.json);
if (!args.json) console.log(`Saved ${summary.audited} source evidence records to ${out}`);
