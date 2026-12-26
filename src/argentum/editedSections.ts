/**
 * Whether a section of the Edit panel differs from what this photo starts as,
 * for the dot beside its name.
 *
 * The rule is RAWmakase's: a section's stored settings, and its on/off switch,
 * against the photo's defaults, not against zero. RAWmakase PR 1777,
 * crates/rawmakase-model/src/model/panels.rs `EditSection::is_edited`, commit
 * bff2dd263. The code is ours: the keys are the lists a section's reset, copy
 * and paste already go by (editSections.ts), never a list of their own.
 */

import type { Adjustments } from '../utils/adjustments';
import { sameWhiteBalance, type WhiteBalance } from '../utils/whiteBalance';
import { EDIT_SECTION_KEYS, initialValues, PROFILE_KEYS, PROFILE_SECTION } from './editSections';
import { sameValue } from './history/historyRecord';
import { readSharpen, sharpenDefaults } from './sharpenSettings';

/** What of the photo itself its starting values depend on. */
export interface PhotoStart {
  isRaw: boolean;
  /** The camera's own white balance, when known. */
  asShot?: WhiteBalance;
  /** The profile new photos from this camera open with (My Cameras). */
  cameraProfile?: string | null;
}

/** Keys the app fills in by itself: a curve it fitted, a note of what Auto measured. */
const FILLED_IN_BY_THE_APP = ['rawToneCurve', 'rawToneCurveMode', 'whiteBalanceAuto'];

/** Keys whose start depends on the photo. Any other starts where reset puts it. */
const CHANGED_FOR_THIS_PHOTO: Record<string, (adjustments: Adjustments, photo: PhotoStart) => boolean> = {
  // Kelvin mode may hold the as-shot values themselves; no white balance means as shot too.
  whiteBalance: ({ whiteBalance }, { asShot }) => !!whiteBalance && !(asShot && sameWhiteBalance(whiteBalance, asShot)),
  // The camera's default, or none: a photo edited before the default was set has none.
  cameraProfile: ({ cameraProfile }, photo) => !!cameraProfile && cameraProfile !== photo.cameraProfile,
  // Stored settings only fill over the photo's own sharpening defaults.
  agSharpen: (adjustments, { isRaw }) =>
    !sameValue(readSharpen(adjustments, isRaw), sharpenDefaults(adjustments as { rawToneRendering?: string }, isRaw)),
};

const SECTION_KEYS: Record<string, string[]> = { ...EDIT_SECTION_KEYS, [PROFILE_SECTION]: PROFILE_KEYS };

function isChanged(key: string, adjustments: Adjustments, photo: PhotoStart): boolean {
  const own = CHANGED_FOR_THIS_PHOTO[key];
  if (own) return own(adjustments, photo);
  const now = (adjustments as unknown as Record<string, unknown>)[key];
  // A key the edit does not hold is at its start.
  return now !== undefined && !sameValue(now, (initialValues([key]) as Record<string, unknown>)[key]);
}

export function isSectionEdited(adjustments: Adjustments, section: string, photo: PhotoStart): boolean {
  if (adjustments.sectionVisibility?.[section] === false) return true;
  return (SECTION_KEYS[section] ?? []).some(
    (key) => !FILLED_IN_BY_THE_APP.includes(key) && isChanged(key, adjustments, photo),
  );
}
