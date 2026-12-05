import test from 'node:test';
import assert from 'node:assert/strict';
import {classifySourceEvidence as classify} from '../scripts/lib-firevault-source-profile.mjs';
test('Action 6 BT.709 does not establish a normal recording profile', () => {
  const r = classify({tags: {encoder: 'DJI OsmoAction6'}, video: [{color_transfer: 'bt709'}]});
  assert.equal(r.source, 'Action 6');
  assert.equal(r.profile, 'unverified');
  assert.match(r.handling, /unverified/);
});
test('D-Log2 remains distinct even with BT.709 encoding tags', () => {
  const r = classify({
    tags: {'com.dji.camera.ColorGammaSxS': 'D-Log2'},
    video: [{color_transfer: 'bt709'}],
  });
  assert.equal(r.profile, 'dji-dlog2');
  assert.equal(r.transformApplied, false);
  assert.match(r.handling, /gamma AND gamut/);
});
test('iPhone Dolby Vision and HLG remain HDR and never receive a camera LUT', () => {
  const r = classify({
    tags: {'com.apple.quicktime.model': 'iPhone 16 Pro'},
    video: [
      {
        color_transfer: 'arib-std-b67',
        side_data_list: [{side_data_type: 'DOVI configuration record'}],
      },
    ],
  });
  assert.equal(r.source, 'iPhone');
  assert.equal(r.profile, 'hlg');
  assert.equal(r.dolbyVision, true);
  assert.match(r.handling, /Preserve Dolby Vision/);
});
test('stream hints do not prove original camera identity or recording gamma', () => {
  const r = classify({relative: 'Originals/Kick/live.mp4', video: [{color_transfer: 'bt709'}]});
  assert.equal(r.source, 'unidentified');
  assert.equal(r.sourceHint, 'stream (path hint)');
  assert.equal(r.profile, 'unverified');
  assert.match(r.handling, /encoded SDR stream/);
});
test('sidecars are review evidence and contradictions block correction', () => {
  const evidence = [
    {fields: [{modelName: 'ILCE-7M3'}, {field: 'CaptureGammaEquation', value: 's-log2'}]},
  ];
  const r = classify({evidence});
  assert.equal(r.source, 'Sony a7 III');
  assert.equal(r.reportedProfile, 'sony-slog2');
  assert.equal(r.profile, 'unverified');
  assert.equal(
    classify({evidence, video: [{color_transfer: 'arib-std-b67'}]}).profile,
    'conflicting',
  );
});
test('missing metadata, phone folder hints and probe failures remain explicit', () => {
  assert.equal(classify({}).profile, 'unverified');
  assert.equal(classify({relative: 'Originals/iPhone/IMG.mov'}).sourceHint, 'iPhone (path hint)');
  assert.equal(classify({status: 'error'}).status, 'error');
});

test('profile guard blocks log, HDR, stale evidence and failed probes', async () => {
  const {assertSourceColorCorrection: guard} =
    await import('../scripts/lib-firevault-source-profile.mjs');
  const base = {identity: 'current', profile: 'unverified', reportedProfile: 'unrecorded'};
  assert.doesNotThrow(() => guard(undefined, 'current'));
  assert.doesNotThrow(() => guard({...base, profile: 'rec709'}, 'current'));
  for (const change of [
    {reportedProfile: 'sony-slog3'},
    {profile: 'hlg'},
    {profile: 'pq'},
    {profile: 'conflicting'},
    {dolbyVision: true},
    {status: 'error'},
    {identity: 'old'},
  ])
    assert.throws(() => guard({...base, ...change}, 'current'));
});

test('exports are flagged for already-baked color rather than automatically regraded', () => {
  const r = classify({relative: 'Episode/Exports/final.mp4', video: [{color_transfer: 'bt709'}]});
  assert.equal(r.sourceHint, 'edit/proxy (path hint)');
  assert.equal(r.derivativeHint, true);
  assert.match(r.handling, /already baked in/);
  assert.equal(r.transformApplied, false);
});

test('non-709 stream transfers retain matrix/range evidence and cannot be silently balanced as Rec.709', async () => {
  const {assertSourceColorCorrection: guard} =
    await import('../scripts/lib-firevault-source-profile.mjs');
  const r = classify({
    relative: 'tiktok-mason/source.mkv',
    video: [{color_transfer: 'smpte240m', color_space: 'smpte170m', color_range: 'tv'}],
  });
  assert.match(r.handling, /blindly relabel/);
  assert.match(r.encoding, /matrix=smpte170m/);
  assert.match(r.encoding, /range=tv/);
  assert.throws(() => guard({...r, identity: 'current'}, 'current'), /Non-Rec.709/);
});

test('explicit HDR and camera curves receive distinct non-destructive handling', () => {
  for (const [gamma, profile, message] of [
    ['Cine3', 'sony-cine3', /Do not apply an S-Log LUT/],
    ['S-Cinetone', 'sony-scinetone', /No log conversion/],
    ['Rec.709', 'rec709', /No log conversion/],
    ['D-Log M', 'dji-dlog-m', /exact matching transform/],
    ['S-Log3', 'sony-slog3', /exact matching transform/],
  ]) {
    const r = classify({tags: {'camera.gamma': gamma}});
    assert.equal(r.profile, profile);
    assert.match(r.handling, message);
    assert.equal(r.transformApplied, false);
  }
  assert.match(classify({video: [{color_transfer: 'smpte2084'}]}).handling, /Preserve HDR/);
  assert.match(classify({tags: {'camera.gamma': 'vendor-special'}}).profile, /^unrecognized:/);
  assert.match(
    classify({tags: {'camera.gamma': 'D-Log'}, video: [{color_transfer: 'arib-std-b67'}]}).handling,
    /contradictory/,
  );
});

test('acquisition fields preserve evidence without inferring lens settings or ISO', () => {
  const r = classify({
    tags: {
      'com.dji.camera.LensType': '20mm F2',
      'com.dji.camera.ExposureIndexAsa': '800',
      'com.dji.camera.WhiteBalanceKelvin': '5390',
      'com.dji.camera.WhiteBalanceTintCc': '0',
      ISO: 'N/A',
      FNumber: ' ',
      SerialNumber: 'private',
    },
  });
  assert.equal(r.acquisition.lens.readings[0].value, '20mm F2');
  assert.equal(r.acquisition.focalLength.status, 'not-recorded');
  assert.equal(r.acquisition.aperture.status, 'not-recorded');
  assert.equal(r.acquisition.iso.status, 'not-recorded');
  assert.equal(r.acquisition.exposureIndex.readings[0].value, '800');
  assert.equal(r.acquisition.whiteBalanceTint.readings[0].value, '0');
  assert.equal(JSON.stringify(r.acquisition).includes('private'), false);
});
test('contradictory acquisition readings stay conflicting and missing values explicit', () => {
  const r = classify({tags: {LensModel: 'A', LensType: 'B', FocalLength: '35', ISO: null}});
  assert.equal(r.acquisition.lens.status, 'conflicting');
  assert.equal(r.acquisition.lens.readings.length, 2);
  assert.equal(r.acquisition.focalLength.status, 'recorded');
  assert.equal(r.acquisition.iso.status, 'not-recorded');
  assert.equal(classify({}).acquisition.shutter.status, 'not-recorded');
});
