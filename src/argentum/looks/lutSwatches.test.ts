import { describe, expect, it } from 'vitest';
import { lutSwatchesAfterReload, withLutSwatches } from './lutSwatches';

// The Looks panel, as Vite reads it.
const panel = Object.values(
  import.meta.glob('./LooksPanel.tsx', { query: '?raw', import: 'default', eager: true }),
)[0] as string;

describe('LUT swatches when the list is read again', () => {
  it('asks again for a LUT still listed, which may be another file at the same path', () => {
    const { askAgain, drop } = lutSwatchesAfterReload(
      ['C:/luts/X.cube', 'C:/luts/Y.cube'],
      new Set(['C:/luts/X.cube']),
    );
    expect(askAgain).toEqual(['C:/luts/X.cube']);
    expect(drop).toEqual(['C:/luts/Y.cube']);
  });

  it('a removed and re-imported X.cube gets its own swatch, not the old one', () => {
    // Removed: the list no longer has it, so its swatch goes and it is no longer asked for.
    expect(lutSwatchesAfterReload(['C:/luts/X.cube'], new Set())).toEqual({ askAgain: [], drop: ['C:/luts/X.cube'] });
  });

  it('is what the Looks panel does on each reading of the list', () => {
    expect(panel).toContain('lutSwatchesAfterReload(');
    expect(panel).toContain('withLutSwatches(');
  });
});

describe('withLutSwatches', () => {
  it('puts each new swatch over the old one', () => {
    expect(withLutSwatches({ a: 'old', b: 'kept' }, [{ path: 'a', thumb: 'new' }])).toEqual({ a: 'new', b: 'kept' });
  });

  it('a LUT whose swatch could not be made loses the old one', () => {
    expect(withLutSwatches({ a: 'old' }, [{ path: 'a', thumb: null }])).toEqual({});
  });
});

describe('a film LUT or camera look put on from the panel', () => {
  // Their step joins nothing: a slider clicked just before is recorded first (historyOnRelease.ts asOwnStep).
  it.each(['putOnLut', 'putOnCameraLook'])('%s is a History step of its own', (name) => {
    const body = panel.slice(
      panel.indexOf(`const ${name} =`),
      panel.indexOf('\n  };', panel.indexOf(`const ${name} =`)),
    );
    expect(body).toContain('putLookOn(');
    expect(body).not.toMatch(/\bsetAdjustments\(/);
  });

  it('putLookOn makes its change its own step', () => {
    expect(panel).toMatch(
      /const putLookOn = \(change: \(prev: Adjustments\) => Adjustments\) => setAdjustments\(change, true\);/,
    );
  });
});
