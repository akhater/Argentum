import { describe, expect, it } from 'vitest';
import {
  CLICK_SLOP_PX,
  type CropClick,
  type CropPress,
  DOUBLE_CLICK_MS,
  followCropClick,
  insideCrop,
  markCropDrag,
} from './cropFinish';

const press = (over: Partial<CropPress> = {}): CropPress => ({
  x: 100,
  y: 100,
  inside: true,
  plain: true,
  dragged: false,
  ...over,
});
const release = (atMs: number, over: Partial<{ x: number; y: number; inside: boolean }> = {}) => ({
  x: 100,
  y: 100,
  atMs,
  inside: true,
  ...over,
});

/** Runs presses and releases in turn; true when one of them applied the crop. */
function clicks(...steps: [CropPress | null, ReturnType<typeof release>][]): boolean {
  let last: CropClick | null = null;
  let applied = false;
  for (const [p, r] of steps) {
    const next = followCropClick(last, p, r);
    last = next.last;
    applied ||= next.applies;
  }
  return applied;
}

describe('followCropClick', () => {
  it('applies on a double-click inside the crop', () => {
    expect(clicks([press(), release(0)], [press(), release(200)])).toBe(true);
  });

  it('does not apply on one click', () => {
    expect(clicks([press(), release(0)])).toBe(false);
  });

  it('does not apply on a handle or a side', () => {
    expect(
      clicks(
        [press({ inside: false }), release(0, { inside: false })],
        [press({ inside: false }), release(200, { inside: false })],
      ),
    ).toBe(false);
    expect(clicks([press(), release(0)], [press({ inside: false }), release(200, { inside: false })])).toBe(false);
  });

  it('does not apply when either press ends a drag', () => {
    expect(clicks([press({ dragged: true }), release(0)], [press(), release(200)])).toBe(false);
    expect(clicks([press(), release(0)], [press({ dragged: true }), release(200)])).toBe(false);
    // Let go away from where it was pressed: a drag too.
    expect(clicks([press(), release(0)], [press(), release(200, { x: 100 + CLICK_SLOP_PX })])).toBe(false);
  });

  it('does not apply on two clicks too slow or too far apart', () => {
    expect(clicks([press(), release(0)], [press(), release(DOUBLE_CLICK_MS)])).toBe(false);
    expect(
      clicks([press(), release(0)], [press({ x: 100 + CLICK_SLOP_PX }), release(200, { x: 100 + CLICK_SLOP_PX })]),
    ).toBe(false);
  });

  it('does not apply with another button or a modifier, and another release parts two clicks', () => {
    expect(clicks([press({ plain: false }), release(0)], [press({ plain: false }), release(200)])).toBe(false);
    expect(clicks([press(), release(0)], [press({ plain: false }), release(100)], [press(), release(200)])).toBe(false);
    expect(clicks([press(), release(0)], [null, release(100)], [press(), release(200)])).toBe(false);
  });

  it('starts over after a double-click: a third click does not apply again', () => {
    let last: CropClick | null = null;
    const results = [0, 150, 300].map((at) => {
      const next = followCropClick(last, press(), release(at));
      last = next.last;
      return next.applies;
    });
    expect(results).toEqual([false, true, false]);
  });
});

describe('markCropDrag', () => {
  it('marks a press that went the slop away, even if it comes back', () => {
    const p = press();
    markCropDrag(p, 100 + CLICK_SLOP_PX - 1, 100);
    expect(p.dragged).toBe(false);
    markCropDrag(p, 100 + CLICK_SLOP_PX, 100);
    markCropDrag(p, 100, 100);
    expect(p.dragged).toBe(true);
  });
});

describe('insideCrop', () => {
  const at = (selection: boolean, handle: boolean) => ({
    closest: (selector: string) =>
      (selector === '.ReactCrop__crop-selection' && selection) || (selector === '[data-ord]' && handle) ? {} : null,
  });

  it('is inside the selection, away from its handles and sides', () => {
    expect(insideCrop(at(true, false) as unknown as EventTarget)).toBe(true);
    expect(insideCrop(at(true, true) as unknown as EventTarget)).toBe(false);
    expect(insideCrop(at(false, false) as unknown as EventTarget)).toBe(false);
    expect(insideCrop(null)).toBe(false);
  });
});
