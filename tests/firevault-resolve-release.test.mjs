import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, writeFile, readFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {
  verifyResolvePackage,
  collectResolvePackage,
} from '../scripts/lib-firevault-resolve-release.mjs';
const hash = (text) => createHash('sha256').update(text).digest('hex');
async function fixture(t) {
  const root = await mkdtemp(path.join(tmpdir(), 'resolve-release-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const source = path.join(root, 'source');
  await mkdir(source);
  const files = {
    'grade.drx': 'test fixture only',
    'grade.png': 'fixture',
    'look.cube': 'fixture lut',
    'README.md': 'test package',
    'manifest.json': JSON.stringify({
      scope: 'fixture',
      exports: [
        {
          drx: 'grade.drx',
          companion: 'grade.png',
          lut: 'look.cube',
          lutSha256: hash('fixture lut'),
        },
      ],
    }),
  };
  for (const [name, content] of Object.entries(files))
    await writeFile(path.join(source, name), content);
  await writeFile(
    path.join(source, 'SHA256SUMS.txt'),
    Object.entries(files)
      .map(([name, content]) => `${hash(content)}  ${name}`)
      .join('\r\n'),
  );
  return {root, source};
}
test('collects exact verified bytes without inventing cross-machine approval or replacing releases', async (t) => {
  const {source, root} = await fixture(t);
  const destination = path.join(root, 'release');
  const receipt = await collectResolvePackage({source, destination});
  assert.equal(receipt.fileCount, 5);
  assert.equal(receipt.crossMachineResolveVerified, false);
  assert.equal(receipt.productionGradesApproved, false);
  assert.equal(await readFile(path.join(destination, 'grade.drx'), 'utf8'), 'test fixture only');
  await assert.rejects(collectResolvePackage({source, destination}), /EEXIST/);
});
test('rejects changed bytes before collection', async (t) => {
  const {source} = await fixture(t);
  await writeFile(path.join(source, 'look.cube'), 'changed');
  await assert.rejects(verifyResolvePackage(source), /Checksum mismatch/);
});
test('rejects path traversal in checksum files', async (t) => {
  const {source} = await fixture(t);
  await writeFile(path.join(source, 'SHA256SUMS.txt'), `${hash('fixture')}  ../private`);
  await assert.rejects(verifyResolvePackage(source), /Unsafe package path/);
});
test('rejects files omitted from checksum inventory', async (t) => {
  const {source} = await fixture(t);
  await writeFile(path.join(source, 'unexpected'), 'extra');
  await assert.rejects(verifyResolvePackage(source), /Unlisted package files/);
});
test('collector help runs without touching package files', async () => {
  const {execFileSync} = await import('node:child_process');
  assert.match(
    execFileSync(process.execPath, ['scripts/firevault-resolve-collect.mjs', '--help'], {
      encoding: 'utf8',
    }),
    /checksummed native Resolve/,
  );
});
test('rejects mismatched declared native companion and LUT dependencies', async (t) => {
  const {source} = await fixture(t);
  const manifestPath = path.join(source, 'manifest.json');
  const manifest = JSON.parse(await readFile(manifestPath, 'utf8'));
  manifest.exports[0].companion = 'absent.png';
  const content = JSON.stringify(manifest);
  await writeFile(manifestPath, content);
  const sumPath = path.join(source, 'SHA256SUMS.txt');
  const sums = await readFile(sumPath, 'utf8');
  await writeFile(
    sumPath,
    sums.replace(/[a-f0-9]{64} {2}manifest\.json/, `${hash(content)}  manifest.json`),
  );
  await assert.rejects(verifyResolvePackage(source), /Missing native grade/);
});
