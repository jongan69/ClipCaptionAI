import {createFireVaultServer} from '../scripts/lib-firevault-http.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, rm, readFile, writeFile, stat} from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {createQuality} from '../scripts/lib-firevault-quality.mjs';
import {reviewIdentity} from '../scripts/lib-firevault-review.mjs';
const exec = promisify(execFile);
async function fixture(t, transfer = 'bt709') {
  const directory = await mkdtemp(path.join(os.tmpdir(), 'fv-quality-'));
  t.after(() => rm(directory, {recursive: true, force: true}));
  const source = path.join(directory, 'source.mp4');
  await exec('ffmpeg', [
    '-nostdin',
    '-v',
    'error',
    '-f',
    'lavfi',
    '-i',
    'testsrc2=size=320x180:rate=1',
    '-t',
    '3',
    '-c:v',
    'libx264',
    '-threads',
    '1',
    '-x264-params',
    `colorprim=${transfer === 'bt709' ? 'bt709' : 'bt2020'}:transfer=${transfer}:colormatrix=${transfer === 'bt709' ? 'bt709' : 'bt2020nc'}`,
    source,
  ]);
  const info = await stat(source),
    asset = {
      id: 'a'.repeat(32),
      name: 'source.mp4',
      folder: 'Imports',
      bytes: info.size,
      modified: info.mtimeMs,
    };
  const options = {
    stateDirectory: directory,
    directory: path.join(directory, 'previews'),
    catalog: {
      all: () => [asset],
      online: async () => {},
      resolve: async () => ({asset, file: source}),
    },
    load: () => 0,
  };
  await writeFile(path.join(directory, 'quality-policy.json'), JSON.stringify({enabled: true}));
  const quality = await createQuality(options);
  const input = {
    assetId: asset.id,
    identity: reviewIdentity(asset),
    revision: 0,
    correction: {
      brightness: 0,
      contrast: 1,
      saturation: 1,
      gamma: 1,
      inputProfile: 'rec709',
      decision: 'draft',
      notes: '',
    },
  };
  return {directory, source, asset, options, quality, input};
}
test('quality screening produces bounded evidence and survives restart without changing originals', async (t) => {
  const f = await fixture(t),
    before = await readFile(f.source);
  await f.quality.tick();
  const report = await f.quality.read();
  assert.equal(report.counts.analyzed, 1, JSON.stringify(report));
  assert.equal(report.counts.reviewed, 0);
  assert.equal(report.items[0].analysis.report.samples.length, 3);
  assert.match(report.items[0].analysis.report.coverage, /not a whole-clip approval/);
  assert.deepEqual(await readFile(f.source), before);
  const restored = await createQuality(f.options);
  assert.equal((await restored.read()).counts.analyzed, 1);
  await restored.tick();
  assert.equal((await restored.read()).status.phase, 'caught-up');
});
test('corrections create reproducible previews and retain earlier decisions as evidence', async (t) => {
  const f = await fixture(t);
  await f.quality.tick();
  const original = await f.quality.preview({
    assetId: f.input.assetId,
    identity: f.input.identity,
    seconds: 1,
  });
  f.input.correction.saturation = 0;
  const adjusted = await f.quality.preview({...f.input, seconds: 1});
  assert.notEqual(original.url, adjusted.url);
  assert.notDeepEqual(
    await readFile(f.quality.image(path.basename(original.url))),
    await readFile(f.quality.image(path.basename(adjusted.url))),
  );
  assert.equal((await f.quality.preview({...f.input, seconds: 1})).url, adjusted.url);
  await f.quality.review(f.input);
  await assert.rejects(f.quality.review(f.input), /Review changed/);
  await f.quality.review({
    ...f.input,
    revision: 1,
    correction: {
      ...f.input.correction,
      decision: 'accepted',
      notes: 'Compared source and sampled shadows; monochrome intentionally selected',
    },
  });
  const saved = JSON.parse(await readFile(path.join(f.directory, 'quality.json'), 'utf8'));
  assert.equal(saved.history.length, 1);
  assert.equal(saved.reviews[f.asset.id].revision, 2);
  assert.equal((await f.quality.read()).counts.reviewed, 1);
});
test('unverified profiles, stale assets, unsafe controls and busy workers fail visibly', async (t) => {
  const f = await fixture(t);
  await assert.rejects(f.quality.review(f.input), /screening first/);
  await f.quality.tick();
  await assert.rejects(
    f.quality.review({...f.input, correction: {...f.input.correction, inputProfile: 'log'}}),
    /Confirm SDR/,
  );
  await assert.rejects(
    f.quality.review({...f.input, correction: {...f.input.correction, gamma: 99}}),
    /range/,
  );
  await assert.rejects(f.quality.preview({...f.input, seconds: 999}), /within/);
  f.asset.modified++;
  await assert.rejects(f.quality.review(f.input), /Source changed/);
  assert.equal((await f.quality.read()).counts.analyzed, 0);
  const busy = await createQuality({...f.options, busy: () => true});
  await busy.tick();
  assert.match((await busy.read()).status.message, /capacity/);
  await assert.rejects(busy.preview({...f.input, seconds: 1}), /busy/);
});

