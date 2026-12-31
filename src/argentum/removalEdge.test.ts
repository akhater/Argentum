// A removal on a selection covers the edge of what it removes (argentum/removalEdge.ts).

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Mask, SubMaskMode, type SubMask } from '../components/panel/right/Masks';
import { INITIAL_ADJUSTMENTS, INITIAL_MASK_CONTAINER, type Adjustments } from '../utils/adjustments';
import { createSubMask } from '../utils/maskUtils';
import { followSelections, putBack, switchToRemove, unlinkChanged, type Lists } from './removals';
import { QUICK_ERASER_EDGE, REMOVAL_EDGE } from './removalEdge';

const sent: SubMask[][] = [];
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (_name: string, args: { patchDefinition: { subMasks: SubMask[] } }) => {
    sent.push(args.patchDefinition.subMasks);
    return '{}';
  }),
}));
const { useAiMasking } = await import('../hooks/useAiMasking');
const { useEditorStore } = await import('../store/useEditorStore');
const { renderToStaticMarkup } = await import('react-dom/server');
const { createElement } = await import('react');

const part = (type: Mask, parameters: object = { grow: 0, feather: 0 }, extra: Partial<SubMask> = {}): SubMask =>
  ({
    id: type,
    type,
    invert: false,
    mode: SubMaskMode.Additive,
    opacity: 100,
    visible: true,
    parameters,
    ...extra,
  }) as SubMask;

const selection = (subMasks: SubMask[], invert = false): Lists => ({
  masks: [{ ...INITIAL_MASK_CONTAINER, id: 'm', name: 'm', invert, subMasks }],
  aiPatches: [],
});
const removed = (subMasks: SubMask[], invert = false) => switchToRemove(selection(subMasks, invert), 'm')! as Lists;
const sizes = (lists: Lists) => {
  const { grow, feather } = lists.aiPatches[0].subMasks[0].parameters ?? {};
  return { grow, feather };
};
/** A removal saved before this change: its parts are the selection's own. */
const unpadded = (): Lists => {
  const lists = removed([part(Mask.AiForeground)]);
  return { ...lists, aiPatches: [{ ...lists.aiPatches[0], subMasks: lists.masks[0].subMasks }] };
};

/** A removal saved while its edge was the Quick Eraser's. */
const wide = (): Lists => {
  const lists = removed([part(Mask.AiForeground)]);
  const subMasks = lists.masks[0].subMasks.map((sm) => ({
    ...sm,
    parameters: { ...sm.parameters, ...QUICK_ERASER_EDGE },
  }));
  return { ...lists, aiPatches: [{ ...lists.aiPatches[0], subMasks, patchData: { color: 'x' } }] };
};

