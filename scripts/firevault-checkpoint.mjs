import {spawn, execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {readFile, writeFile, mkdir, readdir, access} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {parseArgs, outputsRoot} from './lib.mjs';
import {commandPath} from './command-utils.mjs';

const args = parseArgs(process.argv.slice(2));
if (args.help || args.h) {
  console.log(
    'FireVault checkpoint: serial Rust build/tests/Clippy and Node integration checks.\nUsage: bun scripts/firevault-checkpoint.mjs [--out <manifest.json>]\nRequires Rust 1.100.0 with rustfmt/clippy and FFmpeg. Does not deploy or publish.',
  );
  process.exit(0);
}
const root = fileURLToPath(new URL('../', import.meta.url));
const env = {...process.env};
let cargo = commandPath('cargo');
if (!cargo) {
  const cache = path.join(os.homedir(), 'Library/Caches/FireVaultRust');
  cargo = path.join(cache, 'cargo/bin/cargo');
  await access(cargo).catch(() => {
    throw new Error('Install Rust 1.100.0 with rustfmt/clippy or set Cargo on PATH.');
  });
  env.CARGO_HOME = path.join(cache, 'cargo');
  env.RUSTUP_HOME = path.join(cache, 'rustup');
}
if (os.loadavg()[0] > 8)
  throw new Error('Host load exceeds 8. Retry the serial checkpoint after load drops.');
if (process.platform === 'darwin') {
  const swap = execFileSync('sysctl', ['vm.swapusage'], {encoding: 'utf8'});
  const match = /used = ([\d.]+)M/.exec(swap);
  if (!match) throw new Error('Could not measure swap usage.');
  if (Number(match[1]) > 5 * 1024)
    throw new Error('Swap exceeds 5 GiB. Free memory before the Rust build.');
}
const manifest = 'rust/firevault/Cargo.toml';
const tests = (await readdir(path.join(root, 'tests')))
  .filter((name) => /^firevault.*\.test\.mjs$/.test(name))
  .sort()
  .map((name) => 'tests/' + name);
const bunTests = tests.filter((name) =>
  /firevault-worker-(pilot|production|qualification|streams)\.test\.mjs$/.test(name),
);
const nodeTests = tests.filter((name) => !bunTests.includes(name));
const checks = [
  [cargo, ['fmt', '--manifest-path', manifest, '--check']],
  [cargo, ['test', '--locked', '--manifest-path', manifest, '-j', '1']],
  [
    cargo,
    [
      'clippy',
      '--locked',
      '--manifest-path',
      manifest,
      '-j',
      '1',
      '--all-targets',
      '--',
      '-D',
      'warnings',
    ],
  ],
  [
    cargo,
    [
      'build',
      '--release',
      '--locked',
      '--manifest-path',
      manifest,
      '-j',
      '1',
      '--bin',
      'firevault-learning',
    ],
  ],
  ['node', ['--test', '--test-concurrency=1', ...nodeTests]],
  ['bun', ['test', ...bunTests]],
  ['python3', ['-B', 'tests/firevault-qualification-client.test.py']],
  ['git', ['diff', '--check']],
  ['git', ['diff', '--cached', '--check']],
];
async function run(command, argv) {
  await new Promise((resolve, reject) => {
    const child = spawn(command, argv, {cwd: root, env, stdio: 'inherit'});
    child.on('error', reject);
    child.on('close', (code) =>
      code === 0 ? resolve() : reject(new Error(`${path.basename(command)} exited ${code}`)),
    );
  });
}
async function sourceFiles(directory) {
  const rows = [];
  for (const entry of await readdir(path.join(root, directory), {withFileTypes: true})) {
    if (entry.name === 'target' || entry.isSymbolicLink()) continue;
    const relative = path.posix.join(directory, entry.name);
    if (entry.isDirectory()) rows.push(...(await sourceFiles(relative)));
    else if (entry.isFile()) rows.push(relative);
  }
  return rows;
}
const listed = execFileSync('git', ['ls-files', '--cached', '--others', '--exclude-standard'], {
  cwd: root,
  encoding: 'utf8',
}).split('\n');
const files = [
  ...new Set([
    ...listed.filter((name) =>
      /^(scripts\/.*firevault.*\.mjs|tests\/firevault.*\.mjs|docs\/.*FIREVAULT.*\.md|package\.json|bun\.lock)$/.test(
        name,
      ),
    ),
    ...(await sourceFiles('rust/firevault')),
    ...(await sourceFiles('assets/firevault')),
  ]),
].sort();
async function hashes(names) {
  const result = {};
  for (const name of names)
    result[name] = createHash('sha256')
      .update(await readFile(path.join(root, name)))
      .digest('hex');
  return result;
}
const before = await hashes(files);
for (const [command, argv] of checks)
  await run(command, command === cargo ? ['+1.100.0', ...argv] : argv);
const after = await hashes(files);
if (JSON.stringify(before) !== JSON.stringify(after))
  throw new Error('Sources changed during verification. Rerun checkpoint.');
const binary = 'rust/firevault/target/release/firevault-learning';
const output = path.resolve(
  args.out ?? path.join(outputsRoot, 'firevault-checkpoint', 'verification.json'),
);
await mkdir(path.dirname(output), {recursive: true});
await writeFile(
  output,
  JSON.stringify(
    {
      version: 1,
      verifiedAt: new Date().toISOString(),
      head: execFileSync('git', ['rev-parse', 'HEAD'], {cwd: root, encoding: 'utf8'}).trim(),
      sourceHashes: after,
      binaryHashes: await hashes([binary]),
      checks: checks.map(([command, argv]) => [path.basename(command), ...argv]),
      scope:
        'Local source and integration checkpoint; not VM/Rust cutover, device qualification or verified social publication.',
    },
    null,
    2,
  ),
);
console.log(`Checkpoint verified: ${output}`);
