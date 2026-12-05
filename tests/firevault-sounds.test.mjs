import test from 'node:test';
import assert from 'node:assert/strict';
import {soundCandidates} from '../scripts/lib-firevault-sounds.mjs';
import {soundRoute} from '../scripts/lib-firevault-sound-http.mjs';
const row = {
  assetId: 'a',
  identity: 'v1',
  available: true,
  stale: false,
  start: 2,
  end: 5,
  summary: 'Crowd cheering near DJ',
  evidenceKind: 'ai-visual-suggestion',
  media: '/media/a#t=2,5',
};
test('sound discovery preserves provenance and never claims hearing or clearance', () => {
  const result = soundCandidates([row, row, {...row, stale: true}, {...row, available: false}]);
  assert.equal(result.total, 1);
  assert.deepEqual(result.items[0].sound.categories, ['reaction', 'ambience', 'music']);
  assert.equal(result.items[0].sound.musicFlag, true);
  assert.equal(result.items[0].sound.cue.clearedForReuse, false);
  assert.match(result.items[0].sound.basis, /not confirmed/);
  assert.equal(result.items[0].sound.cue.identity, 'v1');
});
test('transcript dialogue, categories, pagination and invalid ranges', () => {
  const rows = Array.from({length: 32}, (_, i) => ({
    ...row,
    assetId: String(i),
    summary: 'Hello there',
    evidenceKind: 'transcript',
  }));
  assert.equal(soundCandidates(rows, {category: 'dialogue'}).items.length, 30);
  assert.equal(soundCandidates(rows, {offset: 30}).items.length, 2);
  assert.equal(soundCandidates(rows, {category: 'impact'}).total, 0);
  assert.equal(
    soundCandidates([
      {...row, start: -1},
      {...row, end: 2},
      {...row, end: NaN},
    ]).total,
    0,
  );
  assert.equal(soundCandidates([row], {query: 'unicorn'}).total, 0);
  assert.throws(() => soundCandidates([], {category: 'no'}));
  assert.throws(() => soundCandidates([], {offset: NaN}));
  assert.throws(() => soundCandidates([], {query: 'x'.repeat(501)}));
});
test('sound endpoint is read-only and exposes coverage', async () => {
  const replies = [];
  const deps = {
    catalog: {all: () => [{id: 'a', name: 'source.mp4', folder: 'Episodes/Utah', source: 'local'}]},
    req: {method: 'GET'},
    res: {},
    url: new URL('http://local/api/sounds'),
    moments: {
      search: async () => ({
        items: [row, {...row, assetId: 'excluded'}],
        coverage: {transcribedAssets: 1},
      }),
    },
    json: (_res, status, data) => replies.push({status, data}),
  };
  assert.equal(await soundRoute(deps), true);
  assert.equal(replies[0].data.total, 1);
  await soundRoute({...deps, req: {method: 'POST'}});
  assert.equal(replies[1].status, 405);
  assert.equal(await soundRoute({...deps, url: new URL('http://local/other')}), false);
});
