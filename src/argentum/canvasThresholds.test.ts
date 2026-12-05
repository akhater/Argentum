import { describe, expect, it } from 'vitest';
import { screenToImagePx, screenToStagePx } from './canvasThresholds';

describe('canvas thresholds', () => {
  it('are the same on screen at every zoom', () => {
    for (const zoom of [0.5, 1, 4, 8]) {
      expect(screenToStagePx(15, zoom) * zoom).toBeCloseTo(15);
      expect(screenToImagePx(10, 0.25, zoom) * 0.25 * zoom).toBeCloseTo(10);
    }
  });

  it('keep a small radial drawn zoomed in', () => {
    // A 6000 px photo fitted at 0.25 and zoomed to 8x: an 8 px radius is 16 px on screen.
    const radius = 8;
    expect(radius < 10).toBe(true); // the old fixed minimum reset it to the default size
    expect(radius < screenToImagePx(10, 0.25, 8)).toBe(false);
  });
});
