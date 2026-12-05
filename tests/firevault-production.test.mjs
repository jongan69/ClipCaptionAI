import {contentRelease} from '../scripts/lib-firevault-release.mjs';
import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, mkdir, writeFile, readFile, rm, stat} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {
  createProductionBridge,
  supportsSourceAttribution,
} from '../scripts/lib-firevault-production.mjs';

async function fixture(t) {
  const root = await mkdtemp(path.join(os.tmpdir(), 'firevault-production-'));
  t.after(() => rm(root, {recursive: true, force: true}));
  const directory = path.join(root, 'FireVault/Imports');
  await mkdir(directory, {recursive: true});
  const file = path.join(directory, 'camera.mp4');
  await writeFile(file, 'original footage');
  const info = await stat(file),
    sha256 = createHash('sha256').update('original footage').digest('hex');
  const rows = [
    {
      id: 'asset',
      relative: 'FireVault/Imports/camera.mp4',
      bytes: info.size,
      modified: info.mtimeMs,
    },
  ];
  const state = {
    received: 0,
    ids: [],
    completed: 0,
    verified: false,
    freeBytes: 100 * 1024 ** 3,
    fail: false,
    account: 'clipmagnet69',
    enabled: true,
    at: null,
    verificationHash: sha256,
  };
  const fetcher = async (url, options) => {
    const route = new URL(url).pathname;
    const body =
      options.body && !(options.body instanceof Buffer) ? JSON.parse(options.body) : options.body;
    let result = {ok: true};
    if (route === '/api/autopilot') {
      result.settings = {enabled: state.enabled};
      result.runtime = {
        at: state.at ?? new Date().toISOString(),
        freeBytes: state.freeBytes,
        stats: {processing: 0},
      };
    } else if (route === '/api/clips' && options.method === 'GET')
      result = {
        ...result,
        autoPostAccount: state.account,
        integration: {release: contentRelease},
        clips: state.verified
          ? [
              {
                id: state.ids[0],
                librarySource: true,
                sourceVerification: {sha256: state.verificationHash, bytes: info.size},
              },
            ]
          : [],
      };
    else if (route === '/api/clips') {
      state.ids.push(body.uploadId);
      result = {...result, received: state.received, chunkBytes: 8};
    } else if (route.endsWith('/chunk')) {
      state.received += body.length;
      if (state.fail) {
        state.fail = false;
        throw new Error('Lost response');
      }
      result.received = state.received;
    } else if (route.endsWith('/complete')) state.completed++;
    else throw new Error('Unexpected route');
    return {ok: true, json: async () => result};
  };
  const options = {
    origin: 'https://vm.example.test',
    expectedPostAccount: 'clipmagnet69',
    selectedAssetIds: ['asset'],
    root,
    stateFile: path.join(root, 'jobs.json'),
    fetcher,
    catalog: {online: async () => {}, all: () => rows, resolve: async () => ({file})},
  };
  return {options, state, rows, file, sha256};
}

test('VM uploads resume after a lost response and restart with one durable ID, then verify', async (t) => {
  const f = await fixture(t);
  f.state.fail = true;
  let bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.equal(bridge.status.phase, 'error');
  bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.equal(bridge.status.phase, 'verifying');
  assert.equal(new Set(f.state.ids).size, 1);
  assert.equal(f.state.completed, 1);
  f.state.verified = true;
  await bridge.tick();
  assert.equal(bridge.status.verified, 1);
  assert.equal(f.state.completed, 1);
  assert.equal(await readFile(f.file, 'utf8'), 'original footage');
});

test('VM capacity guard admits no upload and resumes after free space returns', async (t) => {
  const f = await fixture(t);
  f.state.freeBytes = 16 * 1024 ** 3;
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.equal(bridge.status.phase, 'paused');
  assert.equal(f.state.ids.length, 0);
  f.state.freeBytes = 100 * 1024 ** 3;
  await bridge.tick();
  assert.equal(f.state.ids.length, 1);
});

test('automatic intake stops if the publication account changes', async (t) => {
  const f = await fixture(t);
  f.state.account = 'different-account';
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.match(bridge.status.error, /account changed/);
  assert.equal(f.state.ids.length, 0);
});

test('identical archived footage is submitted once even with multiple catalog entries', async (t) => {
  const f = await fixture(t);
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  f.state.verified = true;
  f.rows.push({...f.rows[0], id: 'duplicate'});
  await bridge.tick();
  await bridge.tick();
  assert.equal(f.state.ids.length, 1);
  assert.equal(bridge.status.pending, 0);
});

