import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, writeFile, readFile} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {createIngestion} from '../scripts/lib-firevault-ingestion.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
import {createFireVaultServer} from '../scripts/lib-firevault-http.mjs';
async function fixture(t) {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'fv-ingestion-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const asset = {
    id: 'a'.repeat(32),
    name: 'camera.mp4',
    folder: 'Imports',
    bytes: 42,
    modified: 100,
  };
  const catalog = {all: () => [asset], resolve: async () => ({asset})};
  const options = {stateDirectory: directory, catalog, frameJobs: {list: () => []}};
  const record = {
    assetId: asset.id,
    identity: reviewIdentity(asset),
    revision: 0,
    shoot: 'Utah rave',
    location: 'Utah',
    recordedAt: null,
    participants: ['Jude'],
    cameraProfile: 'unknown',
    evidence: 'Owner supplied shoot roster, not appearances',
  };
  return {directory, asset, catalog, options, record, ingestion: createIngestion(options)};
}
test('ingestion context survives restart, is searchable, and never claims appearances or applied grading', async (t) => {
  const f = await fixture(t);
  assert.equal((await f.ingestion.read()).items[0].progress.color, 'profile-needed');
  await f.ingestion.update({records: [f.record]});
  const restored = createIngestion(f.options),
    result = await restored.read('Jude Utah');
  assert.equal(result.total, 1);
  assert.equal(result.items[0].record.revision, 1);
  assert.match(result.warning, /not confirmed appearances/);
  assert.equal(result.items[0].progress.frames, 'not-indexed');
  await restored.update({records: [{...f.record, revision: 1, cameraProfile: 'rec709'}]});
  assert.equal(
    (await restored.read()).items[0].progress.color,
    'profile-recorded-transform-not-applied',
  );
  assert.equal((await restored.read('', 24)).items.length, 0);
});
test('distinct recording profiles persist without substituting a transform', async (t) => {
  const f = await fixture(t);
  const profiles = [
    'sony-slog3-sgamut3',
    'sony-slog2-sgamut',
    'sony-cine3',
    'sony-scinetone',
    'dji-dlog',
    'dji-dlog2',
  ];
  for (const [revision, cameraProfile] of profiles.entries()) {
    await f.ingestion.update({records: [{...f.record, revision, cameraProfile}]});
    const {items} = await createIngestion(f.options).read();
    assert.equal(items[0].record.cameraProfile, cameraProfile);
    assert.equal(items[0].progress.color, 'profile-recorded-transform-not-applied');
    const html = await readFile(
      new URL('../assets/firevault/ingestion.html', import.meta.url),
      'utf8',
    );
    assert.ok(html.includes(`value="${cameraProfile}"`));
  }
});
test('stale sources and concurrent revisions fail closed without overwriting context', async (t) => {
  const f = await fixture(t);
  await f.ingestion.update({records: [f.record]});
  await assert.rejects(f.ingestion.update({records: [f.record]}), /changed on another device/);
  f.asset.modified++;
  await assert.rejects(
    f.ingestion.update({records: [{...f.record, revision: 1}]}),
    /Source changed/,
  );
  assert.equal((await f.ingestion.read('Jude')).total, 0);
  assert.equal((await f.ingestion.read()).items[0].stale, true);
});
test('invalid metadata, corrupt storage and interrupted locks are visible', async (t) => {
  const f = await fixture(t);
  await assert.rejects(
    f.ingestion.update({records: [{...f.record, cameraProfile: 'automatic-guess'}]}),
    /Unsupported camera profile/,
  );
  await assert.rejects(f.ingestion.update({records: [{...f.record, recordedAt: '2026-12-03'}]}));
  await f.ingestion.update({records: [f.record]});
  const before = await readFile(path.join(f.directory, 'ingestion.json'), 'utf8');
  await writeFile(path.join(f.directory, 'ingestion.lock'), '');
  await assert.rejects(f.ingestion.update({records: [{...f.record, revision: 1}]}), /locked/);
  assert.equal(await readFile(path.join(f.directory, 'ingestion.json'), 'utf8'), before);
  await writeFile(path.join(f.directory, 'ingestion.json'), 'broken');
  await assert.rejects(f.ingestion.read());
});
test('ingestion HTTP requires existing token and origin guard; UI and API are reachable', async (t) => {
  const f = await fixture(t),
    hosts = new Set();
  const server = createFireVaultServer({
    catalog: f.catalog,
    generations: {list: () => []},
    ingestion: f.ingestion,
    hosts,
    uiRoot: path.resolve('assets/firevault'),
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const host = `127.0.0.1:${server.address().port}`,
    base = `http://${host}`;
  hosts.add(host);
  t.after(() => new Promise((resolve) => server.close(resolve)));
  const get = await fetch(base + '/api/ingestion');
  const data = await get.json();
  assert.equal(data.ok, true);
  const options = {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({records: [f.record]}),
  };
  assert.notEqual((await fetch(base + '/api/ingestion', options)).status, 200);
  options.headers['X-FireVault-Token'] = data.token;
  options.headers.Origin = 'https://other.example';
  assert.notEqual((await fetch(base + '/api/ingestion', options)).status, 200);
  delete options.headers.Origin;
  assert.equal((await (await fetch(base + '/api/ingestion', options)).json()).updated, 1);
  assert.match(await (await fetch(base + '/ingestion.html')).text(), /Give footage its context/);
  assert.notEqual((await fetch(base + '/api/ingestion?offset=-1')).status, 200);
  assert.equal((await (await fetch(base + '/api/ingestion?source=Action%206')).json()).total, 0);
  await writeFile(
    path.join(f.directory, 'source-evidence.json'),
    JSON.stringify({
      version: 1,
      assets: {
        [f.asset.id]: {identity: f.record.identity, sourceHint: 'Action 6'},
      },
    }),
  );
  assert.equal((await (await fetch(base + '/api/ingestion?source=Action%206')).json()).total, 1);
});

test('source evidence is searchable separately from owner metadata and stale evidence is excluded', async (t) => {
  const f = await fixture(t);
  const proof = {
    identity: f.record.identity,
    sourceHint: 'Action 6',
    reportedProfile: 'unrecorded',
    signal: 'bt709',
    status: 'needs-profile-review',
  };
  await writeFile(
    path.join(f.directory, 'source-evidence.json'),
    JSON.stringify({version: 1, assets: {[f.asset.id]: proof}}),
  );
  const result = await f.ingestion.read('Action 6');
  assert.equal(result.total, 1);
  assert.equal(result.items[0].record, null);
  assert.equal(result.items[0].sourceEvidence.stale, false);
  assert.equal((await f.ingestion.read('', 0, 'Action 6')).total, 1);
  assert.equal((await f.ingestion.read('', 0, 'iPhone')).total, 0);
  assert.deepEqual(result.sources, ['Action 6']);
  f.asset.modified++;
  assert.equal((await f.ingestion.read('Action 6')).total, 0);
  assert.equal((await f.ingestion.read()).items[0].sourceEvidence.stale, true);
  await writeFile(path.join(f.directory, 'source-evidence.json'), 'broken');
  await assert.rejects(f.ingestion.read());
});
