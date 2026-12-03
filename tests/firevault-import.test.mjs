import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, writeFile, readFile, readdir, rm} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {createCatalog} from '../scripts/lib-firevault-catalog.mjs';
import {createCameraImporter} from '../scripts/lib-firevault-import.mjs';

test('Sony camera footage copies, verifies and remains available after unplugging without duplicates', async (t) => {
  const temp = await mkdtemp(path.join(os.tmpdir(), 'firevault-camera-'));
  t.after(() => rm(temp, {recursive: true, force: true}));
  const root = path.join(temp, 'Archive'),
    card = path.join(temp, 'Camera');
  await mkdir(root);
  await mkdir(path.join(card, 'PRIVATE/M4ROOT/CLIP'), {recursive: true});
  const original = path.join(card, 'PRIVATE/M4ROOT/CLIP/C0001.MP4');
  await writeFile(original, 'camera original content');
  const catalog = await createCatalog(root, ['Imports']);
  let connected = true;
  const options = {
    root,
    directory: path.join(root, 'Imports'),
    catalog,
    discover: async () => (connected ? [{root: card, uuid: 'sony-card', label: 'a6700'}] : []),
  };
  const importer = await createCameraImporter(options);
  await importer.refresh();
  assert.equal(importer.status.phase, 'ready');
  assert.equal(importer.status.completed, 1);
  assert.equal(catalog.all().length, 1);
  const asset = await catalog.resolve(catalog.all()[0].id);
  assert.equal(await readFile(asset.file, 'utf8'), await readFile(original, 'utf8'));
  const ledger = JSON.parse(await readFile(path.join(root, 'Imports/imports.json')));
  assert.match(Object.values(ledger)[0].sha256, /^[a-f0-9]{64}$/);
  await importer.refresh();
  const restarted = await createCameraImporter(options);
  await restarted.refresh();
  assert.equal(
    (await readdir(path.join(root, 'Imports'))).filter((f) => f.endsWith('.MP4')).length,
    1,
  );
  connected = false;
  await importer.refresh();
  assert.equal(importer.status.phase, 'waiting');
  assert.equal(await readFile(asset.file, 'utf8'), 'camera original content');
  assert.equal(await readFile(original, 'utf8'), 'camera original content');
});

test('camera import fails visibly when the archive disconnects and never changes source', async (t) => {
  const temp = await mkdtemp(path.join(os.tmpdir(), 'firevault-camera-'));
  t.after(() => rm(temp, {recursive: true, force: true}));
  const card = path.join(temp, 'PRIVATE/M4ROOT/CLIP');
  await mkdir(card, {recursive: true});
  await writeFile(path.join(card, 'C0001.MP4'), 'source');
  let online = true;
  const catalog = {
    online: async () => {
      if (!online) throw new Error('Archive disconnected');
    },
  };
  const importer = await createCameraImporter({
    root: path.join(temp, 'archive'),
    directory: path.join(temp, 'Imports'),
    catalog,
    discover: async () => [{root: temp, uuid: 'camera', label: 'Sony'}],
  });
  online = false;
  await importer.refresh();
  assert.equal(importer.status.phase, 'error');
  assert.match(importer.status.error, /disconnected/);
  assert.equal(await readFile(path.join(card, 'C0001.MP4'), 'utf8'), 'source');
  assert.deepEqual(await readdir(path.join(temp, 'Imports')), []);
});

test('PMHOME alone reports inaccessible card storage and never claims an import', async (t) => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'firevault-pmhome-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const card = path.join(root, 'PMHOME');
  await mkdir(card);
  const importer = await createCameraImporter({
    root,
    directory: path.join(root, 'Imports'),
    catalog: {online: async () => {}},
    discover: async () => [{root: card, uuid: 'license-volume', label: 'PMHOME'}],
  });
  await importer.refresh();
  assert.equal(importer.status.phase, 'waiting');
  assert.equal(importer.status.total, 0);
  assert.equal(importer.status.completed, 0);
  assert.match(importer.status.message, /only PMHOME/);
  assert.deepEqual(await readdir(path.join(root, 'Imports')), []);
});