test('checksum disagreement fails closed and never marks the VM source verified', async (t) => {
  const f = await fixture(t),
    bridge = await createProductionBridge(f.options);
  await bridge.tick();
  f.state.verified = true;
  f.state.verificationHash = '0'.repeat(64);
  await bridge.tick();
  assert.equal(bridge.status.phase, 'error');
  assert.match(bridge.status.error, /does not match/);
  assert.equal(bridge.status.verified, 0);
});

test('disabled automation and stale storage measurements admit no transfer', async (t) => {
  const f = await fixture(t),
    bridge = await createProductionBridge(f.options);
  f.state.enabled = false;
  await bridge.tick();
  assert.equal(bridge.status.phase, 'paused');
  f.state.enabled = true;
  f.state.at = 'invalid';
  await bridge.tick();
  assert.equal(bridge.status.phase, 'error');
  f.state.at = '2020-01-01T00:00:00Z';
  await bridge.tick();
  assert.equal(bridge.status.phase, 'error');
  assert.equal(f.state.ids.length, 0);
});

test('a matching verified VM source is reused without another upload', async (t) => {
  const f = await fixture(t);
  f.state.ids.push('existing-source');
  f.state.verified = true;
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  await bridge.tick();
  assert.equal(f.state.ids.length, 1);
  assert.equal(f.state.completed, 0);
  assert.equal(bridge.status.verified, 1);
});

test('source-attributed transfers wait for the VM provenance contract before creating an upload', async (t) => {
  const f = await fixture(t);
  const {recordSource} = await import('../scripts/lib-firevault-provenance.mjs');
  await recordSource(
    path.dirname(f.file),
    {asset: {id: 'asset'}, sha256: f.sha256},
    'https://twitch.tv/mason',
  );
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.equal(bridge.status.phase, 'paused');
  assert.match(bridge.status.error, /source-attribution update/);
  assert.equal(f.state.ids.length, 0);
});

test('background uploads fail closed while network is busy and exclude VM mirrors', async (t) => {
  const f = await fixture(t);
  const held = await createProductionBridge({
    ...f.options,
    beforeTransfer: async () => {
      throw new Error('Network busy');
    },
  });
  await held.tick();
  assert.match(held.status.error, /busy/);
  assert.equal(f.state.ids.length, 0);
  f.rows[0].name =
    '18db2dc2-c2dc-4b17-a162-a8c4c46f02a6-vm-18db2dc2-c2dc-4b17-a162-a8c4c46f02a6.mp4';
  f.rows[0].relative = 'FireVault/Uploads/' + f.rows[0].name;
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.equal(f.state.ids.length, 0);
  assert.equal(bridge.status.pending, 0);
});

test('configured destination pin supports another account and still holds unexpected changes', async (t) => {
  const f = await fixture(t);
  f.options.expectedPostAccount = 'another_team';
  f.state.account = 'another_team';
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.equal(f.state.ids.length, 1);
});

test('unselected originals stay local even when VM capacity and transfer permit allow work', async (t) => {
  const f = await fixture(t);
  const bridge = await createProductionBridge({...f.options, selectedAssetIds: []});
  await bridge.tick();
  assert.equal(f.state.ids.length, 0);
  assert.equal(bridge.status.selectionMode, 'explicit-assets-only');
});

test('explicit incompatible capabilities never fall back to legacy row inference', () => {
  const supported = {
    contract: 'clipcaptionai.content-system',
    version: 1,
    sourceLibrary: 1,
    sourceAttribution: true,
    rawSourcePublishing: false,
  };
  assert.equal(supportsSourceAttribution(supported, []), true);
  assert.equal(supportsSourceAttribution({...supported, version: 2}, [{sourceUrl: null}]), false);
  assert.equal(supportsSourceAttribution(undefined, [{sourceUrl: null}]), true);
  assert.equal(supportsSourceAttribution(undefined, []), false);
});

test('missing peer release holds source admission without uploading', async (t) => {
  const f = await fixture(t);
  const original = f.options.fetcher;
  f.options.fetcher = async (...args) => {
    const response = await original(...args);
    const data = await response.json();
    delete data.integration;
    return {ok: true, json: async () => data};
  };
  const bridge = await createProductionBridge(f.options);
  await bridge.tick();
  assert.equal(bridge.status.phase, 'paused');
  assert.equal(bridge.status.release.compatible, false);
  assert.deepEqual(f.state.ids, []);
});
