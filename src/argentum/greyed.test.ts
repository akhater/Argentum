import { describe, expect, it } from 'vitest';
import { isStandaloneMask } from './brushTools';
import { Mask, type SubMask } from '../components/panel/right/Masks';
import { whyNoRemove } from './greyed';
import { selectionKind } from './selection/selection';
import { canRemove } from './removals';

const parts = (...types: Mask[]) => types.map((type) => ({ type }) as SubMask);

describe('why Remove is greyed', () => {
  it('has a reason exactly when it cannot work', () => {
    // One-click selections are menu entries and the by-hand tools are never parts of a selection.
    const stored = Object.values(Mask).filter(
      (t) => t !== Mask.QuickEraser && !selectionKind(t) && !isStandaloneMask(t),
    );
    for (const type of stored) {
      expect(!whyNoRemove(parts(type)), type).toBe(canRemove(parts(type)));
    }
  });

  it('names the part that is in the way', () => {
    expect(whyNoRemove(parts(Mask.Radial, Mask.AiSky))).toBe('selectiveNoRemoveSky');
  });
});
