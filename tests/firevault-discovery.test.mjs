import test from 'node:test';
import assert from 'node:assert/strict';
import {discoveryOptions, discoverFootage} from '../scripts/lib-firevault-discovery.mjs';
const rows = [
  {
    id: 'a',
    name: 'Z.mp4',
    folder: 'Salt Lake City',
    location: 'T9',
    modified: 100,
    ingestedAt: '2026-11-15T12:00:00Z',
  },
  {id: 'b', name: 'A.mp4', folder: 'Tampa', location: 'Archive', modified: 200},
  {
    id: 'c',
    name: 'B.mp4',
    folder: 'Salt Lake City',
    location: 'Archive',
    modified: 50,
    ingestedAt: '2026-12-01T12:00:00Z',
  },
];
const search = (query) => discoverFootage(rows, discoveryOptions(new URLSearchParams(query)));
test('recent ingestion differs from file time; unknown dates sort last without removing footage', () => {
  assert.deepEqual(
    search('sort=ingested').items.map((x) => x.id),
    ['c', 'a', 'b'],
  );
  assert.deepEqual(
    search('').items.map((x) => x.id),
    ['b', 'a', 'c'],
  );
  assert.deepEqual(
    search('sort=oldest').items.map((x) => x.id),
    ['c', 'a', 'b'],
  );
  assert.deepEqual(
    search('sort=name').items.map((x) => x.id),
    ['b', 'c', 'a'],
  );
  assert.equal(search('').missingImportDates, 1);
  assert.deepEqual(
    rows.map((x) => x.id),
    ['a', 'b', 'c'],
  );
});
test('timezones, inclusive endpoints, folder and storage filters compose before paging', () => {
  assert.deepEqual(
    search(
      'dateField=ingested&after=2026-12-01T07:00:00-05:00&before=2026-12-01T12:00:00Z&folder=lake&storage=Archive',
    ).items.map((x) => x.id),
    ['c'],
  );
  assert.equal(search('storage=T9&folder=Tampa').items.length, 0);
  assert.deepEqual(search('folder=lake').storageLocations, ['Archive', 'T9']);
});
test('invalid or ambiguous date filters fail explicitly', () => {
  for (const q of [
    'sort=oops',
    'dateField=captured',
    'after=2026-01-01',
    'after=garbage',
    'after=2026-02-01T00:00Z&before=2026-01-01T00:00Z',
    `folder=${'x'.repeat(301)}`,
  ])
    assert.throws(() => search(q));
});
