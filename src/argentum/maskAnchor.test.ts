import { describe, expect, it } from 'vitest';
import type { Adjustments, MaskContainer } from '../utils/adjustments';
import { MASK_ANCHOR_KEYS } from './ag.generated';
import { anchorOf, geometryOf, isStale, sentGeometry, withAnchors } from './maskAnchor';

const radial = (id: string, parameters: object = { centerX: 10, centerY: 20, radiusX: 5, radiusY: 5 }) => ({
  id,
  type: 'radial',
  name: id,
  visible: true,
  invert: false,
  opacity: 100,
  mode: 'additive',
  parameters,
});

const edit = (masks: object[], geometry: object = {}) =>
  ({
    ...geometry,
    masks: [{ id: 'm', name: 'm', visible: true, invert: false, opacity: 100, adjustments: {}, subMasks: masks }],
  }) as unknown as Adjustments;

const SIZE: [number, number] = [6000, 4000];
const subMasksOf = (adjustments: Adjustments) => (adjustments.masks as Array<MaskContainer>)[0].subMasks;

describe('mask anchors', () => {
  it('keep every geometry key by path, the lens eye inside its section', () => {
    const geometry = geometryOf({ rotation: 4, sectionVisibility: { lens: false } } as unknown as Adjustments);
    expect(Object.keys(geometry)).toEqual([...MASK_ANCHOR_KEYS]);
    expect(geometry.rotation).toBe(4);
    expect(geometry['sectionVisibility.lens']).toBe(false);
    expect(geometry.flipHorizontal).toBeNull();
  });

  it("send the photo's own lens tables with the geometry, never keep them", () => {
    const adjustments = { lensBuiltinParams: { tables: [1, 2] } } as unknown as Adjustments;
    expect(sentGeometry(adjustments).lensBuiltinParams).toEqual({ tables: [1, 2] });
    expect(geometryOf(adjustments)).not.toHaveProperty('lensBuiltinParams');
  });

  it('are stamped on a mask drawn or changed, with the geometry it was drawn under', () => {
    const prev = edit([radial('old')], { rotation: 3 });
    const drawn = edit([radial('old'), radial('new')], { rotation: 3 });
    (drawn.masks as Array<MaskContainer>)[0].subMasks[0] = (prev.masks as Array<MaskContainer>)[0].subMasks[0];
    const [old, made] = subMasksOf(withAnchors(prev, drawn, SIZE));
    expect(old.parameters.anchor).toBeUndefined();
    expect(made.parameters.anchor).toEqual(anchorOf(drawn, SIZE));

    const moved = edit([{ ...radial('old'), parameters: { centerX: 11, centerY: 20, radiusX: 5, radiusY: 5 } }]);
    expect(subMasksOf(withAnchors(prev, moved, SIZE))[0].parameters.anchor.size).toEqual(SIZE);
  });

  it('leave an edit whose masks did not change exactly as it was', () => {
    const prev = edit([radial('old')]);
    const turned = { ...prev, orientationSteps: 1 } as Adjustments;
    expect(withAnchors(prev, turned, SIZE)).toBe(turned);
  });

  it('keep the anchor a mask already has', () => {
    const anchor = anchorOf({ orientationSteps: 2 } as unknown as Adjustments, SIZE);
    const prev = edit([radial('a', { centerX: 1, centerY: 1, anchor })]);
    const next = edit([radial('a', { centerX: 2, centerY: 1, anchor })]);
    expect(subMasksOf(withAnchors(prev, next, SIZE))[0].parameters.anchor).toBe(anchor);
  });

  it("are stale when the geometry they kept is not the edit's, numbers compared as numbers", () => {
    const anchored = radial('a', { anchor: anchorOf({ rotation: 2 } as unknown as Adjustments, SIZE) });
    expect(isStale(anchored, { rotation: 2.0 })).toBe(false);
    expect(isStale(anchored, { rotation: 2.5 })).toBe(true);
    expect(isStale(radial('no anchor'), { rotation: 9 })).toBe(false);
    expect(isStale({ ...anchored, type: 'ai-subject' } as never, { rotation: 9 })).toBe(false);
  });
});
