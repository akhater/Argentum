import { describe, expect, it } from 'vitest';

import { BasicAdjustment } from '../utils/adjustments';
import { holdsViewKey } from './heldViewKey';
import { BLACK_POINT, THRESHOLD_SLIDERS, WHITE_POINT, thresholdViewOf, viewDeclaredAt } from './thresholdSliders';

// The components, and the Rust that draws the views, as Vite reads them.
const sources = import.meta.glob(['../**/*.tsx', '!../**/*.test.tsx', '../../src-tauri/src/mods/clipping.rs'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

describe('which held view each slider shows', () => {
  // RAWmakase 3e92b2af (#1515): Exposure, Highlights and Whites the highlights',
  // Shadows and Blacks the shadows'.
  it('Exposure, Highlights and Whites show what is blown; Shadows and Blacks what is crushed', () => {
    for (const key of [BasicAdjustment.Exposure, BasicAdjustment.Highlights, BasicAdjustment.Whites]) {
      expect(thresholdViewOf(key), key).toBe(WHITE_POINT);
    }
    for (const key of [BasicAdjustment.Shadows, BasicAdjustment.Blacks]) {
      expect(thresholdViewOf(key), key).toBe(BLACK_POINT);
    }
  });

  it('no other slider has one', () => {
    expect(Object.keys(THRESHOLD_SLIDERS)).toHaveLength(5);
    for (const key of [BasicAdjustment.Contrast, BasicAdjustment.Brightness, 'vibrance', '']) {
      expect(thresholdViewOf(key), key).toBeUndefined();
    }
  });

  // A slider declares its view; none is found by its label. The Parametric Curve's
  // Highlights and Shadows and Negative Conversion's Exposure share the Basic labels.
  it('only the Basic panel declares a view', () => {
    const declaring = Object.keys(sources).filter((path) => /clippingView=\{/.test(sources[path]));
    expect(declaring).toEqual(['../components/adjustments/Basic.tsx']);
    expect(sources['../components/adjustments/Basic.tsx']).toContain('clippingView={thresholdViewOf(key)}');
  });

  it('is read from the slider the pointer is on, never from a label', () => {
    // No DOM: an element is whatever answers closest().
    const on = (declared: string | null) => ({
      closest: (selector: string) =>
        declared === null ? null : { getAttribute: (name: string) => (selector.includes(name) ? declared : null) },
    });
    expect(viewDeclaredAt(on(String(WHITE_POINT)))).toBe(WHITE_POINT);
    expect(viewDeclaredAt(on(String(BLACK_POINT)))).toBe(BLACK_POINT);
    // The Curves "Highlights" slider declares nothing.
    expect(viewDeclaredAt(on(null))).toBeNull();
    expect(viewDeclaredAt(on('2'))).toBeNull();
    expect(viewDeclaredAt(null)).toBeNull();
  });

  it('matches the views the Rust draws (mods/clipping.rs)', () => {
    const rust = sources['../../src-tauri/src/mods/clipping.rs'];
    expect(rust).toContain(`pub const WHITE_POINT: u32 = ${WHITE_POINT};`);
    expect(rust).toContain(`pub const BLACK_POINT: u32 = ${BLACK_POINT};`);
  });
});

describe('the held key', () => {
  it('is Ctrl, or Cmd on macOS', () => {
    expect(holdsViewKey({ ctrlKey: true, metaKey: false })).toBe(true);
    expect(holdsViewKey({ ctrlKey: false, metaKey: true })).toBe(true);
    expect(holdsViewKey({ ctrlKey: false, metaKey: false })).toBe(false);
  });
});
