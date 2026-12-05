import test from 'node:test';
import assert from 'node:assert/strict';
import {
  accountLocalAsset,
  summarizeAccounting,
} from '../scripts/lib-firevault-evidence-accounting.mjs';
const asset = {id: 'asset', relative: 'clip.mp4', identity: 'current'};
const scope = {root: '/media', online: true, excluded: false};
const proof = {
  identity: 'current',
  source: 'Pocket 4P',
  evidence: 'embedded',
  profile: 'hlg',
  reportedProfile: 'hlg',
  acquisitionAudit: {status: 'complete'},
  acquisition: {lens: {status: 'recorded'}, iso: {status: 'not-recorded'}},
};
test('accounted footage can still have unknown technical settings', () => {
  const row = accountLocalAsset(asset, proof, scope);
  assert.equal(row.disposition, 'audited');
  assert.ok(row.missingAcquisition.includes('iso'));
  assert.ok(row.missingAcquisition.includes('shutter'));
  assert.equal(row.missingAcquisition.includes('lens'), false);
  const result = summarizeAccounting([row]);
  assert.equal(result.accountingComplete, true);
  assert.equal(result.identificationComplete, false);
  assert.equal(result.missingFields.iso, 1);
});
test('stale, failed, offline and archived evidence never counts as identified', () => {
  const cases = [
    [undefined, scope, 'pending-audit'],
    [{...proof, identity: 'old'}, scope, 'source-changed'],
    [{...proof, status: 'source-changed'}, scope, 'source-changed'],
    [{...proof, status: 'error'}, scope, 'audit-error'],
    [{...proof, acquisitionAudit: {status: 'error'}}, scope, 'audit-error'],
    [proof, {...scope, online: false}, 'offline-cached'],
    [proof, {...scope, excluded: true}, 'archive-excluded'],
  ];
  for (const [evidence, location, disposition] of cases) {
    const row = accountLocalAsset(asset, evidence, location);
    assert.equal(row.disposition, disposition);
    assert.equal(row.camera, 'unverified');
    assert.equal(summarizeAccounting([row]).identificationComplete, false);
  }
  assert.equal(
    summarizeAccounting([accountLocalAsset(asset, undefined, scope)]).accountingComplete,
    false,
  );
});

test('empty coverage never claims complete identification', () => {
  assert.equal(summarizeAccounting([]).identificationComplete, false);
});

test('accounting CLI preserves state and reports explicit pending and remote gaps', async (t) => {
  const {mkdtemp, mkdir, writeFile, readFile, rm} = await import('node:fs/promises');
  const {tmpdir} = await import('node:os');
  const path = await import('node:path');
  const {execFile} = await import('node:child_process');
  const {promisify} = await import('node:util');
  const run = promisify(execFile);
  const root = await mkdtemp(path.join(tmpdir(), 'fv-account-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const state = path.join(root, 'state');
  await mkdir(state);
  await writeFile(
    path.join(state, 'deployment.json'),
    JSON.stringify({
      version: 1,
      vmOrigin: 'https://vm.example.test',
      expectedPostAccount: 'test',
      folders: ['.'],
      excludedRoots: [],
      localAliases: [],
    }),
  );
  const catalog = JSON.stringify({
    root,
    items: [{id: 'a', relative: 'clip.mp4', bytes: 1, modified: 1}],
  });
  await writeFile(path.join(state, 'catalog.json'), catalog);
  await writeFile(
    path.join(state, 'source-evidence.json'),
    JSON.stringify({summary: {updatedAt: 'snapshot'}, assets: {}}),
  );
  await writeFile(
    path.join(state, 'cloud.json'),
    JSON.stringify({
      updatedAt: 'snapshot',
      items: [{id: 'remote', name: 'clip', mediaRemoved: false}],
    }),
  );
  const out = path.join(root, 'accounting.json');
  const args = [
    'scripts/firevault-evidence-accounting.mjs',
    '--state',
    state,
    '--out',
    out,
    '--json',
  ];
  const {stdout} = await run(process.execPath, args);
  assert.equal(JSON.parse(stdout).accountingComplete, false);
  const report = JSON.parse(await readFile(out, 'utf8'));
  assert.equal(report.rows[0].disposition, 'pending-audit');
  assert.equal(report.cloud.rows[0].disposition, 'remote-metadata-not-reconciled');
  assert.equal(await readFile(path.join(state, 'catalog.json'), 'utf8'), catalog);
  const vm = path.join(root, 'vm.json');
  await writeFile(
    vm,
    JSON.stringify({
      checkedAt: 'now',
      rows: [
        {id: 'remote', sourceAvailability: 'present', sources: []},
        {id: 'new', sources: []},
      ],
    }),
  );
  await run(process.execPath, [...args, '--vm-audit', vm]);
  const reconciled = JSON.parse(await readFile(out, 'utf8'));
  assert.equal(reconciled.cloud.rows[0].disposition, 'present');
  assert.equal(reconciled.cloud.uncatalogedRemote.length, 1);
  assert.equal(reconciled.accountingComplete, false);
  const {reviewIdentity} = await import('../scripts/lib-firevault-review.mjs');
  const supplement = path.join(root, 'supplement.json');
  await writeFile(
    supplement,
    JSON.stringify({
      version: 1,
      assets: {
        a: {
          ...proof,
          identity: reviewIdentity({id: 'a', relative: 'clip.mp4', bytes: 1, modified: 1}),
        },
      },
    }),
  );
  await writeFile(
    vm,
    JSON.stringify({
      checkedAt: 'now',
      rows: [{id: 'remote', sourceAvailability: 'present', sources: []}],
    }),
  );
  await run(process.execPath, [...args, '--vm-audit', vm, '--supplement', supplement]);
  const complete = JSON.parse(await readFile(out, 'utf8'));
  assert.equal(complete.accountingComplete, true);
  assert.equal(complete.summary.identificationComplete, false);
  await writeFile(out, JSON.stringify({ownerData: 'keep'}));
  await assert.rejects(run(process.execPath, args), /non-accounting file/);
  assert.equal(JSON.parse(await readFile(out, 'utf8')).ownerData, 'keep');
});
