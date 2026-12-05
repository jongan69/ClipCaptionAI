import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, readFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {createSourceContext} from '../scripts/lib-firevault-context.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
import {rankEvidence} from '../scripts/lib-firevault-transcript-search.mjs';
const searchAliases = {'fyjude rave': 'fynite', 'fy.jude': 'jude', fyjude: 'jude'};
async function fixture(t) {
  const stateDirectory = await mkdtemp(path.join(os.tmpdir(), 'fv-context-'));
  t.after(() => rm(stateDirectory, {recursive: true, force: true}));
  const assets = [
    {
      id: 'a'.repeat(32),
      name: 'C001.mp4',
      folder: 'Episodes/Texas State/Originals',
      modified: 1,
      bytes: 10,
    },
    {id: 'b'.repeat(32), name: 'FYNITE-promo.mp4', folder: 'Imports', modified: 1, bytes: 10},
  ];
  const options = {
    libraryPolicy: {searchAliases, eventHints: {fynite: 'Fynite rave'}},
    stateDirectory,
    catalog: {all: () => assets, resolve: async (id) => ({asset: assets.find((a) => a.id === id)})},
    moments: {search: async () => ({items: [], coverage: {eligibleAssets: 2}})},
  };
  const store = await createSourceContext(options);
  return {store, options, assets, stateDirectory};
}
test('episode folders and Fyjude Rave find untranscribed sources without identity claims', async (t) => {
  const {store} = await fixture(t);
  const episode = await store.search({query: 'Texas State'});
  assert.equal(episode.total, 1);
  assert.equal(episode.items[0].evidenceCount, 0);
  assert.equal(episode.items[0].context.episode, 'Texas State');
  const event = await store.search({query: 'Fyjude Rave'});
  assert.equal(event.total, 1);
  assert.deepEqual(event.items[0].context.people, []);
  assert.equal((await store.search({query: 'Jace Texas State'})).total, 0);
  assert.equal(
    rankEvidence([{summary: 'FY.JUDE talking', start: 0}], 'Fyjude', searchAliases)[0].relevance
      .score,
    1,
  );
});
test('context corrections persist with history, resolve, reject stale revisions and invalidate changed sources', async (t) => {
  const {store, options, assets, stateDirectory} = await fixture(t);
  const input = {
    assetId: assets[0].id,
    identity: reviewIdentity(assets[0]),
    revision: 0,
    episode: 'Utah',
    event: 'Fynite rave',
    people: ['Jude'],
    tags: ['DJ'],
    notes: 'Owner supplied shoot labels',
    correction: 'Verify the recording date',
    status: 'open',
  };
  const saved = await store.update(input);
  assert.equal(saved.revision, 1);
  assert.equal((await store.search({corrections: 'open'})).total, 1);
  assert.equal((await store.search({query: 'Fyjude Rave'})).total, 2);
  await assert.rejects(store.update(input), /another device/);
  await store.update({...input, revision: 1, status: 'resolved'});
  const reopened = await createSourceContext(options);
  assert.equal((await reopened.search({corrections: 'resolved'})).total, 1);
  const state = JSON.parse(await readFile(path.join(stateDirectory, 'source-context.json')));
  assert.equal(state.history.length, 1);
  assets[0].modified = 2;
  assert.equal((await reopened.search({corrections: 'stale'})).total, 1);
  assert.deepEqual(reopened.context(assets[0]).people, []);
  await assert.rejects(reopened.update({...input, revision: 2}), /Source changed/);
});
test('concurrent corrections cannot overwrite each other and invalid labels fail', async (t) => {
  const {store, assets} = await fixture(t);
  const input = {
    assetId: assets[0].id,
    identity: reviewIdentity(assets[0]),
    revision: 0,
    episode: '',
    event: '',
    people: [],
    tags: [],
    notes: '',
    correction: 'Check this',
    status: 'open',
  };
  const results = await Promise.allSettled([store.update(input), store.update(input)]);
  assert.equal(results.filter((r) => r.status === 'fulfilled').length, 1);
  await assert.rejects(store.update({...input, revision: 1, correction: ''}), /Describe/);
});
