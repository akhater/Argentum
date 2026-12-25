/**
 * Slider Keys: hold a slider's letter, press the arrows. Ours, after RAWmakase.
 *
 * Shift+K (or Settings > General) turns the mode on; it is off at the first start and remembered
 * after. While it is on, holding a slider's letter (E for Exposure, C for Contrast...) shows the
 * slider and its value over the photo, and the Up and Right arrows, the mouse wheel or a drag up
 * on the photo raise it, Down and Left, the wheel the other way or a drag down lower it. Shift or
 * Alt moves it by a finer step, as on the sliders themselves. Letting go of the letter ends the
 * change as letting go of a slider does: one History step (argentum/historyOnRelease.ts).
 * With a mask selected in Masks, the mask's slider moves.
 *
 * This file is the table and the arithmetic, with no screen or store in it; the keys, the wheel and
 * the drag are read in sliderKeysInput.ts, and the overlay is SliderKeysOverlay.tsx.
 *
 * RAWmakase v0.10.0 a6c85666 (the keys and the wheel), v0.14.0 PR #1609 (drag on the photo:
 * d1a22d0f, 2584529c, a0b28bd3): src/app/develop/panels/slider_keys.rs; the steps are its
 * key_steps (model/params.rs: Lightroom's 1, 5 and 20 for a slider from -100 to 100).
 */

import { BasicAdjustment, ColorAdjustment, DetailsAdjustment } from '../utils/adjustments';
import { MUTED_SATURATION, VIVID_SATURATION, type SaturationCurveKey } from './saturationCurve';
import {
  MAX_TEMPERATURE,
  MAX_TINT,
  MIN_TEMPERATURE,
  RELATIVE_RANGE,
  getRelativeWhiteBalance,
  resolveWhiteBalance,
  withKelvinWhiteBalance,
  withRelativeWhiteBalance,
  type WhiteBalance,
} from '../utils/whiteBalance';

/** A slider the mode can move: a key of the adjustments, or the white balance's Temp or Tint. */
export type SliderTarget =
  | BasicAdjustment.Exposure
  | BasicAdjustment.Contrast
  | BasicAdjustment.Highlights
  | BasicAdjustment.Shadows
  | BasicAdjustment.Whites
  | BasicAdjustment.Blacks
  | DetailsAdjustment.Clarity
  | DetailsAdjustment.Dehaze
  | DetailsAdjustment.Structure
  | ColorAdjustment.Vibrance
  | ColorAdjustment.Saturation
  | SaturationCurveKey
  | 'temperature'
  | 'tint';

/** One step of a slider: finer with Shift or Alt, the usual one without. */
export interface KeySteps {
  fine: number;
  normal: number;
}

/** Lightroom's key steps for a slider from -100 to 100: one and five. */
const PERCENT: KeySteps = { fine: 1, normal: 5 };

export interface SliderKey {
  /** The shortcut's action id in KEYBIND_DEFINITIONS. */
  action: string;
  /** Its default letter, by its place on the keyboard. */
  letter: string;
  target: SliderTarget;
  /** The slider's name, as the panel shows it (in the shortcuts list and over the photo). */
  label: string;
  steps: KeySteps;
  /** The slider runs from -range to range. */
  range: number;
  /** A slider a mask does not have: with a mask selected, the photo's moves. */
  photoOnly?: boolean;
}

/**
 * The fifteen sliders and their letters, the one table of Slider Keys. Where a letter is also
 * a command of the app (D, B, L, A, E, S, X, T), the held letter wins while the mode is on and
 * the command keeps the letter with any modifier, as RAWmakase's does.
 * Structure is RAWmakase's Texture, on X. Muted colours and Vivid colours are ours, on N and J,
 * two letters no command has.
 */
export const SLIDER_KEYS: readonly SliderKey[] = [
  key('exposure', 'E', BasicAdjustment.Exposure, 'Exposure', { fine: 0.02, normal: 0.1 }, 5),
  key('contrast', 'C', BasicAdjustment.Contrast, 'Contrast', PERCENT),
  key('highlights', 'H', BasicAdjustment.Highlights, 'Highlights', PERCENT),
  key('shadows', 'S', BasicAdjustment.Shadows, 'Shadows', PERCENT),
  key('whites', 'W', BasicAdjustment.Whites, 'Whites', PERCENT),
  key('blacks', 'B', BasicAdjustment.Blacks, 'Blacks', PERCENT),
  key('temp', 'T', 'temperature', 'Temp', PERCENT),
  key('tint', 'G', 'tint', 'Tint', PERCENT),
  key('structure', 'X', DetailsAdjustment.Structure, 'Structure', PERCENT),
  key('clarity', 'L', DetailsAdjustment.Clarity, 'Clarity', PERCENT),
  key('dehaze', 'D', DetailsAdjustment.Dehaze, 'Dehaze', PERCENT),
  key('vibrance', 'V', ColorAdjustment.Vibrance, 'Vibrance', PERCENT),
  key('saturation', 'A', ColorAdjustment.Saturation, 'Saturation', PERCENT),
  { ...key('muted_colours', 'N', MUTED_SATURATION, 'Muted colours', PERCENT), photoOnly: true },
  { ...key('vivid_colours', 'J', VIVID_SATURATION, 'Vivid colours', PERCENT), photoOnly: true },
];

