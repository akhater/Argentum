/**
 * The crop a photo opens with when its camera was set to another aspect ratio
 * (1:1, 4:3, 16:9 in the camera's menu). darktable's rule.
 *
 * The RAW holds the whole sensor and a note of the chosen shape
 * (mods/camera_aspect.rs reads it). A RAW with no saved edit opens cropped to
 * that shape, centred, as the camera's JPEG is. It is an ordinary crop: Crop
 * shows it, moves it, and resets it to the whole image. A photo with an edit
 * is never touched (argentum/newPhotoDefaults.ts decides when).
 *
 * From darktable 5.8.0, `src/iop/crop.c` `reload_defaults` @ 04fa46790eb2.
 */

import type { Crop } from 'react-image-crop';
import type { Adjustments } from '../utils/adjustments';
import { calculateCenteredCrop } from '../utils/cropUtils';

/** How much of the image a crop must leave out to be worth making (darktable's 0.995). */
const SAME_SHAPE = 0.995;

// darktable 04fa46790eb2: src/iop/crop.c (reload_defaults)
/**
 * The largest centred crop of `aspect` (width to height, in the sensor's
 * orientation) in an upright image of `width` x `height` px, and the ratio it
 * locks Crop to; `null` when the image is that shape already, because the
 * camera cropped the RAW itself or the value was read as something it is not.
 */
export function cameraAspectCrop(
  width: number,
  height: number,
  aspect: readonly [number, number],
): { crop: Crop; aspectRatio: number } | null {
  const [across, down] = aspect;
  if (!(width > 0 && height > 0 && across > 0 && down > 0)) return null;
  // The image is upright already, so the ratio follows it into portrait.
  const want = width < height ? down / across : across / down;
  const have = width / height;
  if (Math.min(want / have, have / want) > SAME_SHAPE) return null;
  const crop = calculateCenteredCrop(width, height, 0, want);
  return crop && { crop, aspectRatio: want };
}

/** The edit cropped to the camera's aspect ratio, or `null` when it stays as it is: it has a crop, or needs none. */
export function openedCropped(
  adjustments: Adjustments,
  image: { width: number; height: number },
  aspect: readonly [number, number],
): Adjustments | null {
  if (adjustments.crop || adjustments.rotation || adjustments.orientationSteps) return null;
  const cropped = cameraAspectCrop(image.width, image.height, aspect);
  return cropped && { ...adjustments, ...cropped };
}
