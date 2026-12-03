// Crop fixes from RapidRAW 1.7.1-1.7.2: no 1 px shift entering Crop (50bb4067), and a crop as large
// as its ratio allows stays the largest, where it was, when the ratio changes (3e93097a).

import { describe, expect, it } from 'vitest';
import { calculateAreaPreservingCrop, calculateCenteredCrop, percentToPixelCrop } from './cropUtils';

describe('percentToPixelCrop', () => {
  it('gives back every whole-pixel crop it was made from', () => {
    const [W, H] = [6000, 4000];
    const shifted: number[] = [];
    for (let x = 0; x <= 3000; x += 1) {
      const pc = { unit: '%' as const, x: (x / W) * 100, y: (x / H) * 100, width: 50, height: 25 };
      const px = percentToPixelCrop(pc, W, H);
      if (px.x !== x || px.y !== x || px.width !== 3000 || px.height !== 1000) shifted.push(x);
    }
    expect(shifted).toEqual([]);
  });

  it('stays inside the image: a position rounds up, a size rounds down, never to -0', () => {
    const px = percentToPixelCrop({ unit: '%', x: 10.01, y: 0, width: 89.99, height: 100 }, 1000, 500);
    expect(px).toEqual({ unit: 'px', x: 101, y: 0, width: 899, height: 500 });
  });
});

describe('calculateAreaPreservingCrop', () => {
  it('keeps a full-size crop full size, where it was, when the ratio changes', () => {
    const square = { unit: 'px' as const, x: 0, y: 0, width: 4000, height: 4000 };
    // 4:5 keeping the square's area would be taller than the photo; the largest 4:5 stays at the left.
    expect(calculateAreaPreservingCrop(6000, 4000, 0, 0.8, 0, square)).toEqual({
      unit: 'px',
      x: 400,
      y: 0,
      width: 3200,
      height: 4000,
    });
  });

  it('gives a straightened photo the largest crop of the new ratio, not a smaller one of the same area', () => {
    const largestSquare = calculateCenteredCrop(6000, 4000, 0, 1, 5)!;
    const largest32 = calculateCenteredCrop(6000, 4000, 0, 1.5, 5)!;
    const result = calculateAreaPreservingCrop(6000, 4000, 0, 1.5, 5, largestSquare)!;
    // A 3:2 crop of the square's area would fit, and be a third smaller than the largest 3:2.
    expect(largest32.width * largest32.height).toBeGreaterThan(1.3 * largestSquare.width * largestSquare.height);
    expect([result.width, result.height]).toEqual([largest32.width, largest32.height]);
  });

  it('keeps the area of a smaller crop, as before', () => {
    const small = { unit: 'px' as const, x: 1000, y: 1000, width: 1500, height: 1000 };
    const result = calculateAreaPreservingCrop(6000, 4000, 0, 1, 0, small)!;
    expect(result).toEqual({ unit: 'px', x: 1138, y: 888, width: 1225, height: 1225 });
  });
});