test('HDR tags block SDR corrections while original screening stays available', async (t) => {
  const f = await fixture(t, 'smpte2084');
  await f.quality.tick();
  const report = await f.quality.read();
  assert.equal(report.counts.analyzed, 1);
  assert.ok(report.items[0].analysis.report.flags.includes('hdr-transform-required'));
  await assert.rejects(f.quality.review(f.input), /HDR needs/);
  await writeFile(path.join(f.directory, 'quality-policy.json'), '{"enabled":false}');
  await f.quality.tick();
  assert.equal((await f.quality.read()).status.phase, 'paused');
});

test('live HTTP preview uses token and origin checks and serves generated JPEG only', async (t) => {
  const f = await fixture(t);
  await f.quality.tick();
  const hosts = new Set();
  const server = createFireVaultServer({
    catalog: f.options.catalog,
    generations: {list: () => []},
    quality: f.quality,
    hosts,
    uiRoot: path.resolve('assets/firevault'),
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const host = `127.0.0.1:${server.address().port}`;
  hosts.add(host);
  const base = `http://${host}`;
  t.after(() => new Promise((resolve) => server.close(resolve)));
  const data = await (await fetch(base + '/api/quality')).json();
  assert.equal(data.counts.analyzed, 1);
  const options = {
    method: 'POST',
    headers: {'Content-Type': 'application/json'},
    body: JSON.stringify({assetId: f.input.assetId, identity: f.input.identity, seconds: 1}),
  };
  assert.notEqual((await fetch(base + '/api/quality/preview', options)).status, 200);
  options.headers['X-FireVault-Token'] = data.token;
  options.headers.Origin = 'https://other.example';
  assert.notEqual((await fetch(base + '/api/quality/preview', options)).status, 200);
  delete options.headers.Origin;
  const preview = await (await fetch(base + '/api/quality/preview', options)).json();
  assert.equal(preview.ok, true);
  const image = await fetch(base + preview.url);
  assert.equal(image.headers.get('content-type'), 'image/jpeg');
  assert.ok((await image.arrayBuffer()).byteLength > 100);
  assert.match(
    await (await fetch(base + '/quality.html')).text(),
    /Make every correction reviewable/,
  );
});

test('camera log evidence blocks SDR correction even when video carries BT.709 tags', async (t) => {
  const f = await fixture(t);
  await f.quality.tick();
  await writeFile(
    path.join(f.directory, 'source-evidence.json'),
    JSON.stringify({
      version: 1,
      assets: {
        [f.asset.id]: {
          identity: f.input.identity,
          profile: 'dji-dlog2',
          reportedProfile: 'dji-dlog2',
        },
      },
    }),
  );
  await assert.rejects(f.quality.review(f.input), /verified normalization/);
  await assert.rejects(f.quality.preview({...f.input, seconds: 1}), /verified normalization/);
  assert.ok(
    (await f.quality.preview({assetId: f.input.assetId, identity: f.input.identity, seconds: 1}))
      .url,
  );
});
