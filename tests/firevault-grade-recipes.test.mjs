import test from 'node:test';
import assert from 'node:assert/strict';
import {gradeRecipe} from '../scripts/lib-firevault-grade-recipes.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
const asset = {id: 'a', name: 'source.mov', relative: 'source.mov', bytes: 100, modified: 1};
const identity = reviewIdentity(asset);
const evidence = {identity, status: 'embedded-evidence', profile: 'rec709', signal: 'bt709'};
const screen = {
  identity,
  status: 'ready',
  report: {
    samples: Array.from({length: 3}, () => ({
      mean_luma: 100,
      dark_fraction: 0,
      bright_fraction: 0,
    })),
    video: {
      color_transfer: 'arib-std-b67',
      color_primaries: 'bt2020',
      color_space: 'bt2020nc',
      color_range: 'tv',
    },
  },
};
test('verified SDR can become a preview candidate but never auto approval or fake PowerGrade', () => {
  const r = gradeRecipe(asset, evidence, screen, null, []);
  assert.equal(r.status, 'preview-candidate');
  assert.equal(r.review.approved, false);
  assert.equal(r.nativePowerGrade.status, 'not-exported');
  assert.equal(r.identity, identity);
});
test('unknown, stale, offline, failed and dark footage remains held', () => {
  for (const [a, e, s] of [
    [asset, {...evidence, profile: 'unverified', status: 'needs-profile-review'}, screen],
    [asset, {...evidence, identity: 'old'}, screen],
    [{...asset, offline: true}, evidence, screen],
    [asset, evidence, {...screen, status: 'failed'}],
    [asset, evidence, {...screen, report: {...screen.report, samples: []}}],
  ])
    assert.equal(gradeRecipe(a, e, s, null, []).status, 'held');
});
test('HDR has an explicit transform candidate but does not reuse encoded luminance as SDR balance', () => {
  const r = gradeRecipe(
    asset,
    {...evidence, profile: 'hlg', signal: 'arib-std-b67'},
    screen,
    null,
    [],
  );
  assert.equal(r.nodes[0].status, 'normalization-candidate');
  assert.equal(r.nodes[1].filter, null);
  assert.equal(r.status, 'held');
  assert.equal(
    gradeRecipe(asset, {...evidence, dolbyVision: true}, screen, null, []).nodes[0].status,
    'blocked',
  );
  const missing = gradeRecipe(
    asset,
    {...evidence, profile: 'hlg'},
    {...screen, report: {...screen.report, video: {}}},
    null,
    [],
  );
  assert.equal(missing.status, 'held');
  assert.equal(missing.nodes[0].status, 'blocked');
});
test('CLI emits a complete pack and refuses overwriting it', async (t) => {
  const {mkdtemp, writeFile, readFile, rm} = await import('node:fs/promises');
  const {tmpdir} = await import('node:os');
  const {join} = await import('node:path');
  const {spawnSync} = await import('node:child_process');
  const root = await mkdtemp(join(tmpdir(), 'grade-pack-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  for (const [name, data] of Object.entries({
    catalog: {items: [asset]},
    evidence: {assets: {a: evidence}},
    quality: {assets: {a: screen}, reviews: {}},
  }))
    await writeFile(join(root, name + '.json'), JSON.stringify(data));
  const args = [
    'scripts/firevault-grade-pack.mjs',
    '--catalog',
    join(root, 'catalog.json'),
    '--evidence',
    join(root, 'evidence.json'),
    '--quality',
    join(root, 'quality.json'),
    '--out',
    join(root, 'pack'),
  ];
  const run = spawnSync(process.execPath, args, {encoding: 'utf8'});
  assert.equal(run.status, 0, run.stderr);
  const manifest = JSON.parse(await readFile(join(root, 'pack/manifest.json'), 'utf8'));
  assert.equal(manifest.total, 1);
  assert.equal(manifest.looks.length, 2);
  assert.equal(manifest.nativePowerGradesExported, 0);
  const recipe = JSON.parse((await readFile(join(root, 'pack/recipes.jsonl'), 'utf8')).trim());
  assert.equal(recipe.assetId, 'a');
  assert.equal(recipe.status, 'preview-candidate');
  assert.notEqual(spawnSync(process.execPath, args, {encoding: 'utf8'}).status, 0);
});
test('native Rust camelCase exposure samples produce a guarded preview recipe', () => {
  const native = {
    ...screen,
    report: {
      ...screen.report,
      samples: Array.from({length: 3}, () => ({meanLuma: 70, darkFraction: 0, brightFraction: 0})),
    },
  };
  const recipe = gradeRecipe(asset, evidence, native, null, []);
  assert.equal(recipe.status, 'preview-candidate');
  assert.equal(recipe.nodes[1].status, 'applied-conservative-balance');
  assert.equal(recipe.review.approved, false);
});
