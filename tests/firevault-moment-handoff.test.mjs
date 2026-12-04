import {test} from 'node:test';
import assert from 'node:assert/strict';
import {momentDraftLink, draftRange, openLinkedMoment} from '../assets/firevault/moment-handoff.js';
const asset = {id: 'a'.repeat(32), source: 'local', review: {identity: 'b'.repeat(64)}};
const params = (start, end, revision = asset.review.identity) =>
  new URLSearchParams({asset: asset.id, start, end, revision});
test('moment handoff carries the source revision and bounded surrounding context', () => {
  const link = momentDraftLink({
    assetId: asset.id,
    identity: asset.review.identity,
    start: 2,
    end: 2.1,
  });
  const query = new URL(link, 'http://localhost').searchParams;
  assert.equal(query.get('asset'), asset.id);
  assert.equal(query.get('revision'), asset.review.identity);
  assert.deepEqual(draftRange(query, asset, 5), {start: 0, end: 5});
  const long = new URL(
    momentDraftLink({assetId: asset.id, identity: asset.review.identity, start: 100, end: 300}),
    'http://localhost',
  );
  assert.deepEqual(draftRange(long.searchParams, asset, 400), {start: 95, end: 215});
});
test('invalid ranges, changed revisions, offline and remote sources cannot prefill an edit', () => {
  for (const query of [
    params('', '2'),
    params('NaN', '3'),
    params('-1', '3'),
    params('3', '2'),
    params('0', '121'),
    params('0', '2', 'old'),
  ])
    assert.throws(() => draftRange(query, asset, 10));
  assert.throws(() => draftRange(params('0', '2'), {...asset, offline: true}, 10));
  assert.throws(() => draftRange(params('0', '2'), {...asset, source: 'vm'}, 10));
  assert.throws(() => draftRange(params('11', '12'), asset, 10));
});
test('a stale link does not open the editor or issue a render request', async () => {
  let opened = false;
  const calls = [];
  await assert.rejects(
    openLinkedMoment({
      search: params('0', '2', 'old').toString(),
      api: async (url) => {
        calls.push(url);
        return {asset};
      },
      openVideo: () => {
        opened = true;
      },
      ui: () => {
        throw new Error('Unexpected UI access');
      },
    }),
    /revision/,
  );
  assert.equal(opened, false);
  assert.deepEqual(calls, [`/api/assets/${asset.id}`]);
});
