import test from 'node:test';
import assert from 'node:assert/strict';
test('live capture help does not start a recording or require a mounted archive', async () => {
  const {execFile} = await import('node:child_process');
  const {promisify} = await import('node:util');
  const {stdout} = await promisify(execFile)(process.execPath, [
    'scripts/firevault-live.mjs',
    '--help',
  ]);
  assert.match(stdout, /Never publishes directly/);
});

test('local live capture cannot consume the streaming network', async () => {
  const {execFile} = await import('node:child_process');
  const {promisify} = await import('node:util');
  await assert.rejects(
    promisify(execFile)(process.execPath, [
      'scripts/firevault-live.mjs',
      '--url',
      'https://www.tiktok.com/@masonwttt/live',
    ]),
    /local recording is disabled/,
  );
});
