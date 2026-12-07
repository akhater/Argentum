/**
 * Which held clipping view each tone slider shows. The one table: a slider
 * gets the view by a line here, and the Basic panel hands it to the slider,
 * which declares it on itself (Slider's `clippingView`). No slider is found by
 * its label: the Parametric Curve's Highlights and Shadows and Negative
 * Conversion's Exposure carry the same words.
 *
 * RAWmakase 3e92b2af (v0.12.0, #1515, MIT): src/app/develop/clipping.rs,
 * `threshold_side` - as in Lightroom, Exposure, Highlights and Whites show
 * the highlights' view, Shadows and Blacks the shadows'.
 *
 * WHAT THE VIEWS JUDGE
 *
 * RAWmakase judges clipping in Melissa RGB (ProPhoto primaries, sRGB curve),
 * as Lightroom does, from a second render of the edit that ends in ProPhoto.
 * Ours judges the picture on screen, in sRGB, as the clipping button does:
 * our display chain clamps to sRGB at the tone stage, so Melissa would need
 * that second render path through the tone curve, Curves, a LUT and grading,
 * not a change to the view. What a film look loses on its way in is already
 * judged in ProPhoto (`ag_look_entry` in modules.wgsl).
 */

import { BasicAdjustment } from '../utils/adjustments';

/** `mods/clipping.rs`: WHITE_POINT and BLACK_POINT (a test holds them equal). */
export const WHITE_POINT = 5;
export const BLACK_POINT = 6;
export type ThresholdView = typeof WHITE_POINT | typeof BLACK_POINT;

/** The Basic tone sliders that hold a view, by their adjustment key. */
export const THRESHOLD_SLIDERS: Readonly<Partial<Record<string, ThresholdView>>> = {
  [BasicAdjustment.Exposure]: WHITE_POINT,
  [BasicAdjustment.Highlights]: WHITE_POINT,
  [BasicAdjustment.Whites]: WHITE_POINT,
  [BasicAdjustment.Shadows]: BLACK_POINT,
  [BasicAdjustment.Blacks]: BLACK_POINT,
};

/** The view the slider for adjustment `key` holds, or undefined for any other. */
export const thresholdViewOf = (key: string): ThresholdView | undefined => THRESHOLD_SLIDERS[key];

/** The attribute a slider declares its view with. */
export const CLIPPING_VIEW_ATTR = 'data-clipping-view';

/** The part of an element this reads: the nearest element around it with an attribute. */
interface Nested {
  closest(selector: string): { getAttribute(name: string): string | null } | null;
}

/** The view declared by the slider around `target`, or null when it is on no such slider. */
export function viewDeclaredAt(target: unknown): ThresholdView | null {
  const el = target as Nested | null;
  if (!el || typeof el.closest !== 'function') return null;
  const declared = Number(el.closest(`[${CLIPPING_VIEW_ATTR}]`)?.getAttribute(CLIPPING_VIEW_ATTR));
  return declared === WHITE_POINT || declared === BLACK_POINT ? declared : null;
}
