// What the Enhance window says it will do, in the order it runs, and how it starts.

import { describe, expect, it } from 'vitest';
import en from './locales/en.json';
import type { AgKey } from './locales';
import {
  type EnhanceChoice,
  batchProblem,
  maskNeedsNewEnhance,
  previewMatchesMask,
  nothingChosen,
  recipeOf,
  restoreToggled,
  resultOf,
  sameSizeChosen,
  sameSizeTicked,
  startChoice,
} from './enhanceRecipe';

const t = (key: AgKey) => en[key];
const none: EnhanceChoice = { denoise: null, shake: false, restore: false, scale: 1 };

describe('the recipe', () => {
  it('runs Denoise, then Reduce shake, then Restore, then Enlarge', () => {
    const all: EnhanceChoice = { denoise: 'ai', shake: true, restore: true, scale: 2 };
    expect(recipeOf(all, t)).toBe('Denoise (AI), then Reduce shake, then Restore, then Enlarge 2×');
    expect(resultOf(all, t)).toBe('Denoised, Steadied, Restored, 2×');
  });
  it('names the classic method and leaves out what is off', () => {
    expect(recipeOf({ ...none, denoise: 'bm3d' }, t)).toBe('Denoise (classic)');
    expect(recipeOf({ ...none, scale: 4 }, t)).toBe('Enlarge 4×');
    expect(recipeOf(none, t)).toBe('');
  });
  it('puts Apple RAW 9 first, as Denoise at decode, then the rest on its result', () => {
    const all: EnhanceChoice = { denoise: 'raw9', shake: true, restore: true, scale: 2 };
    expect(recipeOf(all, t)).toBe('Denoise (Apple RAW 9), then Reduce shake, then Restore, then Enlarge 2×');
    expect(resultOf(all, t)).toBe('Denoised, Steadied, Restored, 2×');
  });
  it('says so when the window states the order', () => {
    expect(en.enhanceOrder).toBe('Runs in this order: Denoise, Reduce shake, Restore, Enlarge.');
  });
  it('has something to do with any step on', () => {
    expect(nothingChosen(none)).toBe(true);
    expect(nothingChosen({ ...none, denoise: 'bm3d' })).toBe(false);
    expect(sameSizeChosen({ ...none, denoise: 'bm3d' })).toBe(true);
    expect(sameSizeChosen({ ...none, scale: 2 })).toBe(false);
  });
});

describe('how the window starts', () => {
  it('from Enhance…: nothing ticked, 2×, the AI ready for a RAW', () => {
    expect(startChoice(false, false, true)).toEqual({ denoise: false, method: 'ai', level: 50, scale: 2 });
    expect(startChoice(false, false, false).method).toBe('bm3d');
  });
  it('from Denoise…: Denoise ticked, at the photo’s own size', () => {
    expect(startChoice(true, false, true)).toEqual({ denoise: true, method: 'ai', level: 50, scale: 1 });
  });
  it('in AI-Free mode: Denoise ticked with BM3D, whatever opened it', () => {
    expect(startChoice(false, true, true)).toEqual({ denoise: true, method: 'bm3d', level: 15, scale: 1 });
  });
});

describe('the window’s choice rules', () => {
  it('a same-size step ticked on its own saves at the photo’s size', () => {
    expect(sameSizeTicked(2, true, false, false)).toBe(1);
    expect(sameSizeTicked(2, true, false, true)).toBe(1);
    expect(sameSizeTicked(4, true, true, false)).toBe(4);
  });
  it('unticking the last same-size step goes back to 2×', () => {
    expect(sameSizeTicked(1, false, false, false)).toBe(2);
    expect(sameSizeTicked(4, false, false, false)).toBe(4);
    expect(sameSizeTicked(1, false, true, false)).toBe(1);
  });
  it('in AI-Free mode unticking the last step leaves nothing chosen, so Enhance is off', () => {
    const scale = sameSizeTicked(1, false, false, true);
    expect(scale).toBe(1);
    expect(nothingChosen({ ...none, scale })).toBe(true);
  });
  it('Restore ticked goes to its own size; unticked follows the same rule', () => {
    expect(restoreToggled(2, true, false, false)).toBe(1);
    expect(restoreToggled(1, false, false, false)).toBe(2);
    expect(restoreToggled(1, false, true, false)).toBe(1);
    expect(restoreToggled(1, false, false, true)).toBe(1);
  });
  it('a new Mask needs a new Enhance unless Restore runs alone at the photo’s size', () => {
    expect(maskNeedsNewEnhance(1, false, false)).toBe(false);
    expect(maskNeedsNewEnhance(2, false, false)).toBe(true);
    expect(maskNeedsNewEnhance(1, true, false)).toBe(true);
    expect(maskNeedsNewEnhance(1, false, true)).toBe(true);
  });
  it('no sequence of ticks in AI-Free mode reaches an AI step or an enlargement', () => {
    // Only Denoise (BM3D) can be ticked there; the other boxes are disabled.
    const start = startChoice(false, true, true);
    let denoise = start.denoise;
    let scale = start.scale;
    for (let i = 0; i < 6; i++) {
      denoise = !denoise;
      scale = sameSizeTicked(scale, denoise, false, true);
      const choice: EnhanceChoice = { denoise: denoise ? 'bm3d' : null, shake: false, restore: false, scale };
      expect(choice.scale).toBe(1);
      expect(choice.shake || choice.restore).toBe(false);
      expect(nothingChosen(choice)).toBe(!denoise);
    }
  });

  it('tells which photos of a batch were saved and which were not', () => {
    const say = (key: AgKey) => en[key];
    const saved = { path: 'C:\\p\\a.raf', saved: 'C:\\p\\a_Enhanced.tif', error: null };
    const failed = { path: 'C:\\p\\b.raf', saved: null, error: 'unreadable' };
    expect(batchProblem([saved, saved], say)).toBeNull();
    expect(batchProblem([saved, failed], say)).toBe('Saved 1 of 2 photos. Not processed: b.raf (unreadable)');
  });

  it('keeps Save off while Restore alone has not re-blended for the Mask on screen', () => {
    // The kept blend is what Save writes, so it must be the one for this Mask.
    expect(previewMatchesMask(true, 40, 40)).toBe(true);
    expect(previewMatchesMask(true, 55, 40)).toBe(false);
    // Nothing shown yet, or a recipe whose Mask change asks for a new Enhance anyway.
    expect(previewMatchesMask(true, 55, null)).toBe(true);
    expect(previewMatchesMask(false, 55, 40)).toBe(true);
  });
});
