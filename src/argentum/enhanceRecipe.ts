/**
 * What the Enhance window is asked to do, and how it says so. Ours. The steps
 * run in one order, the backend's (`develop` in mods/super_resolution.rs):
 * Denoise, Reduce shake, Restore, Enlarge. Apple RAW 9's Denoise happens as
 * the RAW is decoded, so it too comes first.
 */

import type { BatchOutcome, DenoiseMethod } from './ag.generated';
import type { AgKey } from './locales';

export interface EnhanceChoice {
  /** Denoise's method when Denoise is on. */
  denoise: DenoiseMethod | null;
  shake: boolean;
  restore: boolean;
  /** 1 when there is no enlargement. */
  scale: number;
}

/** Denoise's slider where each method starts, 0..100: the Denoise dialog's. */
export const DENOISE_START: Record<DenoiseMethod, number> = { ai: 50, bm3d: 15, raw9: 50 };

const DENOISE_RECIPE: Record<DenoiseMethod, AgKey> = {
  ai: 'recipeDenoiseAi',
  bm3d: 'recipeDenoiseClassic',
  raw9: 'recipeDenoiseRaw9',
};

/**
 * How the window starts. Denoise is ticked when Denoise… opened it, and
 * always in AI-Free mode, where it is the one step that needs no AI. Its
 * method is the AI for a RAW and BM3D otherwise, as the Denoise dialog chose;
 * BM3D in AI-Free mode. With a same-size step ticked there is no enlargement.
 */
export function startChoice(denoiseTicked: boolean, aiFree: boolean, raw: boolean) {
  const method: DenoiseMethod = raw && !aiFree ? 'ai' : 'bm3d';
  const denoise = denoiseTicked || aiFree;
  return { denoise, method, level: DENOISE_START[method], scale: denoise ? 1 : 2 };
}

/** Denoise, Reduce shake or Restore: something that saves at the photo's own size. */
export const sameSizeChosen = (c: EnhanceChoice) => c.denoise !== null || c.shake || c.restore;

export const nothingChosen = (c: EnhanceChoice) => !sameSizeChosen(c) && c.scale === 1;

/** The steps chosen, in the order they run, as `recipe` or `result` words. */
function steps(c: EnhanceChoice, say: (key: AgKey) => string, as: 'recipe' | 'result'): string[] {
  const out: string[] = [];
  if (c.denoise) {
    if (as === 'result') out.push(say('denoiseResult'));
    else out.push(say(DENOISE_RECIPE[c.denoise]));
  }
  if (c.shake) out.push(say(as === 'recipe' ? 'recipeShake' : 'shakeResult'));
  if (c.restore) out.push(say(as === 'recipe' ? 'recipeRestore' : 'restoreResult'));
  if (c.scale > 1) {
    out.push(say(as === 'recipe' ? 'recipeEnlarge' : 'enlargeResult').replace('{scale}', String(c.scale)));
  }
  return out;
}

/** "Denoise (AI), then Restore, then Enlarge 2×": what Enhance will do. */
export const recipeOf = (c: EnhanceChoice, say: (key: AgKey) => string) =>
  steps(c, say, 'recipe').join(say('recipeThen'));

/** "Denoised, Restored, 2×": the result's label beside the original. */
export const resultOf = (c: EnhanceChoice, say: (key: AgKey) => string) => steps(c, say, 'result').join(', ');

/**
 * The scale after a same-size step is ticked or unticked, `others` being
 * whether another is still ticked. Ticked on its own it saves at the photo's
 * size; with none left, enlarging is what the window did before, except in
 * AI-Free mode, where Enlarge is not offered and the window stays at 1.
 */
export function sameSizeTicked(scale: number, on: boolean, others: boolean, aiFree: boolean) {
  if (on && !others) return 1;
  if (!on && !others && scale === 1 && !aiFree) return 2;
  return scale;
}

/** The scale after Restore is ticked (its usual job is on its own, at the photo's size) or unticked. */
export const restoreToggled = (scale: number, on: boolean, others: boolean, aiFree: boolean) =>
  on ? 1 : sameSizeTicked(scale, false, others, aiFree);

/**
 * Restore on its own keeps its result and re-blends it for a new Mask; with
 * Denoise or Reduce shake before it or an enlargement after it, a new Mask
 * needs a new Enhance.
 */
export const maskNeedsNewEnhance = (scale: number, shake: boolean, denoise: boolean) => scale !== 1 || shake || denoise;

/**
 * What to tell after a batch when some photos failed: how many were saved and
 * which were not, with why. Null when every photo was saved.
 */
export function batchProblem(outcomes: BatchOutcome[], say: (key: AgKey) => string) {
  const failed = outcomes.filter((o) => o.error !== null);
  if (failed.length === 0) return null;
  const name = (path: string) => path.split(/[\\/]/).pop() ?? path;
  return say('superResolutionBatchPartial')
    .replace('{saved}', String(outcomes.length - failed.length))
    .replace('{total}', String(outcomes.length))
    .replace('{failed}', failed.map((o) => `${name(o.path)} (${o.error})`).join('; '));
}

/**
 * Whether the result on screen was blended for the Mask on screen. Restore on
 * its own re-blends a moment after the slider moves, and Save writes the
 * blend the backend holds, so Save waits until they agree.
 */
export const previewMatchesMask = (restoreAlone: boolean, mask: number, previewMask: number | null) =>
  !restoreAlone || previewMask === null || mask === previewMask;
