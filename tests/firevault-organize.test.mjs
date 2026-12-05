import test from 'node:test';
import assert from 'node:assert/strict';
import {organizeReview, reviewCandidate, versionKey} from '../scripts/lib-firevault-organize.mjs';
const edit = (id, name, folder = 'Short Videos') => ({id, name, folder, source: 'local'});
test('review hides raw unknown and known technical exports without mutating inventory', () => {
  const rows = [
    edit('a', 'Moment v02.mp4'),
    edit('b', 'C1132.MP4', 'Camera'),
    edit('c', 'Moment proxy v03.mp4'),
    edit('d', 'Episode master final.mp4'),
  ];
  const before = JSON.stringify(rows);
  assert.deepEqual(
    organizeReview(rows).items.map((x) => x.id),
    ['a'],
  );
  assert.equal(JSON.stringify(rows), before);
});
test('title versions are explicitly suggested and retain every alternative', () => {
  const result = organizeReview([
    edit('a', 'Night rating - v02.mp4'),
    edit('b', 'Night rating - v01.mp4'),
  ]);
  assert.equal(result.items.length, 1);
  assert.equal(result.candidateCount, 2);
  assert.equal(result.items[0].versions.length, 2);
  assert.match(result.items[0].groupBasis, /Suggested/);
});
test('camera counters and distinct YouTube moments are not merged', () => {
  assert.notEqual(versionKey(edit('a', 'C1132.mp4')), versionKey(edit('b', 'C1132.mp4')));
  const row = {...edit('a', 'same.mp4'), youtube: {id: 'source', start: 1, end: 10}};
  assert.notEqual(versionKey(row), versionKey({...row, youtube: {...row.youtube, start: 20}}));
});
test('cloud originals and verified posts are not review candidates', () => {
  const row = {
    id: 'a',
    name: 'clip.mp4',
    source: 'vm',
    status: 'completed',
    preview: '/api/clips/a/video',
  };
  assert.equal(reviewCandidate(row), true);
  assert.equal(reviewCandidate({...row, librarySource: true}), false);
  assert.equal(reviewCandidate({...row, publishedVerified: true}), false);
  assert.equal(reviewCandidate({...row, offline: true}), false);
});
test('review rotates folders without losing candidates', () => {
  const rows = [
    edit('a', 'one.mp4', 'Short Videos/A'),
    edit('b', 'two.mp4', 'Short Videos/A'),
    edit('c', 'three.mp4', 'Short Videos/B'),
  ];
  assert.deepEqual(
    organizeReview(rows).items.map((x) => x.id),
    ['a', 'c', 'b'],
  );
});

test('episode exports and silent versions remain outside review shortlist', () => {
  assert.equal(
    reviewCandidate(edit('x', 'RoadRunners-Bama-v51-4K-FINAL.mp4', 'Episodes/Bama')),
    false,
  );
  assert.equal(reviewCandidate(edit('y', 'E3-v0 VERIFIED SILENT VIDEO ONLY.mp4')), false);
  assert.equal(reviewCandidate(edit('z', 'Bama-short-v2.mp4', 'Episodes/Bama')), true);
});
