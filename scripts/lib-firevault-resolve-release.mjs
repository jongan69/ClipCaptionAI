import path from 'node:path';
import {createHash} from 'node:crypto';
import {createReadStream} from 'node:fs';
import {mkdir, readFile, lstat, copyFile, writeFile, readdir} from 'node:fs/promises';

async function digest(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

function relativeFile(name) {
  if (
    !name ||
    name.includes('\\') ||
    name.includes(':') ||
    path.isAbsolute(name) ||
    name.split('/').some((part) => !part || part === '.' || part === '..')
  )
    throw new Error(`Unsafe package path: ${name}`);
  return name;
}

async function regularFile(root, name) {
  let file = root;
  for (const part of relativeFile(name).split('/')) {
    file = path.join(file, part);
    if ((await lstat(file)).isSymbolicLink()) throw new Error(`Symlink refused: ${name}`);
  }
  if (!(await lstat(file)).isFile()) throw new Error(`Not a regular file: ${name}`);
  return file;
}

async function inventory(root, prefix = '') {
  const files = [];
  for (const entry of await readdir(path.join(root, prefix), {withFileTypes: true})) {
    const name = prefix + entry.name;
    if (entry.isDirectory()) files.push(...(await inventory(root, name + '/')));
    else files.push(name);
  }
  return files.sort();
}

export async function verifyResolvePackage(directory) {
  const root = path.resolve(directory);
  if ((await lstat(root)).isSymbolicLink()) throw new Error('Package root cannot be a symlink');
  const checksums = await readFile(await regularFile(root, 'SHA256SUMS.txt'), 'utf8');
  const files = new Map();
  for (const line of checksums.trim().split(/\r?\n/)) {
    const match = /^([a-f0-9]{64}) {2}(.+)$/.exec(line);
    if (!match) throw new Error('Invalid checksum record');
    const name = relativeFile(match[2]);
    if (files.has(name) || ['SHA256SUMS.txt', 'HOST-RECEIPT.json'].includes(name))
      throw new Error('Duplicate checksum record');
    const file = await regularFile(root, name);
    if ((await digest(file)) !== match[1]) throw new Error(`Checksum mismatch: ${name}`);
    files.set(name, match[1]);
  }
  const actual = await inventory(root);
  if (JSON.stringify(actual) !== JSON.stringify([...files.keys(), 'SHA256SUMS.txt'].sort()))
    throw new Error('Unlisted package files');
  if (!files.has('manifest.json') || !files.has('README.md'))
    throw new Error('Missing package documentation');
  const manifest = JSON.parse(await readFile(path.join(root, 'manifest.json'), 'utf8'));
  if (!Array.isArray(manifest.exports) || manifest.exports.length === 0)
    throw new Error('Missing native exports');
  for (const item of manifest.exports) {
    if (
      !item.drx?.endsWith('.drx') ||
      !item.companion?.endsWith('.png') ||
      !files.has(item.drx) ||
      !files.has(item.companion) ||
      !files.has(item.lut) ||
      files.get(item.lut) !== item.lutSha256
    )
      throw new Error('Missing native grade, companion or matching LUT dependency');
  }
  return {
    manifest,
    files: Object.fromEntries(files),
    checksumFileSha256: await digest(path.join(root, 'SHA256SUMS.txt')),
  };
}

export async function collectResolvePackage({source, destination}) {
  const verified = await verifyResolvePackage(source);
  // An existing release is never overwritten, even when the source hashes match.
  await mkdir(destination, {recursive: false});
  for (const name of [...Object.keys(verified.files), 'SHA256SUMS.txt']) {
    const target = path.join(destination, name);
    await mkdir(path.dirname(target), {recursive: true});
    await copyFile(await regularFile(source, name), target);
  }
  // Recheck copied bytes before writing a separate host receipt.
  await verifyResolvePackage(destination);
  const receipt = {
    version: 1,
    collectedAt: new Date().toISOString(),
    status: 'received-checksums-verified',
    fileCount: Object.keys(verified.files).length,
    manifestSha256: verified.files['manifest.json'],
    producerQualification: verified.manifest.scope,
    crossMachineResolveVerified: false,
    productionGradesApproved: false,
    files: verified.files,
  };
  await writeFile(
    path.join(destination, 'HOST-RECEIPT.json'),
    JSON.stringify(receipt, null, 2) + '\n',
  );
  return receipt;
}