describe('the edge a removal covers', () => {
  it('is the old Inpainting’s, on the removal and not on the selection', () => {
    expect(REMOVAL_EDGE).toEqual({ grow: 50, feather: 25 });
    expect(createSubMask(Mask.QuickEraser, { width: 100, height: 100 }).parameters).toMatchObject(QUICK_ERASER_EDGE);
    for (const type of [Mask.AiSubject, Mask.AiForeground]) {
      const lists = removed([part(type)]);
      expect(sizes(lists)).toEqual(REMOVAL_EDGE);
      expect(lists.masks[0].subMasks[0].parameters).toEqual({ grow: 0, feather: 0 });
    }
  });

  it('keeps the larger of its own and the selection’s', () => {
    expect(sizes(removed([part(Mask.AiForeground, { grow: 80, feather: 10 })]))).toEqual({ grow: 80, feather: 25 });
  });

  it.each([
    ['a drawn shape', part(Mask.Radial, { feather: 0.5 }), false],
    ['a brush', part(Mask.Brush, { lines: [] }), false],
    ['a subtracted part', part(Mask.AiForeground, { grow: 0 }, { mode: SubMaskMode.Subtractive }), false],
    ['an inverted part', part(Mask.AiForeground, { grow: 0 }, { invert: true }), false],
    ['an inverted selection', part(Mask.AiForeground), true],
  ])('leaves %s as it is', (_, one, invert) => {
    expect(removed([one], invert).aiPatches[0].subMasks).toEqual([one]);
  });

  it('is not a change of shape: the removal is neither stale nor unlinked', () => {
    const lists = removed([part(Mask.AiForeground)]);
    const filled = { ...lists, aiPatches: [{ ...lists.aiPatches[0], patchData: { color: 'x' } }] };
    const renamed = followSelections(filled, { ...filled, masks: [{ ...filled.masks[0], name: 'bench' }] });
    expect(renamed.aiPatches[0]).toMatchObject({ name: 'bench' });
    expect(renamed.aiPatches[0].agStale).toBeUndefined();
    expect(sizes(renamed)).toEqual(REMOVAL_EDGE);
    expect(unlinkChanged(filled)).toBe(filled);
    expect(
      putBack({ ...filled, aiPatches: [{ ...filled.aiPatches[0], agMask: undefined }] }, filled.aiPatches[0].id),
    ).toMatchObject({ id: 'm', masks: filled.masks });
  });

  it('keeps a removal saved with the wider edge linked, filled and as it is', () => {
    const saved = wide();
    expect(unlinkChanged(saved)).toBe(saved);
    const renamed = followSelections(saved, { ...saved, masks: [{ ...saved.masks[0], name: 'bench' }] });
    expect(renamed.aiPatches[0]).toMatchObject({ name: 'bench', agMask: 'm', patchData: { color: 'x' } });
    expect(renamed.aiPatches[0].agStale).toBeUndefined();
    expect(sizes(renamed)).toEqual(QUICK_ERASER_EDGE);
    expect(
      putBack({ ...saved, aiPatches: [{ ...saved.aiPatches[0], agMask: undefined }] }, saved.aiPatches[0].id),
    ).toMatchObject({ id: 'm', masks: saved.masks });
  });

  it('leaves a removal saved without it alone until the selection changes', () => {
    const saved = unpadded();
    expect(unlinkChanged(saved)).toBe(saved);
    const renamed = followSelections(saved, { ...saved, masks: [{ ...saved.masks[0], name: 'bench' }] });
    expect(sizes(renamed)).toEqual({ grow: 0, feather: 0 });
    expect(renamed.aiPatches[0].agStale).toBeUndefined();
    const reshaped = followSelections(saved, {
      ...saved,
      masks: [{ ...saved.masks[0], subMasks: [part(Mask.AiForeground, { grow: 0, feather: 0, maskDataBase64: 'y' })] }],
    });
    expect(sizes(reshaped)).toEqual(REMOVAL_EDGE);
  });
});

describe('filling a removal saved before', () => {
  beforeEach(() => {
    sent.length = 0;
  });

  it.each([
    ['without the edge', unpadded],
    ['with the wider edge', wide],
  ])('%s: takes the edge from that fill on', async (_, saved) => {
    const edit = { ...INITIAL_ADJUSTMENTS, ...saved() } as Adjustments;
    useEditorStore.setState({ adjustments: edit, selectedImage: { path: '/photos/a.CR3', isReady: true } as never });
    let fill!: ReturnType<typeof useAiMasking>['handleGenerativeReplace'];
    renderToStaticMarkup(
      createElement(() => {
        fill = useAiMasking().handleGenerativeReplace;
        return null;
      }),
    );
    await fill(edit.aiPatches[0].id, '', true);
    expect(sent[0][0].parameters).toMatchObject(REMOVAL_EDGE);
    expect(useEditorStore.getState().adjustments.aiPatches[0].subMasks[0].parameters).toMatchObject(REMOVAL_EDGE);
    expect(useEditorStore.getState().adjustments.masks[0].subMasks[0].parameters).toEqual({ grow: 0, feather: 0 });
  });
});
