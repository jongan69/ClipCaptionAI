import {test} from 'node:test';
import assert from 'node:assert/strict';
import {
  transcriptRanges,
  nextIndexRange,
  rangeSamples,
} from '../scripts/lib-firevault-index-ranges.mjs';

test('long-source indexing resumes the first gap and merges overlapping coverage', () => {
  assert.deepEqual(nextIndexRange([], 2000, 900), {start: 0, end: 900});
  assert.deepEqual(
    nextIndexRange(
      [
        {start: 0, end: 900},
        {start: 1800, end: 2000},
      ],
      2000,
      900,
    ),
    {start: 900, end: 1800},
  );
  assert.equal(
    nextIndexRange(
      [
        {start: 0, end: 900},
        {start: 800, end: 1800},
        {start: 1800, end: 2000},
      ],
      2000,
      900,
    ),
    null,
  );
  assert.deepEqual(
    nextIndexRange(
      [
        {start: 0, end: 900},
        {start: 950, end: 1000},
      ],
      2000,
      900,
    ),
    {start: 900, end: 950},
  );
});
test('failed, sampled-only, stale and out-of-source jobs never claim speech coverage', () => {
  const ready = {
    assetId: 'source',
    identity: 'revision',
    status: 'ready',
    range: {start: 0, end: 900},
    report: {duration: 2000, transcript: {status: 'ready'}},
  };
  const rows = [
    ready,
    {...ready, identity: 'old'},
    {...ready, assetId: 'other'},
    {...ready, status: 'failed'},
    {...ready, report: {duration: 2000}},
    {...ready, range: {start: -1, end: 100}},
    {...ready, range: {start: 100, end: 2001}},
  ];
  assert.deepEqual(transcriptRanges(rows, 'source', 'revision', 2000), [{start: 0, end: 900}]);
});
test('legacy transcripts claim only their reported duration and samples stay inside each range', () => {
  const job = {
    assetId: 'source',
    identity: 'revision',
    status: 'ready',
    report: {duration: 300, transcript: {status: 'ready'}},
  };
  assert.deepEqual(transcriptRanges([job], 'source', 'revision', 1000), [{start: 0, end: 300}]);
  const samples = rangeSamples({start: 900, end: 950}, 4);
  assert.equal(samples.length, 4);
  assert.ok(samples.every((value) => value > 900 && value < 950));
  assert.deepEqual(
    samples,
    [...samples].sort((a, b) => a - b),
  );
});

test('verified silent sources finish audio inspection without inventing speech', () => {
  const job = {
    assetId: 'source',
    identity: 'revision',
    status: 'ready',
    report: {duration: 30, transcript: {status: 'no-audio', segments: []}},
  };
  assert.deepEqual(transcriptRanges([job], 'source', 'revision', 30), [{start: 0, end: 30}]);
  assert.deepEqual(transcriptRanges([job], 'source', 'revision', 30, false), []);
  assert.equal(nextIndexRange(transcriptRanges([job], 'source', 'revision', 30), 30, 300), null);
});
