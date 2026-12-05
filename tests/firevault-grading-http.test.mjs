import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, writeFile, symlink, rm, realpath} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {gradingRoute} from '../scripts/lib-firevault-grading-http.mjs';
test('grading downloads only expose allowlisted package files and reject escaping symlinks', async (t) => {
  const root = await mkdtemp(path.join(tmpdir(), 'grading-route-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  await writeFile(path.join(root, 'START-HERE.txt'), 'setup');
  const headers = {},
    replies = [],
    streamed = [];
  const args = {
    req: {method: 'GET'},
    res: {setHeader: (k, v) => (headers[k] = v)},
    url: new URL('http://local/grading/setup'),
    directory: root,
    stream: async (_req, _res, item) => streamed.push(item.file),
    json: (_res, status, body) => replies.push({status, body}),
  };
  assert.equal(await gradingRoute(args), true);
  assert.equal(streamed.length, 1);
  assert.match(headers['Content-Disposition'], /START-HERE/);
  await gradingRoute({...args, req: {method: 'POST'}});
  assert.equal(replies.at(-1).status, 405);
  await gradingRoute({...args, url: new URL('http://local/grading/download')});
  assert.equal(replies.at(-1).status, 404);
  assert.equal(await gradingRoute({...args, url: new URL('http://local/grading/private')}), false);
  await symlink('/etc/hosts', path.join(root, 'manifest.json'));
  await assert.rejects(
    gradingRoute({...args, url: new URL('http://local/grading/manifest')}),
    /escapes/,
  );
});
test('native release and workflow endpoints resolve only their fixed files', async (t) => {
  const root = await mkdtemp(path.join(tmpdir(), 'grading-native-route-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  for (const [route, name] of [
    ['resolve', 'FireVault-Resolve-v1.zip'],
    ['workflow', 'GRADING-WORKFLOW.md'],
    ['review-template', 'review-record-template.json'],
    ['qualification-queue', 'qualification-queue.json'],
  ]) {
    await writeFile(path.join(root, name), 'fixture');
    let served;
    const handled = await gradingRoute({
      req: {method: 'GET'},
      res: {setHeader() {}},
      url: new URL(`http://local/grading/${route}`),
      directory: root,
      stream: async (_req, _res, item) => {
        served = item.file;
      },
      json: () => assert.fail('unexpected error'),
    });
    assert.equal(handled, true);
    assert.equal(served, await realpath(path.join(root, name)));
  }
});
