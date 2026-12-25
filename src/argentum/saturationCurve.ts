/**
 * Muted colours and Vivid colours, the two sliders of the Colour range group under Vibrance in
 * Basic. Ours.
 *
 * Both are darktable's saturation curve (src/iop/satcurvergb.c, release-5.8.0), which changes a
 * colour's saturation by how saturated it already is: Muted colours is the curve's dull end,
 * Vivid colours its saturated end, each -100 to 100, and a colour in between moves by a share
 * of both. Vivid colours down brings strong colours back without touching the rest of the
 * photo; Muted colours up lifts dull ones without pushing strong ones to the edge.
 *
 * The edit holds them as `mutedSaturation` and `vividSaturation`; the engine's tool
 * (`dt_saturation_curve`, src-tauri/engine) reads them through mods/engine_adapter.rs.
 * The photo's only: a mask has none. In B&W they leave the render with Vibrance and
 * Saturation (mods/black_white.rs).
 */

export const MUTED_SATURATION = 'mutedSaturation';
export const VIVID_SATURATION = 'vividSaturation';

/**
 * The group that holds them in Basic ("Colour range"), folded until opened: its id among the Edit
 * panel's groups, kept with theirs (`adjustmentLayout.collapsedTools`, AdjustmentSubSection.tsx).
 */
export const SATURATION_CURVE_GROUP = 'colourRange';

/** In the order the panel shows them. */
export const SATURATION_CURVE_KEYS = [MUTED_SATURATION, VIVID_SATURATION] as const;

export type SaturationCurveKey = (typeof SATURATION_CURVE_KEYS)[number];
