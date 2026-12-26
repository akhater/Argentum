import { describe, expect, it } from 'vitest';
import { detentOffset, moveDetent, moveDrag, startDetent, startDrag, type DetentDrag } from './sliderDetent';

/** Runs a drag through pointer positions given in px from the default, on a 1 px per unit track. */
function drag(positions: number[], fine = false) {
  let state: DetentDrag = startDrag(positions[0], 0, -100, 100, 200)!;
  let raw = positions[0];
  const shown: number[] = [];
  for (const next of positions.slice(1)) {
    const move = moveDrag(state, raw, next - raw, fine);
    ({ drag: state, raw } = move);
    shown.push(move.shown);
  }
  return shown;
}

describe("the catch at a slider's default", () => {
  it('holds a drag coming back, within 3 px', () => {
    expect(drag([30, 10, 3])).toEqual([10, 0]);
    expect(drag([30, 4])).toEqual([4]);
    expect(drag([30, 10, 3.5, 3])).toEqual([10, 3.5, 0]);
  });

  it('holds up to 4 px past, then comes back to the pointer by 12 px without a jump', () => {
    expect(drag([30, 2, -4, -4.1, -8, -12, -30])).toEqual([0, 0, expect.closeTo(-0.15), -6, -12, -30]);
  });

  it('lets a fast drag cross', () => {
    expect(drag([30, -30])).toEqual([-30]);
  });

  it('never sticks on the way out: only a drag that has been 5 px away is caught', () => {
    expect(drag([0, 2, 4, 6, 10])).toEqual([2, 4, 6, 10]);
    expect(drag([0, 3, 0, 5])).toEqual([3, 0, 5]);
    expect(drag([0, 10, 2])).toEqual([10, 0]);
  });

  it('lets Shift pass, and carries on from where the knob shows', () => {
    expect(drag([30, 2, 1, -1], true)).toEqual([2, 1, -1]);
    const caught = moveDrag(startDrag(30, 0, -100, 100, 200)!, 30, -28, false);
    expect(moveDrag(caught.drag, caught.raw, -1, true).shown).toBe(-1);
  });

  it('measures in pixels on the track, whatever its units', () => {
    // Exposure: -5..5 on a 152.5 px track, so 3 px is just under 0.2 stops.
    const exposure = () => startDrag(1, 0, -5, 5, 152.5)!;
    expect(moveDrag(exposure(), 1, -0.81, false).caught).toBe(true);
    // Coming back from +1.00, +0.25 is still the pointer's.
    expect(moveDrag(exposure(), 1, -0.75, false)).toMatchObject({ caught: false, shown: 0.25 });
    // The same stops on a track four times as long are too far to catch.
    expect(moveDrag(startDrag(1, 0, -5, 5, 610)!, 1, -0.81, false).caught).toBe(false);
  });

  it('has no catch for a default at either end of the track', () => {
    expect(startDrag(50, 0, 0, 100, 150)).toBeNull();
    expect(startDrag(50, 100, 0, 100, 150)).toBeNull();
    expect(startDrag(50, 25, 0, 100, 150)).not.toBeNull();
  });

  it('keeps a free knob under the pointer', () => {
    expect(detentOffset(startDetent(30), 17)).toBe(17);
    expect(moveDetent(startDetent(30), 30, 20, false)).toEqual({ state: 'free', armed: true });
  });
});