function key(
  name: string,
  letter: string,
  target: SliderTarget,
  label: string,
  steps: KeySteps,
  range = RELATIVE_RANGE,
): SliderKey {
  return { action: `slider_key_${name}`, letter, target, label, steps, range };
}

/** The shortcut that turns the mode on and off. */
export const TOGGLE_SLIDER_KEYS = 'toggle_slider_keys';

export const sliderKeyOf = (action: string | undefined): SliderKey | undefined =>
  SLIDER_KEYS.find((k) => k.action === action);

/** What a photo's adjustments and a mask's both are, to the sliders here: values by key, and the white balance. */
export interface Moveable {
  temperature: number;
  tint: number;
  whiteBalance?: WhiteBalance | null;
}

/** What the white balance sliders need to know to move: as in WhiteBalanceControls. */
export interface WhiteBalanceContext {
  /** The photo's as-shot white balance while the sliders show kelvin; undefined for relative sliders. */
  kelvinAsShot?: WhiteBalance;
  /** The as-shot white balance, to read a relative value from a stored one. */
  asShot?: WhiteBalance;
}

/**
 * `value` moved by `delta`, toward the slider's range and never further out: a value past an end
 * (from a preset or a paste) is not pulled in by a move away from it, and is not pushed out.
 * RAWmakase's `nudged` (model/params.rs).
 */
export function nudged(value: number, delta: number, low: number, high: number): number {
  const moved = value + delta;
  if (value > high) return delta < 0 ? Math.max(moved, low) : value;
  if (value < low) return delta > 0 ? Math.min(moved, high) : value;
  return Math.min(high, Math.max(low, moved));
}

/** A float with the noise of repeated steps taken off: a step of 0.1 ten times is 1. */
const tidy = (value: number) => Math.round(value * 10000) / 10000;

const stepOf = (steps: KeySteps, fine: boolean) => (fine ? steps.fine : steps.normal);

/** The slider's value as its panel shows it. */
export function sliderValue(
  slider: SliderKey,
  adjustments: Moveable,
  isMask: boolean,
  wb: WhiteBalanceContext = {},
): number {
  if (slider.target === 'temperature' || slider.target === 'tint') {
    const which = slider.target;
    if (!isMask && wb.kelvinAsShot) return resolveWhiteBalance(wb.kelvinAsShot, adjustments)[which];
    return getRelativeWhiteBalance(isMask ? undefined : wb.asShot, adjustments)[which];
  }
  return (adjustments as unknown as Record<string, number | undefined>)[slider.target] || 0;
}

/**
 * The adjustments with `slider` moved `amount` steps (negative lowers), by the same arithmetic as
 * a drag of the slider on screen: the value alone, or the white balance by its own rules.
 * `amount` may be a fraction, which a drag over the photo gives.
 */
export function movedSlider<T extends Moveable>(
  slider: SliderKey,
  adjustments: T,
  amount: number,
  fine: boolean,
  isMask: boolean,
  wb: WhiteBalanceContext = {},
): T {
  if (!Number.isFinite(amount)) return adjustments;
  const step = stepOf(slider.steps, fine) * amount;

  if (slider.target === 'temperature' || slider.target === 'tint') {
    const which = slider.target;
    const kelvin = !isMask ? wb.kelvinAsShot : undefined;
    if (kelvin) {
      // Kelvin sliders: Temp in kelvin (5 and 50 K), Tint over its own range (1 and 5).
      const now = resolveWhiteBalance(kelvin, adjustments);
      const [low, high] = which === 'temperature' ? [MIN_TEMPERATURE, MAX_TEMPERATURE] : [-MAX_TINT, MAX_TINT];
      const kelvinStep = which === 'temperature' ? (fine ? 5 : 50) * amount : step;
      const next = tidy(nudged(now[which], kelvinStep, low, high));
      return next === now[which] ? adjustments : withKelvinWhiteBalance(adjustments, { ...now, [which]: next });
    }
    const now = getRelativeWhiteBalance(isMask ? undefined : wb.asShot, adjustments);
    const next = tidy(nudged(now[which], step, -RELATIVE_RANGE, RELATIVE_RANGE));
    if (next === now[which]) return adjustments;
    return adjustments.whiteBalance
      ? withRelativeWhiteBalance(adjustments, { ...now, [which]: next })
      : { ...adjustments, [which]: next };
  }

  const now = sliderValue(slider, adjustments, isMask);
  const next = tidy(nudged(now, step, -slider.range, slider.range));
  return next === now ? adjustments : ({ ...adjustments, [slider.target]: next } as T);
}

/** The value as the panel's slider writes it: Exposure to two places, kelvin whole, the rest whole. */
export function valueText(slider: SliderKey, value: number, kelvin: boolean): string {
  if (slider.target === 'temperature' && kelvin) return `${Math.round(value)} K`;
  const text = slider.target === BasicAdjustment.Exposure ? value.toFixed(2) : String(Math.round(value));
  return value > 0 ? `+${text}` : text;
}
