import test from 'node:test';
import assert from 'node:assert/strict';
import {
  contentRelease,
  peerReleaseStatus,
  requirePeerRelease,
} from '../scripts/lib-firevault-release.mjs';
test('same release and contract accepted; absent, changed and malformed peers held', () => {
  assert.equal(peerReleaseStatus({...contentRelease}).compatible, true);
  assert.doesNotThrow(() => requirePeerRelease(contentRelease));
  for (const peer of [
    undefined,
    null,
    {},
    'invalid',
    {...contentRelease, id: 'old'},
    {...contentRelease, sha256: '0'.repeat(64)},
    {...contentRelease, protocol: 2},
    {...contentRelease, contract: 'other'},
  ]) {
    assert.equal(peerReleaseStatus(peer).compatible, false);
    assert.throws(() => requirePeerRelease(peer), {code: 'release-mismatch'});
  }
  assert.throws(() => {
    contentRelease.id = 'modified';
  }, TypeError);
});

test('VM mirror refuses missing and changed release identities before importing', async () => {
  const {createCloudLibrary} = await import('../scripts/lib-firevault-cloud.mjs');
  let imports = 0;
  let peer;
  const id = '12345678-1234-1234-1234-123456789abc';
  const library = await createCloudLibrary({
    origin: 'https://vm.example.test',
    importer: async () => {
      imports++;
      return {id: 'archived'};
    },
    fetcher: async () =>
      Response.json({
        ok: true,
        integration: {release: peer},
        clips: [{id, name: 'edit.mp4', preview: `/api/clips/${id}/video`}],
      }),
  });
  await assert.rejects(library.importVideo(id, {}), {code: 'release-mismatch'});
  peer = {...contentRelease, sha256: '0'.repeat(64)};
  await assert.rejects(library.importVideo(id, {}), {code: 'release-mismatch'});
  assert.equal(imports, 0);
  peer = contentRelease;
  assert.deepEqual(await library.importVideo(id, {}), {id: 'archived'});
  assert.equal(imports, 1);
});
