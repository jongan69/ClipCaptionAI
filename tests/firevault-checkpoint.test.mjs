import test from 'node:test';
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';

test('checkpoint help is available without starting builds or touching runtime state', () => {
  const output = execFileSync(process.execPath, ['scripts/firevault-checkpoint.mjs', '--help'], {
    encoding: 'utf8',
  });
  assert.match(output, /Does not deploy or publish/);
  assert.match(output, /Rust 1\.100\.0/);
  assert.match(output, /--out/);
});
