import {readDeployment} from './lib-firevault-deployment.mjs';
import {readFile, readdir, stat, mkdir, writeFile, rename} from 'node:fs/promises';
import {randomUUID} from 'node:crypto';
import path from 'node:path';
import {parseArgs, requireArg, outputsRoot, emitJsonResult} from './lib.mjs';
import {reviewIdentity} from './lib-firevault-review.mjs';
import {excludedDevice} from './lib-firevault-policy.mjs';
import {accountLocalAsset, summarizeAccounting} from './lib-firevault-evidence-accounting.mjs';
const usage = `Usage: bun scripts/firevault-evidence-accounting.mjs --state DIRECTORY [--vm-audit FILE] [--supplement FILE] [--out FILE] [--json]
Reconcile saved catalogs with metadata evidence. Read-only to footage and live state.
Offline caches, excluded archives, failures and pending audits remain explicit.
This is catalog accounting, not proof that all camera settings are recoverable.`;
const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(usage);
  process.exit(0);
}
const state = path.resolve(requireArg(args, 'state', usage));
async function readJSON(file) {
  return JSON.parse(await readFile(file, 'utf8'));
}
async function directoryExists(root) {
  try {
    return (await stat(root)).isDirectory();
  } catch (error) {
    if (error.code === 'ENOENT') return false;
    throw error;
  }
}
const deployment = await readDeployment(path.join(state, 'deployment.json'));
const evidence = await readJSON(path.join(state, 'source-evidence.json'));
if (args.supplement) {
  const supplement = await readJSON(path.resolve(args.supplement));
  if (supplement.version !== 1 || !supplement.assets)
    throw new Error('Invalid evidence supplement');
  for (const [id, proof] of Object.entries(supplement.assets)) {
    if (evidence.assets[id]) throw new Error('Supplement must not overwrite existing evidence');
    evidence.assets[id] = proof;
  }
}
const names = (await readdir(state)).filter(
  (name) => name === 'catalog.json' || /^source-[a-f0-9]{20}\.json$/.test(name),
);
const rows = [],
  scopes = [];
for (const name of names) {
  const catalog = await readJSON(path.join(state, name));
  if (!path.isAbsolute(catalog.root) || !Array.isArray(catalog.items))
    throw new Error('Invalid catalog snapshot');
  const scope = {
    root: catalog.root,
    online: await directoryExists(catalog.root),
    excluded: excludedDevice(catalog, deployment),
  };
  scopes.push({...scope, count: catalog.items.length, snapshot: name});
  for (const asset of catalog.items)
    rows.push(
      accountLocalAsset(
        {...asset, identity: reviewIdentity(asset)},
        evidence.assets[asset.id],
        scope,
      ),
    );
}
const cloud = await readJSON(path.join(state, 'cloud.json'));
const vmAudit = args['vm-audit'] ? await readJSON(path.resolve(args['vm-audit'])) : null;
const remote = new Map((vmAudit?.rows ?? []).map((row) => [row.id, row]));
const cloudRows = cloud.items.map((item) => ({
  id: item.id,
  name: item.name,
  disposition: remote.has(item.id)
    ? (remote.get(item.id).accountingDisposition ?? remote.get(item.id).sourceAvailability)
    : item.mediaRemoved
      ? 'media-removed-in-saved-catalog'
      : 'remote-metadata-not-reconciled',
  sourceEvidence: remote.get(item.id)?.sources ?? [],
  alternateMedia: remote.get(item.id)?.alternateMedia ?? [],
  archiveCheck: remote.get(item.id)?.archiveCheck ?? null,
  stage: item.stage,
  status: item.status,
}));
const report = {
  version: 1,
  kind: 'firevault-evidence-accounting',
  createdAt: new Date().toISOString(),
  evidenceUpdatedAt: evidence.summary.updatedAt,
  supplement: args.supplement ? path.resolve(args.supplement) : null,
  scopes,
  summary: summarizeAccounting(rows),
  rows,
  cloud: {
    catalogUpdatedAt: cloud.updatedAt,
    auditCheckedAt: vmAudit?.checkedAt ?? null,
    count: cloudRows.length,
    unmatchedCatalogIds: cloud.items.filter((item) => !remote.has(item.id)).map((item) => item.id),
    rows: cloudRows,
    uncatalogedRemote: (vmAudit?.rows ?? []).filter(
      (row) => !cloud.items.some((item) => item.id === row.id),
    ),
  },
  limitations: [
    'Catalog snapshots only; offline devices and intentionally excluded archives are not rescanned.',
    'Online means root path exists; this does not attest the mounted volume UUID.',
    'Evidence freshness uses the catalog identity; no new media hashes are calculated.',
    'A separate filesystem coverage report is required to detect uncataloged formats.',
    'Camera settings are not yet linked to verified released timelines and engagement.',
  ],
};
report.accountingComplete =
  report.summary.accountingComplete &&
  Boolean(vmAudit) &&
  report.cloud.unmatchedCatalogIds.length === 0 &&
  report.cloud.uncatalogedRemote.length === 0;
const out = path.resolve(args.out || path.join(outputsRoot, 'footage-accounting.json'));
if (path.extname(out) !== '.json' || out.startsWith(state + path.sep))
  throw new Error('Choose a separate JSON report outside live state');
try {
  const previous = await readJSON(out);
  if (previous.kind !== report.kind) throw new Error('Refusing to replace a non-accounting file');
} catch (error) {
  if (error.code !== 'ENOENT') throw error;
}
await mkdir(path.dirname(out), {recursive: true});
const temporary = `${out}.${randomUUID()}.tmp`;
await writeFile(temporary, JSON.stringify(report), {flag: 'wx', mode: 0o600});
await rename(temporary, out);
emitJsonResult(
  {
    out,
    ...report.summary,
    accountingComplete: report.accountingComplete,
    cloudCount: cloudRows.length,
  },
  args.json,
);
if (!args.json)
  console.log(
    `Accounted for ${rows.length} local catalog entries and listed ${cloudRows.length} remote entries: ${out}`,
  );
