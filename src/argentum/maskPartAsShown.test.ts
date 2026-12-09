// A part added to an inverted mask acts on the mask as shown (RAWmakase 5d0dbd4f4);
// the parts already saved are never touched. The renderer's side of it is held in
// `mask_generation.rs` (`tests::an_inverted_mask_*`).
import { describe, expect, it } from 'vitest';
import { partAsShown, withPartAdded } from './maskPartAsShown';
import { Mask, SubMask, SubMaskMode } from '../components/panel/right/Masks';

const part = (id: string, mode: SubMaskMode = SubMaskMode.Additive): SubMask => ({
  id,
  invert: false,
  mode,
  opacity: 100,
  parameters: {},
  type: Mask.Radial,
  visible: true,
});

/** One pixel of `generate_mask_bitmap`: each part's 0..255 value, its Invert, combined in order, then the mask's Invert. */
function shown(invert: boolean, parts: ReadonlyArray<SubMask>, values: Record<string, number>): number {
  let m = 0;
  for (const p of parts) {
    const v = p.invert ? 255 - values[p.id] : values[p.id];
    if (p.mode === SubMaskMode.Additive) m = Math.max(m, v);
    else if (p.mode === SubMaskMode.Subtractive) m = Math.max(0, m - v);
    else m = Math.min(m, v);
  }
  return invert ? 255 - m : m;
}

const LEVELS = [0, 1, 64, 128, 200, 254, 255];

describe('a part added to an inverted mask', () => {
  const mask = { invert: true, subMasks: [part('a')] };

  it('Add grows the selection on screen', () => {
    const parts = withPartAdded(mask, part('p'));
    for (const a of LEVELS)
      for (const p of LEVELS) {
        const before = shown(true, mask.subMasks, { a });
        expect(shown(true, parts, { a, p })).toBe(Math.max(before, p));
      }
    expect(parts[1]).toMatchObject({ id: 'p', mode: SubMaskMode.Intersect, invert: true });
  });

  it('Intersect keeps only what both show', () => {
    const parts = withPartAdded(mask, part('p', SubMaskMode.Intersect));
    for (const a of LEVELS)
      for (const p of LEVELS) {
        const before = shown(true, mask.subMasks, { a });
        expect(shown(true, parts, { a, p })).toBe(Math.min(before, p));
      }
  });

  it('Subtract takes the part away from what is shown', () => {
    const parts = withPartAdded(mask, part('p', SubMaskMode.Subtractive));
    for (const a of [0, 255])
      for (const p of [0, 255]) {
        const before = shown(true, mask.subMasks, { a });
        expect(shown(true, parts, { a, p })).toBe(Math.max(0, before - p));
      }
    // On a soft edge it never shows more than the mask did, nor more than the part leaves.
    for (const a of LEVELS)
      for (const p of LEVELS) {
        const after = shown(true, parts, { a, p });
        expect(after).toBeLessThanOrEqual(shown(true, mask.subMasks, { a }));
        expect(after).toBeLessThanOrEqual(255 - p);
      }
  });

  it('a part already inverted is translated from what it shows', () => {
    const inverted = { ...part('p'), invert: true };
    const parts = withPartAdded(mask, inverted);
    for (const a of LEVELS)
      for (const p of LEVELS)
        expect(shown(true, parts, { a, p })).toBe(Math.max(shown(true, mask.subMasks, { a }), 255 - p));
  });

  it('leaves the parts already there, and a mask that is not inverted, as they were', () => {
    const before = structuredClone(mask.subMasks);
    withPartAdded(mask, part('p'));
    expect(mask.subMasks).toEqual(before);
    const plain = { invert: false, subMasks: [part('a')] };
    expect(withPartAdded(plain, part('p'))).toEqual([part('a'), part('p')]);
  });

  it('is stored as made on an empty mask, and when dropped between parts', () => {
    const p = part('p');
    expect(partAsShown(p, { invert: true, subMasks: [] })).toBe(p);
    const two = { invert: true, subMasks: [part('a'), part('b')] };
    expect(withPartAdded(two, p, 1)).toEqual([part('a'), p, part('b')]);
    expect(withPartAdded(two, p, 2)[2]).toMatchObject({ mode: SubMaskMode.Intersect, invert: true });
  });
});
