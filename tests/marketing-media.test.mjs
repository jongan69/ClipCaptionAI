import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import {execute, success, setup, seedHistoricalGeneration} from './helpers/marketing-run.mjs';

test('rerender uses registered generation snapshots when provider output is replaced', (t) => {
  const fx = setup(t, {paid: true, output: true});
  seedHistoricalGeneration(fx.directoryRun, {[fx.generated]: 'generated'});
  success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(fs.existsSync(fx.env.HIGGS_CALLS), false);
  const propsPath = path.join(fx.directoryRun, 'artifacts/previews/vertical-props.json');
  const props = JSON.parse(fs.readFileSync(propsPath, 'utf8'));
  assert.match(props.timeline[0].src, /vertical-/);
  assert.doesNotMatch(props.timeline[0].src, /generated\.mp4$/);
  fs.writeFileSync(fx.generated, 'replaced-original');
  success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(
    JSON.parse(fs.readFileSync(propsPath, 'utf8')).timeline[0].src,
    props.timeline[0].src,
  );
  assert.equal(success(execute(fx, 'qa', ['--run', 'safety'])).technical, 'passed');
});

test('corrupt registered snapshots are rejected instead of being blessed by recollection', (t) => {
  const fx = setup(t, {paid: true, output: true});
  seedHistoricalGeneration(fx.directoryRun, {[fx.generated]: 'generated'});
  success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(fs.existsSync(fx.env.HIGGS_CALLS), false);
  const assets = JSON.parse(
    fs.readFileSync(path.join(fx.directoryRun, 'assets/index.json'), 'utf8'),
  );
  fs.appendFileSync(assets.find((asset) => asset.type === 'generated').path, 'tampered');
  const result = execute(fx, 'execute', ['--run', 'safety']);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /ARTIFACT_HASH_MISMATCH/);
});

test('pre-existing output cannot be charged or accepted as a new generation', (t) => {
  const fx = setup(t, {paid: true});
  fs.writeFileSync(fx.generated, 'old-output');
  const result = execute(fx, 'execute', ['--run', 'safety', '--live-execution']);
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /REMOTE_AI_DISABLED/);
  const local = success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(local.status, 'awaiting-assets');
  assert.deepEqual(local.finals, []);
  assert.equal(fs.readFileSync(fx.generated, 'utf8'), 'old-output');
  assert.equal(fs.existsSync(fx.env.HIGGS_CALLS), false);
  const run = JSON.parse(fs.readFileSync(path.join(fx.directoryRun, 'run.json'), 'utf8'));
  assert.deepEqual(run.providerJobs, {});
});

test('generated slideshow uses its snapshot even when the original is replaced', (t) => {
  const fx = setup(t, {paid: true, output: true, slides: true});
  seedHistoricalGeneration(fx.directoryRun, {[fx.generated]: 'generated'});
  success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(fs.existsSync(fx.env.HIGGS_CALLS), false);
  const propsPath = path.join(fx.directoryRun, 'artifacts/previews/vertical-slide-01-props.json');
  const before = JSON.parse(fs.readFileSync(propsPath, 'utf8'));
  fs.writeFileSync(fx.generated, 'replacement');
  success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(
    JSON.parse(fs.readFileSync(propsPath, 'utf8')).timeline[0].src,
    before.timeline[0].src,
  );
});

test('pending generated slideshow waits without copying its missing source', (t) => {
  const fx = setup(t, {paid: true, slides: true});
  seedHistoricalGeneration(fx.directoryRun, {[fx.generated]: null});
  const result = success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(fs.existsSync(fx.env.HIGGS_CALLS), false);
  assert.equal(result.status, 'awaiting-assets');
  assert.deepEqual(result.finals, []);
});

test('ambiguous historical provider receipt cannot bless an unverified file', (t) => {
  const fx = setup(t, {paid: true, output: true});
  const receipts = seedHistoricalGeneration(fx.directoryRun, {[fx.generated]: 'unverified'});
  const runFile = path.join(fx.directoryRun, 'run.json');
  const record = JSON.parse(fs.readFileSync(runFile, 'utf8'));
  assert.equal(Object.keys(receipts).length, 1);
  for (const key of Object.keys(receipts)) {
    record.providerJobs[key] = {status: 'submission-uncertain'};
  }
  fs.writeFileSync(runFile, JSON.stringify(record));
  const result = success(execute(fx, 'execute', ['--run', 'safety']));
  assert.equal(result.status, 'awaiting-assets');
  assert.deepEqual(result.finals, []);
  assert.equal(fs.existsSync(fx.env.HIGGS_CALLS), false);
  assert.deepEqual(JSON.parse(fs.readFileSync(runFile, 'utf8')).providerJobs, record.providerJobs);
});
