import { describe, expect, it } from 'vitest';
import { Mask } from '../components/panel/right/Masks';
import { STANDALONE_MASK_TYPES, isPainted, isStandaloneMask, paintsStrokes } from './brushTools';

// The files that used to spell the lists out, as Vite reads them.
const sources = import.meta.glob(
  [
    '../components/panel/Editor.tsx',
    '../components/panel/editor/ImageCanvas.tsx',
    '../components/panel/right/AIPanel.tsx',
    './fileNameSort.ts',
  ],
  { query: '?raw', import: 'default', eager: true },
) as Record<string, string>;

describe('tools that paint strokes', () => {
  it('include Clone, Heal, Liquify and Retouch, so Shift and Ctrl stay with the stroke', () => {
    for (const type of [Mask.Brush, Mask.Flow, Mask.Clone, Mask.Heal, Mask.Liquify, Mask.Retouch]) {
      expect(paintsStrokes(true, type)).toBe(true);
    }
  });

  it('leave the crop gestures to other tools, and to no tool at all', () => {
    expect(paintsStrokes(true, Mask.Linear)).toBe(false);
    expect(paintsStrokes(true, undefined)).toBe(false);
    expect(paintsStrokes(false, Mask.Clone)).toBe(false);
  });

  it('are Brush, Flow and every standalone mask, from the one list', () => {
    for (const type of STANDALONE_MASK_TYPES) {
      expect(isStandaloneMask(type)).toBe(true);
      expect(isPainted(type)).toBe(true);
    }
    expect(isStandaloneMask(Mask.Brush)).toBe(false);
    expect(isPainted(Mask.AiSubject)).toBe(false);
  });

  it.each(['../components/panel/Editor.tsx', '../components/panel/editor/ImageCanvas.tsx'])(
    '%s asks the list instead of spelling it out',
    (path) => {
      // Clone, Heal, Liquify and Retouch named one after another: an inline copy of the list.
      expect(sources[path]).not.toMatch(/Mask\.Heal\s*(\|\||&&)[^;{]*Mask\.Liquify/);
      expect(sources[path]).toContain('isPainted(');
    },
  );

  it('is defined here only', () => {
    expect(sources['../components/panel/right/AIPanel.tsx']).not.toContain('STANDALONE_MASK_TYPES: Mask[] =');
  });
});

describe('a file name', () => {
  it('has one definition (paths.ts)', () => {
    expect(sources['./fileNameSort.ts']).not.toMatch(/function fileNameOf|const fileNameOf/);
  });
});
