import {readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import path from 'node:path';
const run = promisify(execFile);
const args = process.argv.slice(2);
if (args.includes('--help')) {
  console.log(
    'Usage: node tools/verify-content-release.mjs <local-repo> <cloud-repo> [--candidate] [--live <firevault-origin> <cloud-origin>]\nDefault verifies clean checkouts at the same immutable content/<release> tag. --candidate checks source compatibility only and never reports releaseReady. --live additionally checks the running endpoints without mutation.',
  );
  process.exit(0);
}
async function git(root, ...argv) {
  return (await run('git', ['-C', root, ...argv])).stdout.trim();
}
async function inspect(root, candidate) {
  const bytes = await readFile(path.join(root, 'contracts/content-system-v1.json'));
  const contract = JSON.parse(bytes);
  if (!/^\d{4}\.\d{2}\.\d{2}\.\d+$/.test(contract.release))
    throw new Error('Invalid content release');
  const release = {
    id: contract.release,
    contract: contract.id,
    protocol: contract.version,
    sha256: createHash('sha256').update(bytes).digest('hex'),
  };
  const head = await git(root, 'rev-parse', 'HEAD');
  const dirty = Boolean(await git(root, 'status', '--porcelain'));
  const tag = 'content/' + release.id;
  let tagHead = null;
  try {
    tagHead = await git(root, 'rev-parse', '--verify', `refs/tags/${tag}^{commit}`);
  } catch {
    /* An untagged candidate is explicitly not a release. */
  }
  if (!candidate && (dirty || tagHead !== head))
    throw new Error(`Checkout must be clean at immutable tag ${tag}: ${root}`);
  return {release, head, tag, tagHead, dirty};
}
async function live(origin, route) {
  const url = new URL(origin);
  if (
    !['http:', 'https:'].includes(url.protocol) ||
    url.username ||
    url.password ||
    url.search ||
    url.hash ||
    url.pathname !== '/'
  )
    throw new Error('Use a plain service origin without credentials, path, query or fragment.');
  const response = await fetch(new URL(route, url), {
    redirect: 'error',
    signal: AbortSignal.timeout(20000),
  });
  if (!response.ok) throw new Error(`Release readback failed: HTTP ${response.status}`);
  const data = await response.json();
  if (data.ok !== true) throw new Error('Service did not acknowledge release readback.');
  return route === '/api/status' ? data.release : data.integration?.release;
}
try {
  if (args.length < 2 || args[0].startsWith('--') || args[1].startsWith('--'))
    throw new Error('Two checkout paths are required; use --help.');
  const candidate = args.includes('--candidate');
  const flags = args.slice(2).filter((value) => value !== '--candidate');
  if (flags.length && (flags.length !== 3 || flags[0] !== '--live'))
    throw new Error('Invalid options; use --help.');
  const local = await inspect(path.resolve(args[0]), candidate);
  const cloud = await inspect(path.resolve(args[1]), candidate);
  const same = (a, b) =>
    a?.id === b?.id &&
    a?.contract === b?.contract &&
    a?.protocol === b?.protocol &&
    a?.sha256 === b?.sha256;
  if (!same(local.release, cloud.release))
    throw new Error('Repository release identities or contract digests differ.');
  let liveVerified = false;
  if (flags.length) {
    const mac = await live(flags[1], '/api/status');
    const vm = await live(flags[2], '/api/clips');
    if (!same(mac, local.release) || !same(vm, cloud.release))
      throw new Error('Running hosts do not match the qualified source release.');
    liveVerified = true;
  }
  console.log(JSON.stringify({ok: true, releaseReady: !candidate, liveVerified, local, cloud}));
} catch (error) {
  console.error(JSON.stringify({ok: false, releaseReady: false, error: error.message}));
  process.exitCode = 1;
}
