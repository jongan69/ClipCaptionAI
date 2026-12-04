import test from 'node:test';
import assert from 'node:assert/strict';
import {
  promptTerms,
  rankEvidence,
  transcriptPassages,
} from '../scripts/lib-firevault-transcript-search.mjs';
test('prompt retrieval joins adjacent speech with source-exact segments and bounded context', () => {
  const rows = transcriptPassages(
    [
      {start: 10, end: 12, text: 'I lost my'},
      {start: 12, end: 15, text: 'wallet in Utah.'},
      {start: 45, end: 48, text: 'We are driving home.'},
    ],
    60,
  );
  assert.equal(rows.length, 2);
  assert.equal(rows[0].summary, 'I lost my wallet in Utah.');
  assert.equal(rows[0].segments.length, 2);
  assert.equal(rows[0].contextStart, 5);
  assert.equal(rows[0].contextEnd, 20);
  const found = rankEvidence(
    rows,
    'Find footage where he is talking about losing his wallet in Utah',
  );
  assert.equal(found.length, 1);
  assert.equal(found[0].relevance.score, 1);
  assert.equal(found[0].start, 10);
});
test('quoted evidence, unknown topics and invalid timings fail visibly or return no match', () => {
  const rows = transcriptPassages(
    [
      {start: -1, end: 2, text: 'bad'},
      {start: 1, end: 99, text: 'bad'},
      {start: 2, end: 4, text: 'Blue car'},
      {start: 4, end: 5, text: ''},
    ],
    10,
  );
  assert.equal(rows.length, 1);
  assert.equal(rankEvidence(rows, '"red car"').length, 0);
  assert.equal(rankEvidence(rows, 'dancing neon concert').length, 0);
  assert.throws(() => promptTerms('x'.repeat(501)), /500/);
  assert.equal(rankEvidence(rows, '')[0].summary, 'Blue car');
});
test('relevance explains partial matches without converting spoken names to identity labels', () => {
  const row = {start: 0, end: 3, summary: 'Mason lost a wallet', people: [], confirmed: false};
  const [result] = rankEvidence([row], 'Mason wallet Utah');
  assert.deepEqual(result.people, []);
  assert.equal(result.confirmed, false);
  assert.deepEqual(result.relevance.unmatchedTerms, ['utah']);
});
