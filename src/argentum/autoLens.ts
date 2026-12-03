// RapidRAW 0570602f: src/hooks/useEditorActions.ts `handleAutoLensCorrection` and
// 8da96069: src/utils/adjustments.ts `LENS_CORRECTION_AUTO`.
// Auto lens correction on the photo open in the editor goes through the editor, as one undoable
// step, instead of the backend rewriting its sidecar behind the editor (which could also drop the
// last unsaved change). The lens is found the way the backend's
// `apply_auto_lens_correction_to_paths` finds it (`resolve_lens_params_in_adjustments`).

import { invoke } from '@tauri-apps/api/core';
import type { Adjustments } from '../utils/adjustments';
import { putLensOn } from './lensPick';
import { stillOpen } from './stillOpen';

/** What "auto lens correction" switches on, whether a lens is found or not. */
export const LENS_CORRECTION_AUTO: Partial<Adjustments> = {
  lensCorrectionMode: 'auto',
  lensDistortionEnabled: true,
  lensTcaEnabled: true,
  lensVignetteEnabled: true,
};

/** As the backend leaves a photo whose lens it cannot match: auto, no lens. */
const NO_LENS: Partial<Adjustments> = { lensMaker: null, lensModel: null, lensDistortionParams: null };

/** Applies auto lens correction to the open photo `image` through `setAdjustments`, in one step. */
export async function applyAutoLensToOpenPhoto(
  image: { path: string; exif?: Record<string, string> | null },
  setAdjustments: (update: (prev: Adjustments) => Adjustments) => void,
): Promise<void> {
  const exif = image.exif ?? {};
  const maker = exif.Make;
  const model = exif.LensModel ?? '';
  const cameraModel = exif.Model ?? '';
  let found: [string, string] | null = null;
  if (maker && (model || cameraModel)) {
    try {
      found = await invoke<[string, string] | null>('autodetect_lens', { maker, model, cameraModel, exif });
    } catch (error) {
      console.error('Failed to detect the lens', error);
    }
  }
  if (found) {
    await putLensOn(image.path, exif, found[0], found[1], setAdjustments, LENS_CORRECTION_AUTO);
  } else if (stillOpen(image.path)) {
    setAdjustments((prev) => ({ ...prev, ...LENS_CORRECTION_AUTO, ...NO_LENS }));
  }
}
