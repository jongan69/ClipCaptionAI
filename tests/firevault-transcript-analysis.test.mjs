import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {analyzeLocalTranscript, localVisionModel} from '../scripts/ai-provider.mjs';
import {createTranscriptAnalysis} from '../scripts/lib-firevault-transcript-analysis.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
const speech = 'I lost my wallet outside the concert in Utah.';
function transport(value) {
  return async (url, options) => {
    assert.ok(url.startsWith('http://127.0.0.1:11434/'));
    if (url.endsWith('tags'))
      return {ok: true, json: async () => ({models: [{...localVisionModel}]})};
    assert.equal(JSON.parse(options.body).think, false);
    return {
      ok: true,
      json: async () => ({
        done: true,
        done_reason: 'stop',
        message: {content: JSON.stringify(value)},
      }),
    };
  };
}
test('local speech analysis requires verbatim support and cannot grant identity or publish approval', async () => {
  const result = await analyzeLocalTranscript(
    speech,
    transport({summary: 'Lost wallet', tags: ['lost wallet'], quotes: ['lost my wallet']}),
  );
  assert.equal(result.confirmed, false);
  assert.equal(result.model, localVisionModel.name);
  await assert.rejects(
    analyzeLocalTranscript(
      speech,
      transport({summary: 'Invented', tags: [], quotes: ['He found it']}),
    ),
    /verbatim/,
  );
});
test('analysis resumes without duplicate work and respects current source identity and busy workers', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'fv-speech-analysis-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const asset = {id: 'asset', bytes: 100, modified: 1};
  const identity = reviewIdentity(asset);
  const catalog = {all: () => [asset], resolve: async () => ({asset})};
  const passage = {start: 0, end: 5, summary: speech};
  const frameJobs = {
    list: () => [
      {
        assetId: asset.id,
        identity,
        status: 'ready',
        report: {
          duration: 5,
          transcript: {status: 'ready', segments: [{start: 0, end: 5, text: speech}]},
        },
      },
    ],
  };
  let blocked = true,
    calls = 0;
  const options = {
    stateDirectory: root,
    catalog,
    frameJobs,
    busy: () => blocked,
    capacity: async () => null,
    analyze: async () => {
      calls++;
      return {
        summary: 'Lost wallet',
        tags: ['wallet'],
        quotes: ['lost my wallet'],
        confirmed: false,
      };
    },
  };
  const worker = await createTranscriptAnalysis(options);
  await worker.tick();
  assert.equal(calls, 0);
  blocked = false;
  await worker.tick();
  assert.equal(calls, 1);
  assert.equal(worker.read().ready, 1);
  assert.equal(worker.lookup(asset.id, identity, passage).summary, 'Lost wallet');
  const restarted = await createTranscriptAnalysis(options);
  await restarted.tick();
  assert.equal(calls, 1);
  asset.modified = 2;
  await restarted.tick();
  assert.equal(calls, 1);
});
test('numbered model references are resolved to exact source excerpts, rejecting invented indexes', async () => {
  const result = await analyzeLocalTranscript(
    speech,
    transport({summary: 'Lost wallet', tags: ['wallet'], quoteIndexes: [0]}),
  );
  assert.deepEqual(result.quotes, [speech]);
  await assert.rejects(
    analyzeLocalTranscript(
      speech,
      transport({summary: 'Lost wallet', tags: [], quoteIndexes: [999]}),
    ),
    /verbatim/,
  );
});
test('a failed local analysis retries once after cooldown without losing source evidence', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'fv-speech-retry-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const asset = {id: 'asset', bytes: 100, modified: 1},
    identity = reviewIdentity(asset);
  let time = Date.now(),
    calls = 0;
  const worker = await createTranscriptAnalysis({
    stateDirectory: root,
    now: () => time,
    capacity: async () => null,
    catalog: {all: () => [asset], resolve: async () => ({asset})},
    frameJobs: {
      list: () => [
        {
          assetId: asset.id,
          identity,
          status: 'ready',
          report: {
            duration: 5,
            transcript: {status: 'ready', segments: [{start: 0, end: 5, text: speech}]},
          },
        },
      ],
    },
    analyze: async () => {
      calls++;
      throw new Error('Invalid local response');
    },
  });
  await worker.tick();
  assert.equal(calls, 1);
  await worker.tick();
  assert.equal(calls, 1);
  time += 300001;
  await worker.tick();
  assert.equal(calls, 2);
  time += 300001;
  await worker.tick();
  assert.equal(calls, 2);
  assert.equal(worker.read().failed, 1);
});
