import test from 'node:test';
import assert from 'node:assert/strict';
import {creativeCube, creativeLooks, gradeRgb} from '../scripts/lib-firevault-creative-luts.mjs';
import {validateCube} from '../scripts/lib-firevault-transforms.mjs';
test('creative cubes are complete, deterministic and bounded with monotonic neutrals', () => {
  for (const look of Object.keys(creativeLooks)) {
    const cube = creativeCube(look);
    assert.equal(validateCube(Buffer.from(cube)).size, 33);
    assert.equal(cube, creativeCube(look));
    let previous = -1;
    for (let i = 0; i <= 100; i++) {
      const [r, g, b] = gradeRgb([i / 100, i / 100, i / 100], look);
      assert.ok(Math.abs(r - g) < 1e-12 && Math.abs(g - b) < 1e-12);
      assert.ok(r > previous);
      previous = r;
    }
    for (let r = 0; r <= 8; r++)
      for (let g = 0; g <= 8; g++)
        for (let b = 0; b <= 8; b++)
          assert.ok(gradeRgb([r / 8, g / 8, b / 8], look).every((v) => v >= 0 && v <= 1));
    assert.deepEqual(gradeRgb([0, 0, 0], look), [0, 0, 0]);
    assert.deepEqual(gradeRgb([1, 1, 1], look), [1, 1, 1]);
  }
});
test('invalid looks, domains and cube sizes fail explicitly', () => {
  assert.throws(() => creativeCube('bad'));
  assert.throws(() => creativeCube('natural-daylight', 1));
  for (const value of [
    [-1, 0, 0],
    [NaN, 0, 0],
    [0, 0],
    [2, 0, 0],
  ])
    assert.throws(() => gradeRgb(value, 'natural-daylight'));
  assert.throws(() => gradeRgb([0, 0, 0], 'bad'));
});
