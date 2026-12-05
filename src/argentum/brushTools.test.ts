import { describe, expect, it } from 'vitest';
import { Mask } from '../components/panel/right/Masks';
import { paintsStrokes } from './brushTools';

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
});
