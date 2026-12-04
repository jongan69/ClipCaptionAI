import {createReadStream, createWriteStream} from 'node:fs';
import {
  mkdir,
  readdir,
  realpath,
  stat,
  statfs,
  readFile,
  writeFile,
  rename,
  unlink,
} from 'node:fs/promises';
import {pipeline} from 'node:stream/promises';
import {Transform} from 'node:stream';
import {createHash, randomUUID} from 'node:crypto';
import path from 'node:path';

const excludedFolders = new Set([
  'Backups.backupdb',
  'System Volume Information',
  '$RECYCLE.BIN',
  'Library',
  'node_modules',
  'Personal and Older Files',
  'Admin',
]);
async function videoFiles(root, directory, files) {
  const canonical = await realpath(directory);
  if (canonical !== root && !canonical.startsWith(root + path.sep))
    throw new Error('Footage path escaped its volume.');
  for (const item of await readdir(directory, {withFileTypes: true})) {
    if (item.name.startsWith('.') || item.isSymbolicLink() || excludedFolders.has(item.name))
      continue;
    const file = path.join(directory, item.name);
    if (item.isDirectory()) await videoFiles(root, file, files);
    else if (item.isFile() && /\.(mp4|mov|m4v|webm|mkv)$/i.test(item.name)) files.push(file);
  }
}
async function digest(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}
export async function createCameraImporter({root, directory, catalog, discover, space = statfs}) {
  await catalog.online();
  await mkdir(directory, {recursive: true});
  const ledgerFile = path.join(directory, 'imports.json');
  let ledger = {};
  try {
    ledger = JSON.parse(await readFile(ledgerFile, 'utf8'));
  } catch (error) {
    if (error.code !== 'ENOENT')
      throw new Error('Camera import receipts could not be read.', {cause: error});
  }
  const status = {
    phase: 'waiting',
    device: null,
    file: null,
    percent: null,
    completed: 0,
    total: 0,
    error: null,
    message: null,
  };
  let active = false;
  const scans = new Map();
  async function save() {
    await catalog.online();
    await writeFile(ledgerFile + '.tmp', JSON.stringify(ledger));
    await rename(ledgerFile + '.tmp', ledgerFile);
  }
  async function reusableCopy(sha256, bytes) {
    const duplicate = Object.values(ledger).find(
      (receipt) => receipt.sha256 === sha256 && receipt.bytes === bytes,
    );
    if (!duplicate) return null;
    const file = path.join(directory, duplicate.filename);
    const info = await stat(file).catch(() => null);
    return info?.size === bytes && (await digest(file)) === sha256 ? file : null;
  }
  async function copy(spec, file, volumeRoot) {
    await catalog.online();
    if (!(await realpath(file)).startsWith(volumeRoot + path.sep))
      throw new Error('Footage path escaped its volume.');
    const before = await stat(file),
      relative = path.relative(volumeRoot, file);
    const key = createHash('sha256')
      .update(`${spec.uuid}/${relative}/${before.size}/${before.mtimeMs}`)
      .digest('hex');
    const previous = ledger[key];
    if (previous) {
      const saved = await stat(path.join(directory, previous.filename)).catch(() => null);
      if (saved?.size === before.size && saved.mtimeMs === previous.modified) return;
    }
    const free = await space(directory);
    if (free.bavail * free.bsize < before.size + 10 * 1024 ** 3)
      throw Object.assign(new Error('Import paused: keep at least 10 GiB free on the archive.'), {
        code: 'STORAGE_PAUSED',
      });
    const name = `${key.slice(0, 20)}-${path.basename(file)}`;
    const output = path.join(directory, name),
      partial = output + '.' + randomUUID() + '.part';
    status.phase = 'copying';
    status.file = path.basename(file);
    status.percent = 0;
    const hash = createHash('sha256');
    let bytes = 0;
    try {
      const progress = new Transform({
        transform(chunk, encoding, done) {
          hash.update(chunk);
          bytes += chunk.length;
          status.percent = Math.min(99, Math.floor((bytes / Math.max(before.size, 1)) * 100));
          done(null, chunk);
        },
      });
      await pipeline(createReadStream(file), progress, createWriteStream(partial, {flags: 'wx'}));
      const after = await stat(file);
      if (
        bytes !== before.size ||
        before.size !== after.size ||
        before.mtimeMs !== after.mtimeMs ||
        before.dev !== after.dev ||
        before.ino !== after.ino
      )
        throw new Error('Camera file changed during transfer. Reconnect after recording finishes.');
      await catalog.online();
      status.phase = 'verifying';
      const sha256 = hash.digest('hex');
      if ((await digest(partial)) !== sha256)
        throw new Error('Copy checksum mismatch; original is unchanged.');
      const duplicatePath = await reusableCopy(sha256, bytes);
      const reusable = Boolean(duplicatePath);
      // A verified receipt owns this destination; a new import never overwrites another file.
      if (reusable) await unlink(partial);
      else if (await stat(output).catch(() => null)) {
        if ((await digest(output)) !== sha256)
          throw new Error(
            'An existing import differs; preserved it and the camera original for review.',
          );
        await unlink(partial);
      } else await rename(partial, output);
      const destination = reusable ? duplicatePath : output;
      const saved = await stat(destination);
      ledger[key] = {
        filename: path.basename(destination),
        source: relative,
        volume: spec.uuid,
        bytes,
        modified: saved.mtimeMs,
        sha256,
        importedAt: new Date().toISOString(),
      };
      await save();
      await catalog.addFile(path.relative(root, destination), {ingestedAt: ledger[key].importedAt});
      await catalog.save?.();
      status.percent = 100;
    } catch (error) {
      await unlink(partial).catch((problem) => {
        if (problem.code !== 'ENOENT')
          console.error('Camera partial cleanup failed:', problem.code);
      });
      throw error;
    }
  }
  async function refresh() {
    if (active) return;
    active = true;
    try {
      await catalog.online();
      const devices = await discover();
      const archiveRoot = await realpath(root);
      for (const uuid of scans.keys())
        if (!devices.some((spec) => spec.uuid === uuid)) scans.delete(uuid);
      let found = false;
      status.completed = 0;
      status.total = 0;
      status.percent = null;
      status.device = null;
      status.message = devices.some((spec) => spec.label === 'PMHOME')
        ? 'Sony is connected, but only PMHOME is visible. Select USB Mass Storage (MSC) or use an SD-card reader.'
        : null;
      for (const spec of devices) {
        if (spec.label === 'PMHOME' || spec.label === 'Time Machine') continue;
        const volumeRoot = await realpath(spec.root);
        if (volumeRoot === archiveRoot || volumeRoot.startsWith(archiveRoot + path.sep)) continue;
        let scan = scans.get(spec.uuid);
        if (!scan || scan.root !== volumeRoot || Date.now() - scan.at > 15 * 60 * 1000) {
          const files = [];
          await videoFiles(volumeRoot, volumeRoot, files);
          scan = {root: volumeRoot, files: files.sort(), at: Date.now()};
          scans.set(spec.uuid, scan);
        }
        const {files} = scan;
        if (!files.length) continue;
        found = true;
        status.device = spec.label;
        status.error = null;
        status.total += files.length;
        status.message = null;
        for (const file of files) {
          await copy(spec, file, volumeRoot);
          status.completed++;
        }
      }
      status.phase = found ? 'ready' : 'waiting';
      status.file = null;
      status.error = null;
    } catch (error) {
      status.phase = error.code === 'STORAGE_PAUSED' ? 'paused' : 'error';
      status.error = error.message;
    } finally {
      active = false;
    }
  }
  return {status, refresh};
}
