/** The shared selection through History, its fill, and the one place edits are written. */

import { describe, expect, it } from 'vitest';
import { Mask, SubMaskMode, type SubMask } from '../components/panel/right/Masks';
import { useEditorStore } from '../store/useEditorStore';
import { INITIAL_ADJUSTMENTS, INITIAL_MASK_CONTAINER, type Adjustments } from '../utils/adjustments';
import './historyOnRelease';
import { followSelections, shapeOf, switchToRemove } from './removals';
import { needsRefill } from './useRefill';

const radial = {
  id: 's',
  type: Mask.Radial,
  invert: false,
  mode: SubMaskMode.Additive,
  opacity: 100,
  visible: true,
  parameters: { radiusX: 1 },
} as SubMask;

const start = (): Adjustments => {
  const masks = [{ ...INITIAL_MASK_CONTAINER, id: 'm', name: 'm', subMasks: [radial] }];
  const made = switchToRemove({ masks, aiPatches: [] }, 'm')!;
  return { ...INITIAL_ADJUSTMENTS, masks: made.masks, aiPatches: made.aiPatches };
};

const copyMatches = () => {
  const { masks, aiPatches } = useEditorStore.getState().adjustments;
  expect(shapeOf(aiPatches[0])).toBe(shapeOf(masks[0]));
};

describe('the shared selection in History', () => {
  it('is one step, and undo and redo move both sides together', () => {
    const before = start();
    useEditorStore.setState({ adjustments: before, history: [before], historyIndex: 0 });
    const moved = { ...before.masks[0], subMasks: [{ ...radial, parameters: { radiusX: 7 } }] };
    const after = followSelections(before, { ...before, masks: [moved] });
    useEditorStore.getState().setEditor({ adjustments: after });
    useEditorStore.getState().pushHistory(after);
    expect(useEditorStore.getState().history).toHaveLength(2);
    for (const move of ['undo', 'redo'] as const) {
      useEditorStore.getState()[move]();
      copyMatches();
    }
    expect(useEditorStore.getState().adjustments.aiPatches[0].subMasks[0].parameters).toEqual({ radiusX: 7 });
  });
});

describe('which removal is filled again by itself', () => {
  const stale = { ...start().aiPatches[0], agStale: true, patchData: { color: 'x' } };
  const drawn = { ...stale, subMasks: [{ ...radial, parameters: { isInitialDraw: false } }] };

  it('is a stale one with the built-in fill', () => expect(needsRefill(drawn)).toBe(true));

  it.each([
    ['is up to date', { agStale: undefined }],
    ['is running', { isLoading: true }],
    ['was described', { prompt: 'a bird' }],
  ])('is not one that %s', (_, change) => expect(needsRefill({ ...drawn, ...change })).toBe(false));
});

/**
 * A mask action is covered because it is written through useEditorActions' setAdjustments, which
 * makes the removal follow. A new file writing the edit straight into the store has to be looked
 * at here: either it goes through followSelections, or it never changes a mask.
 */
describe('writing the edit past setAdjustments', () => {
  const sources = import.meta.glob('../**/*.{ts,tsx}', { query: '?raw', import: 'default', eager: true }) as Record<
    string,
    string
  >;
  const direct = /(?:setEditor|useEditorStore\.setState)\(\s*(?:\([\w: ]*\)\s*=>\s*)?\(?\{[\s\S]{0,80}?\badjustments\b/;

  it('is only done where it is known', () => {
    const found = Object.entries(sources)
      .filter(([path, text]) => !path.includes('.test.') && direct.test(text))
      .map(([path]) => path.split('/').pop())
      .sort();
    expect(found).toEqual([
      'WhiteBalanceUpgrade.tsx', // temperature and tint only
      'fillInStep.ts', // patches only
      'historyOnRelease.ts', // steps already written
      'lensBuiltin.ts', // lens keys only
      'newPhotoDefaults.ts', // crop and profile only
      'providerLooksStore.tsx', // follows
      'redecode.ts', // unchanged copy
      'useAppContextMenus.ts', // reset: both lists emptied
      'useAppNavigation.ts', // loading a saved edit
      'useEditorActions.ts', // follows
      'useImageLoader.ts', // loading a saved edit
    ]);
    for (const name of ['providerLooksStore.tsx', 'useEditorActions.ts'])
      expect(Object.entries(sources).find(([path]) => path.endsWith(`/${name}`))![1]).toContain('followSelections(');
  });
});
