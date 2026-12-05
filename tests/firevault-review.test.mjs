import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, writeFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {createReviews, reviewIdentity, validateReview} from '../scripts/lib-firevault-review.mjs';
const asset = {id: 'a'.repeat(32), bytes: 20, modified: 1};
const input = {
  id: asset.id,
  identity: reviewIdentity(asset),
  revision: 0,
  role: 'edit',
  decision: 'shortlisted',
  notes: 'Strong opening',
};
async function setup(t) {
  const root = await mkdtemp(path.join(os.tmpdir(), 'fv-review-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  return path.join(root, 'reviews.json');
}
test('review survives restart and marks changed source stale', async (t) => {
  const file = await setup(t),
    reviews = await createReviews({file});
  const result = await reviews.update(input, async () => asset);
  assert.equal(result.review.revision, 1);
  const restored = await createReviews({file});
  assert.equal(restored.decorate(asset).review.decision, 'shortlisted');
  assert.equal(restored.decorate({...asset, modified: 2}).review.stale, true);
});
test('concurrent review cannot overwrite a newer decision and errors do not poison retries', async (t) => {
  const reviews = await createReviews({file: await setup(t)});
  const results = await Promise.allSettled([
    reviews.update(input, async () => asset),
    reviews.update(input, async () => asset),
  ]);
  assert.equal(results.filter((x) => x.status === 'fulfilled').length, 1);
  await assert.rejects(
    reviews.update({...input, revision: 1, identity: 'b'.repeat(64)}, async () => asset),
    /Source changed/,
  );
  assert.equal(
    (await reviews.update({...input, revision: 1, decision: 'rejected'}, async () => asset)).review
      .revision,
    2,
  );
});
test('publication approval and unbounded fields are rejected; corrupted state fails visibly', async (t) => {
  assert.throws(() => validateReview({...input, decision: 'approved'}), /decision/);
  assert.throws(() => validateReview({...input, notes: 'a'.repeat(2001)}), /Notes/);
  assert.throws(() => validateReview({...input, publish: true}), /Unsupported/);
  const file = await setup(t);
  await writeFile(file, 'invalid');
  await assert.rejects(createReviews({file}));
});
