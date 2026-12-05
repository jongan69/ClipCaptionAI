import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, readFile} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {createPurposes} from '../scripts/lib-firevault-purposes.mjs';
import {
  purposeKey,
  validatePurpose,
  initialPurpose,
  classifyPurpose,
} from '../scripts/lib-firevault-purpose-model.mjs';
import {createReviews, reviewIdentity} from '../scripts/lib-firevault-review.mjs';
import {semanticCandidates} from '../scripts/lib-firevault-story-search.mjs';
async function setup(t) {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-purpose-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const assets = [
    {id: 'a'.repeat(32), name: 'A.mp4', bytes: 1, modified: 1},
    {id: 'b'.repeat(32), name: 'B.mp4', bytes: 2, modified: 1},
  ];
  const catalog = {
    all: () => assets,
    resolve: async (id) => ({asset: assets.find((a) => a.id === id)}),
  };
  const items = assets.map((a, i) => ({
    assetId: a.id,
    identity: reviewIdentity(a),
    start: 0,
    end: 10,
    available: true,
    summary: i
      ? 'Colored lights illuminate a crowd with raised arms'
      : 'We are discussing equipment for the show',
    evidenceKind: i ? 'ai-visual-suggestion' : 'transcript',
  }));
  const reviews = await createReviews({file: path.join(dir, 'reviews.json')});
  let time = Date.now();
  const options = {
    stateDirectory: dir,
    catalog,
    reviews,
    moments: {search: async () => ({items, coverage: {eligibleAssets: 2}})},
    busy: () => false,
    capacity: async () => null,
    now: () => time,
    complete: async (system, data) => ({
      labels: [
        {
          category: data.evidence[0].kind === 'speech' ? 'dialogue' : 'b-roll',
          evidenceIndexes: [0],
          reason: 'A potential use supported by this observation',
        },
      ],
    }),
  };
  return {
    ...options,
    assets,
    items,
    advance: () => {
      time += 301000;
    },
    service: await createPurposes(options),
  };
}
test('classification retains literal evidence and never turns spoken party mentions into visible partying', () => {
  const e = [{kind: 'speech', text: 'I want to go to a party'}];
  const label = {
    category: 'partying',
    evidenceIndexes: [0],
    reason: 'The speaker mentions partying',
  };
  assert.throws(() => validatePurpose({labels: [label]}, e), /Speech alone/);
  assert.throws(
    () => validatePurpose({labels: [{...label, category: 'dialogue', evidenceIndexes: [5]}]}, e),
    /nonexistent/,
  );
  assert.throws(
    () =>
      validatePurpose({labels: [{...label, category: 'dialogue'}]}, [
        {kind: 'speech', text: '♪ song lyrics ♪'},
      ]),
    /spoken/,
  );
  assert.equal(
    validatePurpose({labels: [{...label, category: 'dialogue'}]}, e)[0].evidence[0].text,
    e[0].text,
  );
});
test('background worker classifies different sources, persists and exposes source-bound categories', async (t) => {
  const f = await setup(t);
  await f.service.tick();
  await f.service.tick();
  const result = await f.service.read();
  assert.equal(result.classification.classified, 2);
  assert.equal((await f.service.read({category: 'b-roll'})).items.length, 1);
  const restored = await createPurposes(f);
  assert.equal((await restored.read()).classification.classified, 2);
  const saved = JSON.parse(await readFile(path.join(f.stateDirectory, 'editing-purposes.json')));
  assert.equal(Object.keys(saved.records).length, 2);
});
test('editor corrections survive analysis, avoid is reversible and concurrent revisions cannot overwrite', async (t) => {
  const f = await setup(t);
  const id = purposeKey(f.items[0]);
  const input = {
    id,
    revision: 0,
    categories: ['comedy'],
    preference: 'preferred',
    notes: 'Keep this joke setup',
  };
  const both = await Promise.allSettled([f.service.update(input), f.service.update(input)]);
  assert.equal(both.filter((x) => x.status === 'fulfilled').length, 1);
  assert.equal((await f.service.read({category: 'comedy'})).items[0].editing.confirmed, true);
  await f.service.tick();
  assert.equal((await f.service.read({category: 'comedy'})).items[0].editing.notes, input.notes);
  await f.service.update({...input, revision: 1, preference: 'avoid'});
  assert.equal((await f.service.read({category: 'comedy'})).total, 0);
  assert.equal((await f.service.read({category: 'comedy', includeAvoided: true})).total, 1);
  const restored = await createPurposes(f);
  assert.equal(restored.enrich([f.items[0]])[0].editing.preference, 'avoid');
  await restored.update({...input, revision: 2, preference: 'neutral'});
  assert.equal((await restored.read({category: 'comedy'})).total, 1);
});
test('source and annotation changes invalidate corrections instead of relabeling different evidence', async (t) => {
  const f = await setup(t);
  const old = purposeKey(f.items[0]);
  await f.service.update({
    id: old,
    revision: 0,
    categories: ['dialogue'],
    preference: 'preferred',
    notes: '',
  });
  f.items[0].summary = 'Different moment evidence';
  await assert.rejects(
    f.service.update({id: old, revision: 1, categories: [], preference: 'neutral', notes: ''}),
    /changed/,
  );
  assert.equal(f.service.enrich([f.items[0]])[0].editing.confirmed, false);
  f.assets[0].bytes++;
  await assert.rejects(
    f.service.update({
      id: purposeKey(f.items[0]),
      revision: 0,
      categories: [],
      preference: 'neutral',
      notes: '',
    }),
    /Source changed/,
  );
});
test('classification failure is bounded, visible, and cannot overwrite editor feedback', async (t) => {
  const f = await setup(t);
  let calls = 0;
  const broken = await createPurposes({
    ...f,
    complete: async () => {
      calls++;
      throw new Error('model unavailable');
    },
  });
  await broken.tick();
  await broken.tick();
  assert.equal(calls, 2);
  await broken.tick();
  assert.equal(calls, 2);
  f.advance();
  await broken.tick();
  await broken.tick();
  f.advance();
  await broken.tick();
  assert.equal(calls, 4);
  assert.equal((await broken.read()).classification.failed, 2);
  const busy = await createPurposes({...f, busy: () => true});
  await busy.tick();
  assert.match(busy.status().message, /active media/);
});
test('purpose filters and avoidance feed semantic story candidates', async (t) => {
  const f = await setup(t);
  await f.service.tick();
  await f.service.tick();
  const found = await semanticCandidates(
    'crowd',
    f.moments,
    f.reviews,
    f.catalog,
    async () => ({queries: ['crowd']}),
    'b-roll',
    f.service.enrich,
  );
  assert.equal(found.candidates.length, 1);
  assert.equal(found.candidates[0].editing.categories[0], 'b-roll');
  const row = found.candidates[0];
  await f.service.update({
    id: row.purposeId,
    revision: 0,
    categories: ['b-roll'],
    preference: 'avoid',
    notes: 'Not useful',
  });
  const avoided = await semanticCandidates(
    'crowd',
    f.moments,
    f.reviews,
    f.catalog,
    async () => ({queries: ['crowd']}),
    'b-roll',
    f.service.enrich,
  );
  assert.equal(avoided.candidates.length, 0);
});
test('confirmed editor ranges are immediately usable and do not spend classification calls', async (t) => {
  const f = await setup(t);
  f.items[0].evidenceKind = 'editor-observation';
  f.items[0].confirmed = true;
  f.items[0].tags = ['montage'];
  const result = await f.service.read({category: 'montage'});
  assert.equal(result.items[0].editing.confirmed, true);
  assert.equal(result.items[0].editing.status, 'ready');
  await f.service.tick();
  assert.equal((await f.service.read()).classification.classified, 2);
});
test('isolated stills remain searchable selects but are not rendered as subsecond video shots', async (t) => {
  const f = await setup(t);
  f.items[1].end = 0.1;
  await f.service.tick();
  await f.service.tick();
  const result = await semanticCandidates(
    'crowd',
    f.moments,
    f.reviews,
    f.catalog,
    async () => ({queries: ['crowd']}),
    'b-roll',
    f.service.enrich,
  );
  assert.equal(result.candidates.length, 0);
  assert.equal(result.sampledOnlyCount, 1);
  assert.equal((await f.service.read({category: 'b-roll'})).total, 1);
});

