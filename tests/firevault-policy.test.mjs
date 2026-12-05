import test from 'node:test';
import assert from 'node:assert/strict';
import {curateLibrary, excludedDevice, libraryExclusion} from '../scripts/lib-firevault-policy.mjs';
const policy = {
  excludedRoots: ['/Volumes/Storage'],
  archiveFolders: ['T9 Backups'],
  teamTerms: ['mason', 'jace', 'roadrunner', 'jude'],
  excludedTerms: ['ice poseidon', 'adin ross', 'n3on'],
  after: '2026-09-01T00:00:00-04:00',
  excludedRelative: ['FireVault/Imports/old.mp4'],
};
const recent = {
  name: 'C0001.MP4',
  relative: 'Episodes/Utah/Originals/C0001.MP4',
  source: 'local',
  modified: Date.parse('2026-10-01T00:00:00Z'),
};
test('curation preserves originals and explicit archive access', () => {
  const rows = [
    recent,
    {...recent, relative: 'T9 Backups/C0001.MP4'},
    {...recent, relative: 'Episodes/Utah/Project/Proxy.mp4'},
  ];
  assert.deepEqual(curateLibrary(rows, policy).items, [recent]);
  assert.deepEqual(curateLibrary(rows, policy, true).items, rows);
  assert.equal(rows.length, 3);
});
test('old, unidentified and Storage imports stay outside the default content collection', () => {
  assert.equal(
    libraryExclusion({...recent, modified: Date.parse('2026-07-01')}, policy),
    'older-file-date',
  );
  assert.equal(
    libraryExclusion({...recent, relative: 'FireVault/Imports/old.mp4'}, policy),
    'archive-drive-import',
  );
  assert.equal(
    libraryExclusion({...recent, source: 'vm', name: 'unidentified clip'}, policy),
    'outside-team-or-unidentified',
  );
  assert.equal(
    libraryExclusion(
      {...recent, source: 'vm', sourceUrl: 'https://www.tiktok.com/@jacecw.tv.alt/live'},
      policy,
    ),
    null,
  );
  assert.equal(libraryExclusion(recent, null), null);
});
test('Storage is reserved for archives without excluding camera cards', () => {
  assert.equal(excludedDevice({root: '/Volumes/Storage'}, policy), true);
  assert.equal(excludedDevice({root: '/Volumes/POCKET4PSD'}), false);
});

test('embedded dates apply only to the matching file identity', () => {
  const dated = {
    ...policy,
    recordingDates: {
      [recent.relative]: {bytes: 10, modified: recent.modified, recordedAt: '2026-08-15T12:00:00Z'},
    },
  };
  assert.equal(libraryExclusion({...recent, bytes: 10}, dated), 'older-recording-date');
  assert.equal(libraryExclusion({...recent, bytes: 11}, dated), null);
});

test('known unrelated local compilations and deliberate archive exclusions are hidden', () => {
  assert.equal(
    libraryExclusion({...recent, name: 'Ice-Poseidon-compilation.mp4'}, policy),
    'outside-team',
  );
  assert.equal(
    libraryExclusion({...recent, id: 'demo'}, {...policy, excludedIds: ['demo']}),
    'archived-by-owner-policy',
  );
});
