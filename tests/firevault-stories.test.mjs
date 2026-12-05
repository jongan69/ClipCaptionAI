import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, readFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {reviewIdentity, createReviews} from '../scripts/lib-firevault-review.mjs';
import {createStories} from '../scripts/lib-firevault-stories.mjs';
import {
  momentKey,
  diverseMoments,
  semanticCandidates,
  validateStorySelection,
} from '../scripts/lib-firevault-story-search.mjs';
import {indexingCoverage, fairIndexOrder} from '../scripts/lib-firevault-coverage.mjs';
async function fixture(t) {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'fv-story-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const assets = [
    {id: 'a'.repeat(32), name: 'a.mp4', bytes: 100, modified: 1},
    {id: 'b'.repeat(32), name: 'b.mp4', bytes: 100, modified: 1},
  ];
  const catalog = {
    all: () => assets,
    resolve: async (id) => ({
      asset: assets.find((a) => a.id === id),
      file: path.join(dir, id + '.mp4'),
    }),
  };
  const reviews = await createReviews({file: path.join(dir, 'reviews.json')});
  const items = assets.map((a, i) => ({
    assetId: a.id,
    identity: reviewIdentity(a),
    available: true,
    start: 0,
    end: 5,
    summary: i ? 'The crowd cheers after the performance' : 'I feel nervous before this DJ set',
    tags: [],
    people: [],
    media: '/media/' + a.id,
  }));
  const moments = {
    search: async () => ({items, coverage: {eligibleAssets: 2, fullyTranscribedAssets: 2}}),
  };
  const complete = async (system, data) =>
    data.candidates
      ? {
          shots: data.candidates.map((c, i) => ({
            key: c.key,
            role: i ? 'payoff' : 'setup',
            reason: 'Relevant source speech',
          })),
          gaps: [],
        }
      : {queries: ['nervous DJ', 'crowd cheers']};
  const renders = [];
  let registered = null;
  const generations = {
    list: () => renders,
    add: async (sourceId, prompt, plan, id) => {
      renders.push({id, status: 'ready', sourceId, plan});
    },
    resolve: async (id) => ({file: id}),
    registerStory: async (s) => {
      registered = s;
    },
  };
  const options = {
    stateDirectory: dir,
    directory: dir,
    catalog,
    reviews,
    moments,
    generations,
    complete,
    capacity: async () => null,
    assemble: async () => {},
  };
  return {
    ...options,
    assets,
    items,
    renders,
    registered: () => registered,
    service: await createStories(options),
  };
}
test('semantic expansion finds paraphrases and preserves quote constraints and coverage', async (t) => {
  const f = await fixture(t);
  const found = await f.service.search('anticipation becomes a successful show');
  assert.equal(found.candidates.length, 2);
  assert.equal(found.coverage.eligibleAssets, 2);
  assert.equal((await f.service.search('find "not actually spoken"')).candidates.length, 0);
  await assert.rejects(
    semanticCandidates('test', f.moments, f.reviews, f.catalog, async () => ({
      queries: ['x'.repeat(201)],
    })),
    /expansion/,
  );
});
test('plans exclude review failures and stale feedback is not applied to changed media', async (t) => {
  const f = await fixture(t);
  const a = f.assets[0];
  await f.reviews.update(
    {
      id: a.id,
      identity: reviewIdentity(a),
      revision: 0,
      role: 'raw',
      decision: 'changes-requested',
      notes: 'Wrong person; inspect again',
    },
    async () => a,
  );
  assert.equal((await f.service.plan({prompt: 'DJ show'})).shots.length, 1);
  a.bytes++;
  f.items[0].identity = reviewIdentity(a);
  assert.equal((await f.service.plan({prompt: 'DJ show'})).shots.length, 2);
});
test('reviewed story renders once, persists provenance and supports immutable reorder', async (t) => {
  const f = await fixture(t);
  const draft = await f.service.plan({prompt: 'Nerves before a successful performance'});
  const revised = await f.service.revise({
    id: draft.id,
    keys: draft.shots.map((s) => s.key).reverse(),
  });
  assert.notEqual(revised.id, draft.id);
  assert.equal(revised.shots[0].key, draft.shots[1].key);
  await f.service.render({id: revised.id});
  await f.service.render({id: revised.id});
  for (let i = 0; i < 3; i++) await f.service.tick();
  assert.equal(f.renders.length, 2);
  assert.equal(f.service.list()[0].status, 'ready');
  assert.equal(f.registered().shots.length, 2);
  const saved = JSON.parse(await readFile(path.join(f.stateDirectory, 'stories.json')));
  assert.equal(saved.records[1].status, 'ready');
});
test('changed review/source, unsupported candidate, duplicate and overbudget shots fail closed', async (t) => {
  const f = await fixture(t);
  const d = await f.service.plan({prompt: 'DJ show'});
  f.assets[0].modified++;
  await assert.rejects(f.service.render({id: d.id}), /changed/);
  const c = f.items.map((r) => ({...r, key: momentKey(r)}));
  const shot = {key: c[0].key, role: 'setup', reason: 'evidence'};
  assert.throws(
    () => validateStorySelection({shots: [{...shot, key: 'invented'}], gaps: []}, c, 60),
    /unsupported/,
  );
  const deduped = validateStorySelection({shots: [shot, shot], gaps: []}, c, 60);
  assert.equal(deduped.shots.length, 1);
  assert.match(deduped.gaps[0], /Repeated/);
  const bounded = validateStorySelection({shots: [shot], gaps: []}, c, 1);
  assert.equal(bounded.shots.length, 0);
  assert.match(bounded.gaps[0], /duration budget/);
  assert.equal(diverseMoments([c[0], {...c[0], start: 1}]).length, 1);
});
test('empty evidence and gaps cannot silently become an export', async (t) => {
  const f = await fixture(t);
  f.items.splice(0);
  const d = await f.service.plan({prompt: 'DJ show'});
  assert.equal(d.shots.length, 0);
  assert.ok(d.gaps.length);
  await assert.rejects(f.service.render({id: d.id}), /nonempty/);
});
test('coverage merges overlapping ranges and fair indexing rotates across sources', () => {
  const a = {id: 'a', bytes: 1},
    b = {id: 'b', bytes: 1};
  const identity = reviewIdentity(a);
  const jobs = [
    {
      assetId: 'a',
      identity,
      status: 'ready',
      createdAt: '2026-12-04T12:00:00Z',
      range: {start: 0, end: 10},
      report: {duration: 20, transcript: {status: 'ready'}},
    },
    {
      assetId: 'a',
      identity,
      status: 'ready',
      range: {start: 5, end: 15},
      report: {duration: 20, transcript: {status: 'ready'}},
    },
  ];
  const c = indexingCoverage([a, b], jobs);
  assert.equal(c.transcribedSeconds, 15);
  assert.equal(c.partial, 1);
  assert.equal(c.unprocessed, 1);
  assert.equal(fairIndexOrder([a, b], jobs)[0].id, 'b');
  assert.equal(fairIndexOrder([a, b], jobs, 'a')[0].id, 'a');
});
test('model failure and worker pressure recover without leaving planning locked', async (t) => {
  const f = await fixture(t);
  let fail = true;
  const s = await createStories({
    ...f,
    complete: async (...args) => {
      if (fail) throw new Error('model offline');
      return f.complete(...args);
    },
  });
  await assert.rejects(s.plan({prompt: 'DJ show'}), /offline/);
  assert.equal(s.busy(), false);
  fail = false;
  assert.equal((await s.plan({prompt: 'DJ show'})).shots.length, 2);
  const pressure = await createStories({...f, capacity: async () => 'Waiting for swap'});
  await assert.rejects(pressure.search('DJ show'), /swap/);
  assert.equal(pressure.busy(), false);
});
test('gaps require explicit acknowledgement and interrupted exports fail visibly on restart', async (t) => {
  const f = await fixture(t);
  const complete = async (...args) => {
    const v = await f.complete(...args);
    if (v.shots) v.gaps = ['No crowd video verified'];
    return v;
  };
  const s = await createStories({...f, complete});
  const d = await s.plan({prompt: 'DJ show'});
  await assert.rejects(s.render({id: d.id}), /acknowledge/);
  await s.render({id: d.id, acknowledgeGaps: true});
  const restored = await createStories({...f, complete});
  assert.equal(restored.list()[0].status, 'failed');
  assert.match(restored.list()[0].error, /Interrupted/);
});
test('segment failure prevents final registration and newer feedback invalidates pending exports', async (t) => {
  const f = await fixture(t);
  const d = await f.service.plan({prompt: 'DJ show'});
  await f.service.render({id: d.id});
  await f.service.tick();
  f.renders[0].status = 'failed';
  f.renders[0].error = 'decode failed';
  await f.service.tick();
  assert.equal(f.service.list()[0].status, 'failed');
  assert.equal(f.registered(), null);
  const other = await f.service.plan({prompt: 'DJ show'});
  await f.service.render({id: other.id});
  const a = f.assets[0];
  await f.reviews.update(
    {
      id: a.id,
      identity: reviewIdentity(a),
      revision: 0,
      role: 'raw',
      decision: 'rejected',
      notes: 'Duplicate',
    },
    async () => a,
  );
  await f.service.tick();
  assert.match(f.service.list()[0].error, /changed/);
});
test('near-identical transcript versions consolidate and transcript failures remain visible', () => {
  const base = {
    assetId: 'a',
    identity: 'x',
    start: 0,
    end: 5,
    available: true,
    summary: 'Today we are getting ready for the biggest DJ performance of the entire year',
  };
  assert.equal(
    diverseMoments([base, {...base, assetId: 'b', summary: base.summary + ' tonight'}]).length,
    1,
  );
  const a = {id: 'a', bytes: 2};
  const report = {duration: 5, transcript: {status: 'failed'}};
  assert.equal(
    indexingCoverage([a], [{assetId: a.id, identity: reviewIdentity(a), status: 'ready', report}])
      .failed,
    1,
  );
});
test('manual annotation corrections invalidate old story selections', async (t) => {
  const f = await fixture(t);
  f.items[0].revision = 1;
  f.items[0].evidenceKind = 'editor-observation';
  const d = await f.service.plan({prompt: 'DJ show'});
  f.items[0].revision = 2;
  await assert.rejects(f.service.render({id: d.id}), /annotation changed/);
});
test('alternate invitations consolidate despite speech-recognition differences', () => {
  const summary =
    "If you live in Bay City and you're not doing anything on May 20th I'm gonna be hosting a rave That's footage from the last one we did in Lakeside Doors open at 8 it's going until 3am Tickets are at example.test All the rest of the details are in the caption Alright bye";
  const alternate =
    "If you live in Bay City and you're not doing anything on May 20th I'm gonna be hosting a rave That's footage of the last one doors open at 8 it's going till 3 a.m Tickets are a example dot test rest details are in the caption All right bye";
  const base = {assetId: 'a', identity: 'x', available: true, start: 0, end: 18, summary};
  assert.equal(diverseMoments([base, {...base, assetId: 'b', summary: alternate}]).length, 1);
  assert.throws(
    () => validateStorySelection({shots: [], gaps: ['a'.repeat(64)]}, [], 60),
    /structure/,
  );
});
test('interview concepts do not treat sung lyrics as interview dialogue', async (t) => {
  const f = await fixture(t);
  f.items[1].summary = '♪ The DJ performs for the crowd ♪';
  const result = await f.service.search('DJ interview using spoken dialogue');
  assert.ok(result.candidates.every((c) => !c.summary.includes('♪')));
});
test('distinct story concepts do not collapse into one generation version group', async () => {
  const {versionKey} = await import('../scripts/lib-firevault-organize.mjs');
  const a = {
    id: 'one',
    source: 'edit',
    sourceId: 'same',
    plan: {start: 0, end: 30, mute: false},
    story: {shots: []},
  };
  assert.notEqual(versionKey(a), versionKey({...a, id: 'two'}));
});
test('editing-purpose correction invalidates a queued story before rendering', async (t) => {
  const f = await fixture(t);
  let revision = 0;
  const purposes = {
    enrich: (rows) =>
      rows.map((row) => ({
        ...row,
        editing: {categories: ['dialogue'], revision, blocked: false, preference: 'neutral'},
      })),
  };
  const s = await createStories({...f, purposes});
  const draft = await s.plan({prompt: 'DJ show', purpose: 'dialogue'});
  assert.equal(draft.purpose, 'dialogue');
  await s.render({id: draft.id});
  revision++;
  await s.tick();
  assert.match(s.list()[0].error, /Editing preference changed/);
  assert.equal(f.renders.length, 0);
});

test('open source corrections block queued rendering and changed context requires replanning', async (t) => {
  const f = await fixture(t);
  let context = {revision: 0, status: 'none', stale: false};
  const service = await createStories({...f, sourceContext: () => context});
  const draft = await service.plan({prompt: 'DJ show'});
  context = {revision: 1, status: 'open', stale: false};
  await assert.rejects(service.render({id: draft.id}), /needs correction/);
  context = {revision: 1, status: 'resolved', stale: false};
  await assert.rejects(service.render({id: draft.id}), /context changed/);
});
