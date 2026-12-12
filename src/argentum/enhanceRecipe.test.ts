// What the Enhance window says it will do, in the order it runs, and how it starts.

import { describe, expect, it } from 'vitest';
import en from './locales/en.json';
import type { AgKey } from './locales';
import { type EnhanceChoice, nothingChosen, recipeOf, resultOf, sameSizeChosen, startChoice } from './enhanceRecipe';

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
