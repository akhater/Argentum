/**
 * Which held clipping view each tone slider shows. The one table: a slider
 * gets the view by a line here, and nothing else names a slider.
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

/** `mods/clipping.rs`: WHITE_POINT and BLACK_POINT. */
export const WHITE_POINT = 5;
export const BLACK_POINT = 6;
export type ThresholdView = typeof WHITE_POINT | typeof BLACK_POINT;

/** A slider's label as the interface translates it, and the view it holds. */
export interface ThresholdSlider {
  readonly label: string;
  readonly view: ThresholdView;
}

/** The sliders, by their inherited label key: translated, the label is how a slider is found. */
export const THRESHOLD_SLIDERS = [
  { label: 'adjustments.basic.exposure', view: WHITE_POINT },
  { label: 'adjustments.basic.highlights', view: WHITE_POINT },
  { label: 'adjustments.basic.whites', view: WHITE_POINT },
  { label: 'adjustments.basic.shadows', view: BLACK_POINT },
  { label: 'adjustments.basic.blacks', view: BLACK_POINT },
] as const satisfies readonly ThresholdSlider[];

/** The view a slider labelled `label` holds, or null for any other slider. */
export function thresholdViewFor(label: string, sliders: readonly ThresholdSlider[]): ThresholdView | null {
  const trimmed = label.trim();
  return sliders.find((s) => s.label === trimmed)?.view ?? null;
}
