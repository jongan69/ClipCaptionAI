import test from 'node:test';
import assert from 'node:assert/strict';
import {Readable} from 'node:stream';
import {mkdtemp, readFile, readdir, rm} from 'node:fs/promises';
import path from 'node:path';
import {tmpdir} from 'node:os';
import {createHash} from 'node:crypto';
import {receiveGradePackage, gradeIntakeRoute} from '../scripts/lib-firevault-grade-intake.mjs';
const request = (bytes, headers = {}) =>
  Object.assign(Readable.from([bytes.subarray(0, 2), bytes.subarray(2)]), {
    headers: {
      'content-type': 'application/zip',
      'content-length': String(bytes.length),
      ...headers,
    },
  });
test('intake stages bytes with a hash and never extracts or publishes them', async (t) => {
  const dir = await mkdtemp(path.join(tmpdir(), 'grade-intake-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const bytes = Buffer.concat([Buffer.from('504b0304', 'hex'), Buffer.alloc(30)]);
  const receipt = await receiveGradePackage(request(bytes), dir);
  assert.equal(receipt.sha256, createHash('sha256').update(bytes).digest('hex'));
  assert.equal(receipt.published, false);
  assert.equal(receipt.status, 'awaiting-checksum-and-content-review');
  assert.deepEqual(await readFile(path.join(dir, receipt.id + '.zip')), bytes);
  assert.equal((await readdir(dir)).length, 2);
});
test('invalid type, signature, length and overflow cannot leave partial files', async (t) => {
  const dir = await mkdtemp(path.join(tmpdir(), 'grade-intake-'));
  t.after(() => rm(dir, {recursive: true, force: true}));
  const bytes = Buffer.alloc(40);
  for (const headers of [
    {},
    {'content-type': 'text/plain'},
    {'content-length': '50'},
    {'content-length': '22'},
    {'content-length': '999999999'},
  ])
    await assert.rejects(receiveGradePackage(request(bytes, headers), dir));
  assert.deepEqual(await readdir(dir), []);
});
test('intake authorizes writes before reading the body', async () => {
  let authenticated = false;
  const args = {
    req: {method: 'POST'},
    res: {},
    url: new URL('http://local/api/grading/intake'),
    directory: '/unused',
    authorize: () => {
      authenticated = true;
      throw new Error('denied');
    },
    json: () => {},
  };
  await assert.rejects(gradeIntakeRoute(args), /denied/);
  assert.equal(authenticated, true);
  const replies = [];
  await gradeIntakeRoute({
    ...args,
    req: {method: 'GET'},
    token: 'test',
    json: (_r, s, d) => replies.push({s, d}),
  });
  assert.equal(replies[0].s, 200);
  assert.equal(await gradeIntakeRoute({...args, url: new URL('http://local/other')}), false);
});
