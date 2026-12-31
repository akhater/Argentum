import { describe, expect, it } from 'vitest';
import { Mask, SubMaskMode, type SubMask } from '../components/panel/right/Masks';
import { INITIAL_MASK_ADJUSTMENTS, INITIAL_MASK_CONTAINER, type MaskContainer } from '../utils/adjustments';
import { ownSelection } from './ownSelection';
import { followSelections, shapeOf, switchToRemove } from './removals';

const part = (id: string, mode: SubMaskMode, parameters = {}): SubMask =>
  ({ id, type: Mask.Radial, invert: true, mode, opacity: 40, visible: true, name: id, parameters }) as SubMask;

const source: MaskContainer = {
  ...INITIAL_MASK_CONTAINER,
  adjustments: { ...INITIAL_MASK_ADJUSTMENTS, exposure: 1 },
  id: 'm',
  name: 'm',
  subMasks: [part('a', SubMaskMode.Additive), part('b', SubMaskMode.Subtractive, { feather: 0.2 })],
};
const after = { ...source, id: 'n', name: 'n' };

describe('Make it its own selection', () => {
  it('moves the part out, as an added part with its edges kept, into a selection that changes nothing', () => {
    const out = ownSelection([source, after], 'm', 'b', 'own')!;
    expect(out.masks.map((m) => m.id)).toEqual(['m', out.id, 'n']);
    expect(out.masks[0].subMasks.map((p) => p.id)).toEqual(['a']);
    const made = out.masks[1];
    expect(made).toMatchObject({ name: 'own', invert: false, adjustments: INITIAL_MASK_ADJUSTMENTS });
    expect(made.subMasks).toEqual([{ ...source.subMasks[1], mode: SubMaskMode.Additive }]);
  });

  it('has nothing to do with the only part, or a part that is not there', () => {
    expect(ownSelection([{ ...source, subMasks: [source.subMasks[0]] }], 'm', 'a', 'own')).toBeNull();
    expect(ownSelection([source], 'm', 'zz', 'own')).toBeNull();
  });

  it('leaves a removal on the selection it was moved out of, reshaped', () => {
    const before = switchToRemove({ masks: [source], aiPatches: [] }, 'm')!;
    const out = ownSelection(before.masks, 'm', 'b', 'own')!;
    const now = followSelections(before, { ...before, masks: out.masks });
    expect(now.aiPatches).toHaveLength(1);
    expect(shapeOf(now.aiPatches[0])).toBe(shapeOf(out.masks[0]));
  });
});
