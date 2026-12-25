// The crop a photo opens with from the aspect ratio set on its camera (argentum/cameraAspect.ts).
import { describe, expect, it } from 'vitest';
import { cameraAspectCrop, openedCropped } from './cameraAspect';
import type { Adjustments } from '../utils/adjustments';

// An EOS R6's image, and the ratios darktable reads from Canon's AspectInfo.
const [W, H] = [5472, 3648];

describe('the crop for the camera’s aspect ratio', () => {
  it('is the largest centred box of that shape', () => {
    expect(cameraAspectCrop(W, H, [1, 1])).toEqual({
      crop: { unit: 'px', x: 912, y: 0, width: 3648, height: 3648 },
      aspectRatio: 1,
    });
    expect(cameraAspectCrop(W, H, [4, 3])).toEqual({
      crop: { unit: 'px', x: 304, y: 0, width: 4864, height: 3648 },
      aspectRatio: 4 / 3,
    });
    expect(cameraAspectCrop(W, H, [16, 9])).toEqual({
      crop: { unit: 'px', x: 0, y: 285, width: 5472, height: 3078 },
      aspectRatio: 16 / 9,
    });
  });

  it('follows a photo shot upright into portrait', () => {
    expect(cameraAspectCrop(H, W, [16, 9])).toEqual({
      crop: { unit: 'px', x: 285, y: 0, width: 3078, height: 5472 },
      aspectRatio: 9 / 16,
    });
    expect(cameraAspectCrop(H, W, [4, 3])).toEqual({
      crop: { unit: 'px', x: 0, y: 304, width: 3648, height: 4864 },
      aspectRatio: 3 / 4,
    });
    expect(cameraAspectCrop(H, W, [1, 1])?.crop).toEqual({ unit: 'px', x: 0, y: 912, width: 3648, height: 3648 });
  });

  it('is none for an image that has the shape already', () => {
    expect(cameraAspectCrop(W, H, [3, 2])).toBeNull();
    expect(cameraAspectCrop(H, W, [3, 2])).toBeNull();
    // A RAW the camera cropped itself, a few pixels off the exact ratio.
    expect(cameraAspectCrop(5472, 3080, [16, 9])).toBeNull();
    expect(cameraAspectCrop(3648, 3648, [1, 1])).toBeNull();
  });

  it('is none for a size or ratio that is not one', () => {
    expect(cameraAspectCrop(0, H, [1, 1])).toBeNull();
    expect(cameraAspectCrop(W, H, [0, 9])).toBeNull();
    expect(cameraAspectCrop(W, H, [16, 0])).toBeNull();
  });
});

describe('the edit a photo opens with', () => {
  const fresh = { exposure: 0, crop: null, aspectRatio: 0, rotation: 0, orientationSteps: 0 } as Adjustments;
  const image = { width: W, height: H };

  it('is cropped to the camera’s ratio, with Crop locked to it', () => {
    expect(openedCropped(fresh, image, [1, 1])).toEqual({
      ...fresh,
      crop: { unit: 'px', x: 912, y: 0, width: 3648, height: 3648 },
      aspectRatio: 1,
    });
  });

  it('stays as it is at the sensor’s own shape', () => {
    expect(openedCropped(fresh, image, [3, 2])).toBeNull();
  });

  it('keeps a crop or a turn it already has', () => {
    const crop = { unit: 'px' as const, x: 10, y: 10, width: 100, height: 100 };
    expect(openedCropped({ ...fresh, crop }, image, [1, 1])).toBeNull();
    expect(openedCropped({ ...fresh, rotation: 2 }, image, [1, 1])).toBeNull();
    expect(openedCropped({ ...fresh, orientationSteps: 1 }, image, [1, 1])).toBeNull();
  });
});
