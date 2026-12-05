import { describe, expect, it } from 'vitest';

import en from '../i18n/locales/en.json';
import { holdsViewKey } from './heldViewKey';
import { BLACK_POINT, THRESHOLD_SLIDERS, WHITE_POINT, thresholdViewFor } from './thresholdSliders';

/** The table with English labels, as the interface hands it over. */
const translated = THRESHOLD_SLIDERS.map((s) => ({
  label: s.label.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown>)?.[part], en) as string,
  view: s.view,
}));

describe('which held view each slider shows', () => {
  // RAWmakase 3e92b2af (#1515): Exposure, Highlights and Whites the highlights',
  // Shadows and Blacks the shadows'.
  it('Exposure, Highlights and Whites show what is blown; Shadows and Blacks what is crushed', () => {
    for (const label of ['Exposure', 'Highlights', 'Whites']) {
      expect(thresholdViewFor(label, translated), label).toBe(WHITE_POINT);
    }
    for (const label of ['Shadows', 'Blacks']) {
      expect(thresholdViewFor(label, translated), label).toBe(BLACK_POINT);
    }
  });

  it('no other slider has one', () => {
    for (const label of ['Contrast', 'Brightness', 'Clarity', 'Vibrance', 'Shadow Softness', 'Highlights Hue', '']) {
      expect(thresholdViewFor(label, translated), label).toBeNull();
    }
  });

  it('every label key is a real string, so the label is never the raw key', () => {
    for (const s of translated) {
      expect(typeof s.label, JSON.stringify(s)).toBe('string');
      expect(s.label.length).toBeGreaterThan(0);
    }
  });

  it('the label is compared whole, ignoring the space around it', () => {
    expect(thresholdViewFor('  Whites ', translated)).toBe(WHITE_POINT);
  });
});

describe('the held key', () => {
  it('is Ctrl, or Cmd on macOS', () => {
    expect(holdsViewKey({ ctrlKey: true, metaKey: false })).toBe(true);
    expect(holdsViewKey({ ctrlKey: false, metaKey: true })).toBe(true);
    expect(holdsViewKey({ ctrlKey: false, metaKey: false })).toBe(false);
  });
});
