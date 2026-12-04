/**
 * The camera looks in the Looks tab: Camera Look and the Fuji-ish film looks.
 * Ours.
 *
 * They are RAW renderings, stored as before in `rawToneRendering`
 * (`cameraLook`, `fujiLook:<name>`), so an edit, a preset, Copy settings and a
 * sidecar render them as they always did; the Looks tab only puts them on and
 * takes them off. Off is DNG Standard, the rendering an edit starts in.
 *
 * A film look that comes with the app (a scene-referred LUT) replaces the
 * rendering whole: the shader looks it up from the scene-linear picture in
 * place of the rendering's tone and colour (`is_scene_lut` in shader.wgsl,
 * mods/film_lut.rs). So a camera look and a film LUT take each other off, as
 * only one of them can show. The user's own LUTs and presets go after the
 * rendering and stack as before. A provider look brings its own rendering
 * (Linear), so a camera look takes it off, as any LUT put on here does
 * (providerLook.ts `providerLookOff`).
 *
 * RAWmakase lists its twenty looks in one Fuji-ish group (its
 * `film_looks::GROUP`); here the black and white ones, Fujifilm's Monochrome,
 * Acros and Sepia simulations, sit apart from the colour ones.
 */

import type { Adjustments } from '../../utils/adjustments';
import { AG_DEFAULT_ADJUSTMENTS, FUJI_LOOK_PREFIX, rawToneRenderingOf } from '../editSections';
import { LUT_OFF } from './filmLookInput';
import { lookOf, providerLookOff } from './providerLook';

type Edit = Partial<Adjustments>;

/** Camera Look's rendering (mods/camera_look.rs `MODE`). */
export const CAMERA_LOOK = 'cameraLook';

/** The rendering a camera look taken off leaves: DNG Standard, where every edit starts. */
export const RENDERING_WITHOUT_LOOK: string = AG_DEFAULT_ADJUSTMENTS.rawToneRendering;

/** Whether a rendering is a camera look: Camera Look or a Fuji-ish film look. */
export const isCameraLook = (rendering: string): boolean =>
  rendering === CAMERA_LOOK || rendering.startsWith(FUJI_LOOK_PREFIX);

/** The rendering of a Fuji-ish look's name. */
export const fujiRendering = (name: string): string => FUJI_LOOK_PREFIX + name;

/** The camera look on an edit, as its rendering, or null. */
export const cameraLookOf = (edit: Edit | null | undefined): string | null => {
  const rendering = rawToneRenderingOf(edit);
  return isCameraLook(rendering) ? rendering : null;
};

/** The name a camera look is shown with: a Fuji-ish look's own, else null for Camera Look. */
export const fujiNameOf = (rendering: string): string | null =>
  rendering.startsWith(FUJI_LOOK_PREFIX) ? rendering.slice(FUJI_LOOK_PREFIX.length) : null;

/** Fujifilm's black and white simulations: Monochrome (+Ye, +R, +G), Acros (the same) and Sepia. */
const BLACK_AND_WHITE = /^(Monochrome|Acros|Sepia)\b/;

/** The Fuji-ish names in RAWmakase's order, split into colour and black and white. */
export function fujiGroups(names: readonly string[]): { colour: string[]; blackAndWhite: string[] } {
  return {
    colour: names.filter((name) => !BLACK_AND_WHITE.test(name)),
    blackAndWhite: names.filter((name) => BLACK_AND_WHITE.test(name)),
  };
}

/** A rendering the renderer fills in from the photo: no fitted curve travels with it. */
const renderingKeys = (rendering: string): Edit => ({
  rawToneRendering: rendering,
  rawToneCurve: null,
  rawToneCurveMode: null,
});

/** Whether an edit's LUT is a film look that comes with the app, which replaces the rendering. */
export const hasFilmLut = (edit: Edit): boolean =>
  !!edit.lutPath && edit.lutIsSceneReferred === true && lookOf(edit) === null;

/**
 * What putting `rendering` on `photo` changes: the rendering, and off with a
 * film LUT or a provider look, which would hide it.
 */
export function cameraLookOnto(photo: Edit, rendering: string): Edit {
  const replaced = hasFilmLut(photo) || lookOf(photo) !== null;
  return {
    ...providerLookOff(photo),
    ...(replaced && LUT_OFF),
    ...renderingKeys(rendering),
  };
}

/** What taking the camera look off changes: back to DNG Standard. */
export const CAMERA_LOOK_OFF: Edit = renderingKeys(RENDERING_WITHOUT_LOOK);

/**
 * What a LUT going onto `photo` changes besides itself: a film LUT takes a
 * camera look off, the one a provider look going off would give back too.
 */
export const lutSwap = (photo: Edit, isFilm: boolean): Edit =>
  isFilm && cameraLookOf({ ...photo, ...providerLookOff(photo) }) !== null ? CAMERA_LOOK_OFF : {};
