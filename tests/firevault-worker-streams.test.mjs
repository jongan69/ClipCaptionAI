import {test} from 'bun:test';
import assert from 'node:assert/strict';
import {workerProbeMetadata, workerVideoStream} from '../scripts/lib-firevault-worker-streams.mjs';
import {createWorkerPilotStore} from '../scripts/lib-firevault-worker-pilot.mjs';
const video = {codec_type: 'video', width: 3840, height: 2160, disposition: {attached_pic: 0}};
const poster = {codec_type: 'video', width: 960, height: 540, disposition: {attached_pic: 1}};
test('exposure screening admits one moving video with smaller attached poster and multiple audio tracks', () => {
  assert.equal(
    workerVideoStream({streams: [video, {codec_type: 'audio'}, {codec_type: 'audio'}, poster]}),
    video,
  );
});
test('real multiple videos and ambiguous artwork stay held', () => {
  for (const streams of [
    [video, video],
    [poster, video],
    [poster],
    [video, {...poster, width: 3840, height: 2160}],
    [video, {...poster, disposition: {attached_pic: 1, default: 1}}],
    [{...video, width: 0}],
  ])
    assert.throws(() => workerVideoStream({streams}));
  assert.equal(workerVideoStream({streams: [video]}), video);
});
test('priority pilot is next without losing ordinary queued work or duplicating the source revision', () => {
  const store = createWorkerPilotStore(':memory:');
  try {
    const base = {
      version: 1,
      task: 'quality',
      identity: 'revision',
      processingVersion: 'firevault-quality/1',
    };
    store.enqueue({...base, jobId: 'normal', assetId: 'normal'}, 'windows');
    store.enqueue({...base, jobId: 'pilot', assetId: 'cached'}, 'windows', 100);
    store.enqueue({...base, jobId: 'duplicate', assetId: 'cached'}, 'windows', 100);
    assert.equal(store.claim('windows', {quality: base.processingVersion}).jobId, 'pilot');
    assert.equal(store.summary().jobs.find((j) => j.id === 'normal').state, 'queued');
    assert.equal(store.summary().jobs.length, 2);
  } finally {
    store.close();
  }
});

test('successful ffprobe exit with decoder errors never qualifies corrupted media', () => {
  const stdout = JSON.stringify({streams: [video], format: {duration: '62.697'}});
  assert.throws(
    () =>
      workerProbeMetadata({
        stdout,
        stderr: 'Invalid NAL unit size. Prediction is not allowed in AAC-LC.',
      }),
    /media errors/,
  );
  assert.equal(workerProbeMetadata({stdout, stderr: ''}).format.duration, '62.697');
});
