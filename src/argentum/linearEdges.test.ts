import { describe, expect, it } from 'vitest';
import { LinearParameters, angleOf, edgesOf, parametersFor, snapAlong, snapAngle, withAngle } from './linearEdges';

/** A mask drawn from `full` to `none`, as the canvas stores it. */
const drawn = (full: { x: number; y: number }, none: { x: number; y: number }) =>
  parametersFor(full, none, { x: 0, y: 1 }, 200);

const mid = (p: LinearParameters) => ({ x: (p.startX + p.endX) / 2, y: (p.startY + p.endY) / 2 });

describe('angleOf', () => {
  it('reads 0 for a sky filter, positive clockwise like Straighten', () => {
    expect(angleOf(drawn({ x: 500, y: 100 }, { x: 500, y: 400 }))).toBe(0); // full above, fading down
    expect(angleOf(drawn({ x: 800, y: 300 }, { x: 200, y: 300 }))).toBe(90); // full right, fading left
    expect(angleOf(drawn({ x: 200, y: 300 }, { x: 800, y: 300 }))).toBe(-90); // full left, fading right
    expect(angleOf(drawn({ x: 500, y: 400 }, { x: 500, y: 100 }))).toBe(180); // full below, never -180
    expect(angleOf(drawn({ x: 0, y: 0 }, { x: -100, y: 100 }))).toBeCloseTo(45, 9);
  });
});

describe('withAngle', () => {
  const p = drawn({ x: 300, y: 120 }, { x: 410, y: 380 });

  it('round-trips through angleOf over the whole range', () => {
    for (let deg = -179.5; deg <= 180; deg += 12.25) {
      expect(angleOf(withAngle(p, deg))).toBeCloseTo(deg, 9);
    }
    expect(angleOf(withAngle(p, -180))).toBe(180);
    expect(angleOf(withAngle(p, 540 + 30))).toBeCloseTo(-150, 9);
  });

  it('turns about the band centre and keeps its width', () => {
    const turned = withAngle(p, 37.5);
    expect(turned.range).toBe(p.range);
    expect(mid(turned).x).toBeCloseTo(mid(p).x, 9);
    expect(mid(turned).y).toBeCloseTo(mid(p).y, 9);
    const e = edgesOf(turned);
    expect(Math.hypot(e.none.x - e.full.x, e.none.y - e.full.y)).toBeCloseTo(2 * p.range, 9);
  });

  it('is exact on the axes', () => {
    const t = withAngle(p, 90);
    expect(t.startX).toBe(t.endX);
    expect(angleOf(t)).toBe(90);
  });
});

describe('the 45-degree snap', () => {
  it('rounds to the nearest step, either side of 180', () => {
    expect(snapAngle(22.4)).toBe(0);
    expect(snapAngle(22.6)).toBe(45);
    expect(snapAngle(-67)).toBe(-45);
    expect(snapAngle(-68)).toBe(-90);
    expect(snapAngle(179)).toBe(180);
    expect(snapAngle(-179)).toBe(180);
    expect(snapAngle(-156)).toBe(-135);
    expect(snapAngle(-158)).toBe(180);
    expect(snapAngle(-0.2)).toBe(0);
    expect(Object.is(snapAngle(-0.2), -0)).toBe(false);
  });

  it('puts the pointer on the snapped line, as far along it as it was', () => {
    expect(snapAlong({ x: 100, y: 100 }, { x: 110, y: 400 })).toEqual({ x: 100, y: 400 });
    expect(snapAlong({ x: 100, y: 100 }, { x: -200, y: 96 })).toEqual({ x: -200, y: 100 });
    const diag = snapAlong({ x: 0, y: 0 }, { x: 100, y: 90 });
    expect(diag.x).toBeCloseTo(95, 9);
    expect(diag.y).toBeCloseTo(95, 9);
  });

  it('snaps in screen space when the photo is not shown 1:1 on both axes', () => {
    // Twice as wide on screen: a 45-degree line on screen is 1:2 in the mask.
    const q = snapAlong({ x: 0, y: 0 }, { x: 50, y: 95 }, 2, 1);
    expect(q.y / q.x).toBeCloseTo(2, 9);
  });

  it('gives an exact vertical drag an exact 0', () => {
    const at = snapAlong({ x: 250, y: 80 }, { x: 263, y: 300 });
    expect(angleOf(drawn({ x: 250, y: 80 }, at))).toBe(0);
  });
});
