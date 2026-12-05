import test from 'node:test';
import assert from 'node:assert/strict';
import {reviewPerformers} from '../scripts/lib-firevault-performers.mjs';
const clipId = 'c316bac0-9b93-421b-8801-a783f3ca785d';
const postId = '7714897535030005022';
const url = `https://www.tiktok.com/@clipmagnet69/video/${postId}`;
const clip = {
  id: clipId,
  name: 'Edit',
  status: 'completed',
  preview: `/api/clips/${clipId}/video`,
  publishing: {account: 'clipmagnet69', url, visibilityVerified: true},
};
const row = {clipId, postId, url, views: 100};
const metrics = {formatTest: {leaders: {lifetime: [row], at72Hours: []}}};
test('only the matching verified and available export gets a download', () => {
  const project = (c) =>
    reviewPerformers(
      {autoPostAccount: 'clipmagnet69', clips: [c]},
      metrics,
      'https://vm.example.test',
    ).lifetime[0];
  assert.equal(project(clip).download, `https://vm.example.test${clip.preview}`);
  for (const patch of [
    {status: 'failed'},
    {librarySource: true},
    {mediaRemovedAt: 'today'},
    {preview: '/bad'},
    {publishing: {...clip.publishing, url: 'https://example.com'}},
    {publishing: {...clip.publishing, account: 'other'}},
    {publishing: {...clip.publishing, visibilityVerified: false}},
  ])
    assert.equal(project({...clip, ...patch}).download, null);
});
test('old VM, absent media and foreign links degrade explicitly', () => {
  assert.equal(reviewPerformers({autoPostAccount: 'test'}, {}), null);
  assert.equal(reviewPerformers({}, metrics), null);
  assert.equal(
    reviewPerformers({autoPostAccount: 'clipmagnet69'}, metrics).lifetime[0].download,
    null,
  );
  const invalid = {formatTest: {leaders: {lifetime: [{...row, url: 'javascript:alert(1)'}]}}};
  assert.deepEqual(reviewPerformers({autoPostAccount: 'clipmagnet69'}, invalid).lifetime, []);
});