test('non-speech markers are not provisional dialogue', () => {
  for (const summary of [
    '[BLANK_AUDIO]',
    '(upbeat music)',
    '[CHEERING] [INAUDIBLE]',
    '♪ sung lyrics ♪',
  ]) {
    assert.equal(initialPurpose({evidenceKind: 'transcript', summary})[0].category, 'other');
  }
  assert.equal(
    initialPurpose({evidenceKind: 'transcript', summary: '[BLANK_AUDIO] hello there'})[0].category,
    'dialogue',
  );
});

test('model schema limits visual evidence to non-dialogue uses', async () => {
  const result = await classifyPurpose(
    {evidenceKind: 'ai-visual-suggestion', summary: 'A crowd under neon lights'},
    async (_system, _input, schema) => {
      assert.ok(!schema.properties.labels.items.properties.category.enum.includes('dialogue'));
      assert.equal(schema.properties.labels.maxItems, 1);
      return {
        labels: [
          {
            category: 'b-roll',
            evidenceIndexes: [0],
            reason: 'Visible crowd establishes the venue context',
          },
        ],
      };
    },
  );
  assert.equal(result[0].category, 'b-roll');
});

test('malformed classifications get one validated repair, never an unchecked fallback', async () => {
  let calls = 0;
  const label = {
    category: 'dialogue',
    evidenceIndexes: [0],
    reason: 'Spoken invitation establishes the event',
  };
  const row = {evidenceKind: 'transcript', summary: 'Come to the show tomorrow'};
  const result = await classifyPurpose(row, async (_system, input) => {
    calls += 1;
    if (calls === 1) return {labels: [label, label]};
    assert.match(input.validationError, /unique/);
    return {labels: [label]};
  });
  assert.equal(calls, 2);
  assert.equal(result.length, 1);
  calls = 0;
  await assert.rejects(
    classifyPurpose(row, async () => {
      calls += 1;
      return {labels: [label, label]};
    }),
    /unique/,
  );
  assert.equal(calls, 2);
});
