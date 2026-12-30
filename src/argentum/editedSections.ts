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

import { ADJUSTMENT_GROUPS, type Adjustments } from '../utils/adjustments';
import { sameWhiteBalance, type WhiteBalance } from '../utils/whiteBalance';
import { EDIT_SECTION_KEYS, initialValues, PROFILE_KEYS, PROFILE_SECTION, type GeometryPage } from './editSections';
import { sameValue } from './history/historyRecord';
import { isLensShown } from './lensEye';
import { readSharpen, sharpenDefaults } from './sharpenSettings';
import { isBrushPatch } from './removals';

/** What of the photo itself its starting values depend on. */
export interface PhotoStart {
  isRaw: boolean;
  /** The camera's own white balance, when known. */
  asShot?: WhiteBalance;
  /** The profile new photos from this camera open with (My Cameras). */
  cameraProfile?: string | null;
  /** The image's size in pixels: a crop of all of it is no crop. */
  size?: { width: number; height: number };
  /** The crop a new photo opens with when the camera was set to another shape (cameraAspect.ts). */
  cameraCrop?: Adjustments['crop'];
  /** Where the camera's own lens correction starts, when the file carries one (lensBuiltin.ts). */
  cameraCorrectionOn?: boolean;
}

/** Whether two crops show the same frame, to the pixel. */
function sameFrame(a: NonNullable<Adjustments['crop']>, b: { x: number; y: number; width: number; height: number }) {
  return (['x', 'y', 'width', 'height'] as const).every((side) => Math.abs(a[side] - b[side]) < 1);
}

/** Whether a key is not where reset puts it. A key the edit does not hold is at its start. */
function movedFromReset(key: string, adjustments: Adjustments): boolean {
  const now = (adjustments as unknown as Record<string, unknown>)[key];
  return now !== undefined && !sameValue(now, (initialValues([key]) as Record<string, unknown>)[key]);
}

/** Auto lens correction finds and names the lens itself. */
const foundByTheApp = (key: 'lensCorrectionMode' | 'lensMaker' | 'lensModel') => (adjustments: Adjustments) =>
  adjustments.lensCorrectionMode !== 'auto' && movedFromReset(key, adjustments);

/** Keys the app fills in by itself: a curve it fitted, a note of what Auto measured. */
const FILLED_IN_BY_THE_APP = ['rawToneCurve', 'rawToneCurveMode', 'whiteBalanceAuto'];

/** Keys whose start depends on the photo. Any other starts where reset puts it. */
const CHANGED_FOR_THIS_PHOTO: Record<string, (adjustments: Adjustments, photo: PhotoStart) => boolean> = {
  // Kelvin mode may hold the as-shot values themselves; no white balance means as shot too.
  whiteBalance: ({ whiteBalance }, { asShot }) => !!whiteBalance && !(asShot && sameWhiteBalance(whiteBalance, asShot)),
  // The camera's default, or none: a photo edited before the default was set has none.
  cameraProfile: ({ cameraProfile }, photo) => !!cameraProfile && cameraProfile !== photo.cameraProfile,
  // Opening the Crop tool writes the whole image; a new photo may open at the camera's shape.
  crop: ({ crop }, { size, cameraCrop }) =>
    !!crop && !(size && sameFrame(crop, { x: 0, y: 0, ...size })) && !(cameraCrop && sameFrame(crop, cameraCrop)),
  // The lock on the frame's shape: what it does to the photo is in the crop.
  aspectRatio: () => false,
  lensCorrectionMode: foundByTheApp('lensCorrectionMode'),
  lensMaker: foundByTheApp('lensMaker'),
  lensModel: foundByTheApp('lensModel'),
  // Filled in at the photo's own default when it opens; unknown until the file has answered.
  lensBuiltin: (adjustments, { cameraCorrectionOn }) => {
    const on = (adjustments as { lensBuiltin?: boolean }).lensBuiltin;
    return on !== undefined && cameraCorrectionOn !== undefined && on !== cameraCorrectionOn;
  },
  // Stored settings only fill over the photo's own sharpening defaults.
  agSharpen: (adjustments, { isRaw }) =>
    !sameValue(readSharpen(adjustments, isRaw), sharpenDefaults(adjustments as { rawToneRendering?: string }, isRaw)),
};

const SECTION_KEYS: Record<string, string[]> = { ...EDIT_SECTION_KEYS, [PROFILE_SECTION]: PROFILE_KEYS };

function isChanged(key: string, adjustments: Adjustments, photo: PhotoStart): boolean {
  const own = CHANGED_FOR_THIS_PHOTO[key];
  return own ? own(adjustments, photo) : movedFromReset(key, adjustments);
}

export function isSectionEdited(adjustments: Adjustments, section: string, photo: PhotoStart): boolean {
  if (adjustments.sectionVisibility?.[section] === false) return true;
  return (SECTION_KEYS[section] ?? []).some(
    (key) => !FILLED_IN_BY_THE_APP.includes(key) && isChanged(key, adjustments, photo),
  );
}

const LENS_GROUP = 'modals.copyPaste.groups.lensCorrection';
const geometryKeys = (lens: boolean) =>
  ADJUSTMENT_GROUPS.geometry.filter((group) => (group.label === LENS_GROUP) === lens).flatMap((group) => group.keys);

/** Lens settings on the Optics group that copy and paste do not list there. */
const OPTICS_ONLY_KEYS = ['chromaticAberrationRedCyan', 'chromaticAberrationBlueYellow', 'lensBuiltin'];

/** The Geometry tab's groups, by the groups copy and paste list them in. */
const GEOMETRY_KEYS: Record<GeometryPage, string[]> = {
  crop: geometryKeys(false),
  optics: [...geometryKeys(true), ...OPTICS_ONLY_KEYS],
};

export function isGeometryPageEdited(adjustments: Adjustments, page: GeometryPage, photo: PhotoStart): boolean {
  // Optics also has the Lens Correction eye, which counts as a section's does.
  if (page === 'optics' && !isLensShown(adjustments)) return true;
  return GEOMETRY_KEYS[page].some((key) => isChanged(key, adjustments, photo));
}

/** The tabs that hold their own part of the edit. */
export type EditedTab = 'crop' | 'masks' | 'retouch';

export function isTabEdited(adjustments: Adjustments, tab: EditedTab, photo: PhotoStart): boolean {
  if (tab === 'crop') {
    return (['crop', 'optics'] as const).some((page) => isGeometryPageEdited(adjustments, page, photo));
  }
  const patches = adjustments.aiPatches ?? [];
  if (tab === 'retouch') return patches.some(isBrushPatch);
  if (patches.some((patch) => !isBrushPatch(patch))) return true;
  return ADJUSTMENT_GROUPS.masks.some((group) => group.keys.some((key) => isChanged(key, adjustments, photo)));
}
