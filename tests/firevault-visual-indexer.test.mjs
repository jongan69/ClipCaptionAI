import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, readFile, rm} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {describeLocalFrame, localVisionModel} from '../scripts/ai-provider.mjs';
import {createVisualIndexer, visualContract} from '../scripts/lib-firevault-visual-indexer.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
import {createMoments} from '../scripts/lib-firevault-moments.mjs';
const description = {
  summary: 'A red platform',
  tags: ['platform'],
  uncertainty: '',
  model: localVisionModel.name,
  digest: localVisionModel.digest,
};
const inventory = {models: [{name: localVisionModel.name, digest: localVisionModel.digest}]};
function provider(response, tags = inventory, requests = []) {
  return async (url, options) => {
    requests.push({url, options});
    return {ok: true, json: async () => (url.endsWith('tags') ? tags : response)};
  };
}
test('local vision accepts only complete validated final answers and never calls cloud', async () => {
  const requests = [];
  const response = {
    done: true,
    done_reason: 'stop',
    message: {content: JSON.stringify(description)},
  };
  assert.deepEqual(
    await describeLocalFrame(Buffer.from('preview'), provider(response, inventory, requests)),
    description,
  );
  assert.deepEqual(
    requests.map((r) => r.url),
    ['http://127.0.0.1:11434/api/tags', 'http://127.0.0.1:11434/api/chat'],
  );
  assert.equal(JSON.parse(requests[1].options.body).keep_alive, 0);
  for (const invalid of [
    {...response, done_reason: 'length'},
    {...response, message: {content: '', thinking: JSON.stringify(description)}},
    {...response, message: {content: 'invalid json'}},
    {...response, message: {content: JSON.stringify({...description, tags: [null]})}},
    {...response, message: {content: JSON.stringify({...description, uncertainty: []})}},
  ])
    await assert.rejects(describeLocalFrame(Buffer.from('preview'), provider(invalid)));
});
test('missing or changed model and oversize inputs fail before inference', async () => {
  const requests = [];
  await assert.rejects(
    describeLocalFrame(Buffer.from('preview'), provider({}, {models: []}, requests)),
    /digest/,
  );
  assert.equal(requests.length, 1);
  await assert.rejects(describeLocalFrame(Buffer.alloc(1024 * 1024 + 1), provider({})), /preview/);
  await assert.rejects(describeLocalFrame(Buffer.alloc(0), provider({})), /preview/);
  await assert.rejects(
    describeLocalFrame(Buffer.from('preview'), async () => ({ok: false})),
    /inventory/,
  );
});

async function fixture(t) {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'fv-visual-test-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const asset = {id: 'a'.repeat(32), name: 'Fixture', bytes: 3, modified: '2026-12-04'};
  const job = {
    id: 'b'.repeat(32),
    assetId: asset.id,
    identity: reviewIdentity(asset),
    status: 'ready',
    report: {duration: 10, frames: [{seconds: 2, preview: '/frames/fixture/preview.jpg'}]},
  };
  const catalog = {all: () => [asset], resolve: async () => ({asset, file: 'fixture'})};
  await writeFile(path.join(directory, 'preview.jpg'), 'fixture');
  const frameJobs = {list: () => [job], artifact: async () => path.join(directory, 'preview.jpg')};
  const moments = createMoments({
    stateDirectory: directory,
    catalog,
    probe: async () => 10,
    frameJobs,
  });
  const policy = {
    enabled: true,
    qualifiedDigest: localVisionModel.digest,
    contract: visualContract,
    maxFramesPerDay: 1,
  };
  const policyFile = path.join(directory, 'visual-indexing-policy.json');
  await writeFile(policyFile, JSON.stringify(policy));
  const config = {
    stateDirectory: directory,
    catalog,
    frameJobs,
    moments,
    capacity: async () => null,
    describe: async () => description,
  };
  return {directory, asset, job, moments, policy, policyFile, config};
}
test('retry after missing completion receipt preserves human corrections in Rust store', async (t) => {
  const f = await fixture(t);
  const worker = await createVisualIndexer(f.config);
  await worker.tick();
  assert.equal(worker.read().describedFrames, 1);
  const rows = JSON.parse(await readFile(path.join(f.directory, 'moments.json'), 'utf8'));
  await f.moments.update({
    ...rows[0],
    summary: 'Editor correction',
    evidenceKind: 'editor-observation',
    confirmed: true,
  });
  await writeFile(
    path.join(f.directory, 'visual-indexing-state.json'),
    JSON.stringify({frames: {}}),
  );
  const restarted = await createVisualIndexer(f.config);
  await restarted.tick();
  const result = await f.moments.search('Editor');
  assert.equal(result.items.length, 1);
  assert.equal(result.items[0].summary, 'Editor correction');
  assert.equal(result.items[0].revision, 2);
  assert.equal(result.items[0].confirmed, true);
  await restarted.tick();
  assert.equal(restarted.read().phase, 'budget');
});
test('resource pressure, disabled policy and stale sources make no inference calls', async (t) => {
  const f = await fixture(t);
  let calls = 0;
  f.config.describe = async () => {
    calls++;
    return description;
  };
  let worker = await createVisualIndexer({...f.config, capacity: async () => 'CPU busy'});
  await worker.tick();
  assert.equal(worker.read().message, 'CPU busy');
  worker = await createVisualIndexer({...f.config, busy: () => true});
  await worker.tick();
  assert.equal(worker.read().phase, 'waiting');
  f.asset.bytes++;
  worker = await createVisualIndexer(f.config);
  await worker.tick();
  assert.equal(worker.read().describedFrames, 0);
  await writeFile(f.policyFile, JSON.stringify({...f.policy, enabled: false}));
  worker = await createVisualIndexer(f.config);
  await worker.tick();
  assert.equal(worker.read().phase, 'disabled');
  assert.equal(calls, 0);
});
test('failure survives restart and does not immediately retry', async (t) => {
  const f = await fixture(t);
  let calls = 0;
  f.config.describe = async () => {
    calls++;
    throw new Error('Model unavailable');
  };
  let worker = await createVisualIndexer(f.config);
  await worker.tick();
  assert.equal(worker.read().failedFrames, 1);
  assert.equal(worker.read().message, 'Model unavailable');
  worker = await createVisualIndexer(f.config);
  await worker.tick();
  assert.equal(calls, 1);
  assert.equal(worker.read().failedFrames, 1);
});

test('indexing spreads the daily budget across source assets', async (t) => {
  const f = await fixture(t);
  const second = {...f.asset, id: 'c'.repeat(32)};
  const otherJob = {
    ...f.job,
    id: 'd'.repeat(32),
    assetId: second.id,
    identity: reviewIdentity(second),
  };
  f.job.report.frames.push({seconds: 4, preview: '/frames/fixture/preview.jpg'});
  f.config.catalog.all = () => [f.asset, second];
  f.config.catalog.resolve = async (id) => ({
    asset: id === second.id ? second : f.asset,
    file: 'fixture',
  });
  f.config.frameJobs.list = () => [f.job, otherJob];
  await writeFile(f.policyFile, JSON.stringify({...f.policy, maxFramesPerDay: 2}));
  const worker = await createVisualIndexer(f.config);
  await worker.tick();
  await worker.tick();
  const result = await f.moments.search('platform');
  assert.equal(result.items.length, 2);
  assert.deepEqual(
    new Set(result.items.map((row) => row.assetId)),
    new Set([f.asset.id, second.id]),
  );
});
