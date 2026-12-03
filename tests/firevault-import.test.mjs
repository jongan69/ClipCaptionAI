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
