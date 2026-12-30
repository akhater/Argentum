import { describe, expect, it } from 'vitest';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../../utils/adjustments';
import { stepName } from './historyNames';

const patch = (type: string, extra = {}) => ({
  id: 'p',
  visible: true,
  prompt: '',
  patchData: null,
  subMasks: [{ type }],
  ...extra,
});
const edit = (...aiPatches: unknown[]) => ({ ...INITIAL_ADJUSTMENTS, aiPatches }) as unknown as Adjustments;

describe('History names for removals and brushes', () => {
  it.each([
    ['radial', 'Removal', 'Remove'],
    ['heal', 'Retouch', 'Retouch'],
  ])('%s', (type, kind, run) => {
    const one = patch(type);
    expect(stepName(edit(), edit(one))).toBe(`Added ${kind}`);
    expect(stepName(edit(one), edit())).toBe(`Deleted ${kind}`);
    expect(stepName(edit(one), edit({ ...one, visible: false }))).toBe(`${kind} Visibility`);
    expect(stepName(edit(one), edit({ ...one, subMasks: [...one.subMasks] }))).toBe(`${kind} Area`);
    expect(stepName(edit(one), edit({ ...one, patchData: {} }))).toBe(run);
  });
});
