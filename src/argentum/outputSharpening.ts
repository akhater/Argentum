/**
 * The export's "Sharpen for" choice, as pure functions. Ours.
 *
 * The choices are the Rust type's own (`SharpenMedia`, `SharpenAmount` in
 * ag.generated.ts, written from mods/rm_output_sharpening.rs), so a variant
 * renamed there stops this compiling instead of silently drifting. `Custom`
 * is not offered: the panel has no sliders for it.
 */

import type { OutputSharpening, SharpenAmount, SharpenMedia } from './ag.generated';

/** What the panel holds: the Rust side fills in whatever is missing from its own defaults. */
export type SharpenSetting = Partial<OutputSharpening>;

/** What the media buttons offer, after "Off", in order. */
export const SHARPEN_MEDIA = ['Screen', 'MattePaper', 'GlossyPaper'] as const satisfies readonly SharpenMedia[];
export const SHARPEN_AMOUNTS = ['Low', 'Standard', 'High'] as const satisfies readonly SharpenAmount[];

export type SharpenMediaChoice = (typeof SHARPEN_MEDIA)[number];

/** Off, as a saved setting: the Rust side fills in the rest from its own defaults. */
export const SHARPEN_OFF: SharpenSetting = { enabled: false };

/** The media button that is lit: null for Off (and for a Custom set elsewhere). */
export function chosenMedia(value: SharpenSetting | null | undefined): SharpenMediaChoice | null {
  if (!value?.enabled) return null;
  return SHARPEN_MEDIA.find((m) => m === value.media) ?? null;
}

export function chosenAmount(value: SharpenSetting | null | undefined): SharpenAmount {
  return value?.amount ?? 'Standard';
}

/** A media button pressed: `null` is Off. Keeps the amount already chosen. */
export function withMedia(value: SharpenSetting | null | undefined, media: SharpenMediaChoice | null): SharpenSetting {
  return media === null ? { ...value, enabled: false } : { ...value, enabled: true, media };
}

export function withAmount(value: SharpenSetting | null | undefined, amount: SharpenAmount): SharpenSetting {
  return { ...value, amount };
}

/** What a saved preset or session holds: one from before this existed is Off. */
export function readSharpening(saved: SharpenSetting | null | undefined): SharpenSetting {
  return saved ?? SHARPEN_OFF;
}

/** Paper follows the Resolution row, so its hint says so. */
export const isPaper = (media: SharpenMediaChoice | null): boolean => media === 'MattePaper' || media === 'GlossyPaper';