test('DCIM camera videos are included in verified imports', async (t) => {
  const temp = await mkdtemp(path.join(os.tmpdir(), 'firevault-dcim-'));
  t.after(() => rm(temp, {recursive: true, force: true}));
  const root = path.join(temp, 'Archive'),
    card = path.join(temp, 'Card');
  await mkdir(root);
  await mkdir(path.join(card, 'DCIM/100MEDIA'), {recursive: true});
  await writeFile(path.join(card, 'DCIM/100MEDIA/clip.MP4'), 'dcim original');
  const catalog = await createCatalog(root, ['Imports']);
  const importer = await createCameraImporter({
    root,
    directory: path.join(root, 'Imports'),
    catalog,
    discover: async () => [{root: card, uuid: 'card', label: 'Card'}],
  });
  await importer.refresh();
  assert.equal(importer.status.completed, 1);
  assert.equal(catalog.all().length, 1);
});

test('ordinary drives import nested footage and exclude archive, backup and symlink trees', async (t) => {
  const temp = await mkdtemp(path.join(os.tmpdir(), 'firevault-drive-'));
  t.after(() => rm(temp, {recursive: true, force: true}));
  const root = path.join(temp, 'Archive'),
    card = path.join(temp, 'Drive');
  await mkdir(root);
  for (const folder of ['Edits', 'Backups.backupdb', '.Trash'])
    await mkdir(path.join(card, folder), {recursive: true});
  await writeFile(path.join(card, 'Edits/scene.webm'), 'original scene');
  await writeFile(path.join(card, 'Backups.backupdb/backup.mp4'), 'backup');
  await writeFile(path.join(card, '.Trash/deleted.mp4'), 'trash');
  const {symlink} = await import('node:fs/promises');
  await symlink(root, path.join(card, 'linked-archive'));
  const catalog = await createCatalog(root, ['Imports']);
  const importer = await createCameraImporter({
    root,
    directory: path.join(root, 'Imports'),
    catalog,
    discover: async () => [
      {root, uuid: 'archive', label: 'Archive'},
      {root: card, uuid: 'drive', label: 'Drive'},
    ],
  });
  await importer.refresh();
  assert.equal(importer.status.phase, 'ready');
  assert.equal(importer.status.total, 1);
  assert.equal(catalog.all().length, 1);
  assert.equal(await readFile(path.join(card, 'Edits/scene.webm'), 'utf8'), 'original scene');
});

test('low storage pauses intake without deleting originals and retries after capacity returns', async (t) => {
  const temp = await mkdtemp(path.join(os.tmpdir(), 'firevault-space-'));
  t.after(() => rm(temp, {recursive: true, force: true}));
  const root = path.join(temp, 'Archive'),
    card = path.join(temp, 'Card');
  await mkdir(root);
  await mkdir(card);
  const original = path.join(card, 'scene.mp4');
  await writeFile(original, 'source');
  let available = 10 * 1024 ** 3;
  const catalog = await createCatalog(root, ['Imports']);
  const importer = await createCameraImporter({
    root,
    directory: path.join(root, 'Imports'),
    catalog,
    space: async () => ({bavail: available, bsize: 1}),
    discover: async () => [{root: card, uuid: 'card', label: 'Card'}],
  });
  await importer.refresh();
  assert.equal(importer.status.phase, 'paused');
  assert.match(importer.status.error, /10 GiB/);
  assert.equal(catalog.all().length, 0);
  assert.equal(await readFile(original, 'utf8'), 'source');
  available += 100;
  await importer.refresh();
  assert.equal(importer.status.phase, 'ready');
  assert.equal(catalog.all().length, 1);
});

test('identical footage on two cards shares one verified archive copy with both receipts', async (t) => {
  const temp = await mkdtemp(path.join(os.tmpdir(), 'firevault-dedup-'));
  t.after(() => rm(temp, {recursive: true, force: true}));
  const root = path.join(temp, 'Archive');
  await mkdir(root);
  const devices = [];
  for (const label of ['One', 'Two']) {
    const card = path.join(temp, label);
    await mkdir(card);
    await writeFile(path.join(card, label + '.mp4'), 'same footage');
    devices.push({root: card, uuid: label, label});
  }
  const catalog = await createCatalog(root, ['Imports']);
  const importer = await createCameraImporter({
    root,
    directory: path.join(root, 'Imports'),
    catalog,
    discover: async () => devices,
  });
  await importer.refresh();
  assert.equal(importer.status.completed, 2);
  assert.equal(catalog.all().length, 1);
  const receipts = Object.values(
    JSON.parse(await readFile(path.join(root, 'Imports/imports.json'))),
  );
  assert.equal(receipts.length, 2);
  assert.equal(new Set(receipts.map((r) => r.filename)).size, 1);
  await importer.refresh();
  assert.equal(catalog.all().length, 1);
});
