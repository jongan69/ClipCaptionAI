import test from 'node:test';
import assert from 'node:assert/strict';
import {footageName} from '../assets/firevault/media-names.js';
test('readable display names strip import identifiers but retain revisions and shot numbers', () => {
  assert.equal(
    footageName('9e8a68eb-fc1a-4201-a334-2dd73712ad8e-FYNITE-Utah-06-crowd-and-mixer.mp4'),
    'Fynite Utah 06 Crowd And Mixer',
  );
  assert.equal(
    footageName('RoadRunners - Texas State v99 - 4K.mov'),
    'RoadRunners Texas State V99 4K',
  );
  assert.equal(footageName('34ccdd57fe29f5403599-C0041.MP4'), 'Camera clip · C0041');
  assert.equal(
    footageName('7d91577c01812d0a63ae-DJI_20261203180056_0016_D.MP4'),
    'DJI · 2026-12-03 · 18:00:56 · Take 0016',
  );
});
test('unknown camera filenames remain distinguishable and inputs are untouched', () => {
  const filename = 'C0042.MP4';
  footageName(filename);
  assert.equal(filename, 'C0042.MP4');
  assert.notEqual(footageName(filename), footageName('C0041.MP4'));
  assert.equal(footageName('IMG_1023.MOV'), 'Camera clip · IMG 1023');
  assert.equal(footageName(''), 'Untitled footage');
  assert.equal(footageName('2026-12-04_Mason_take-02.mp4'), '2026 12 04 Mason Take 02');
});
