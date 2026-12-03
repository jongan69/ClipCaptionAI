import test from 'node:test';
import assert from 'node:assert/strict';
import {tiktokLiveUrl, liveFormat, captureSeconds} from '../scripts/lib-firevault-live.mjs';
test('live source selection is canonical, video-only and bounded', () => {
  assert.equal(
    tiktokLiveUrl('https://www.tiktok.com/@masonwttt/live?share=1'),
    'https://www.tiktok.com/@masonwttt/live',
  );
  for (const url of [
    'https://tiktok.com.evil.test/@a/live',
    'https://user@tiktok.com/@a/live',
    'http://tiktok.com/@a/live',
    'https://tiktok.com/@a/video/1',
  ])
    assert.throws(() => tiktokLiveUrl(url));
  assert.equal(liveFormat({is_live: false}), null);
  assert.throws(() =>
    liveFormat({is_live: true, formats: [{format_id: 'flv-ao', url: 'https://example.com/audio'}]}),
  );
  assert.equal(
    liveFormat({is_live: true, formats: [{format_id: 'flv-hd', url: 'https://example.com/video'}]})
      .format_id,
    'flv-hd',
  );
  assert.equal(captureSeconds(601000, 1000), 300);
  assert.equal(captureSeconds(31000, 1000), 30);
  assert.equal(captureSeconds(1000, 2000), 0);
});

test('live capture help does not start a recording or require a mounted archive', async () => {
  const {execFile} = await import('node:child_process');
  const {promisify} = await import('node:util');
  const {stdout} = await promisify(execFile)(process.execPath, [
    'scripts/firevault-live.mjs',
    '--help',
  ]);
  assert.match(stdout, /Never publishes directly/);
});
