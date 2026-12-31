import { describe, expect, it } from 'vitest';
import { Mask, SubMaskMode, type SubMask } from '../components/panel/right/Masks';
import {
  INITIAL_MASK_ADJUSTMENTS,
  INITIAL_MASK_CONTAINER,
  type AiPatch,
  type MaskContainer,
} from '../utils/adjustments';
import {
  canRemove,
  followSelections,
  isBrushPatch,
  putBack,
  shapeOf,
  splitView,
  switchToAdjust,
  switchToRemove,
  unlinkChanged,
  viewOf,
  type Lists,
} from './removals';

const part = (type: Mask, id: string = type): SubMask =>
  ({ id, type, invert: false, mode: SubMaskMode.Additive, opacity: 100, visible: true, parameters: {} }) as SubMask;

const patch = (id: string, types: Mask[], extra: Partial<AiPatch> = {}): AiPatch => ({
  id,
  invert: false,
  isLoading: false,
  name: id,
  patchData: null,
  prompt: '',
  subMasks: types.map((type, i) => part(type, `${id}-${i}`)),
  visible: true,
  ...extra,
});

const mask = (id: string, types: Mask[], extra: Partial<MaskContainer> = {}): MaskContainer => ({
  ...INITIAL_MASK_CONTAINER,
  adjustments: structuredClone(INITIAL_MASK_ADJUSTMENTS),
  id,
  name: id,
  subMasks: types.map((type, i) => part(type, `${id}-${i}`)),
  ...extra,
});

describe('which group a saved patch shows in', () => {
  it.each([Mask.Clone, Mask.Heal, Mask.Liquify, Mask.Retouch, Mask.QuickEraser])('%s is a Retouch brush', (type) =>
    expect(isBrushPatch(patch('p', [type]))).toBe(true),
  );

  it.each([Mask.Brush, Mask.Linear, Mask.Radial, Mask.AiSubject, Mask.AiForeground])(
    '%s is a removal under Masks',
    (type) => expect(isBrushPatch(patch('p', [type]))).toBe(false),
  );

  it('counts a patch with no part left as a removal', () => expect(isBrushPatch(patch('p', []))).toBe(false));
});

describe('the Masks list', () => {
  const saved = {
    masks: [mask('m1', [Mask.Radial], { opacity: 60 }), mask('m2', [Mask.Color])],
    aiPatches: [
      patch('r1', [Mask.Radial, Mask.Brush], { patchData: { color: 'x' }, prompt: 'a bird' }),
      patch('heal', [Mask.Heal]),
      patch('r2', [Mask.AiForeground], { invert: true, visible: false }),
    ],
  };

  it('lists removals with the masks, and no brush patch', () =>
    expect(viewOf(saved).map((m) => m.id)).toEqual(['r1', 'r2', 'm1', 'm2']));

  it('writes back exactly the saved edit when nothing changed', () =>
    expect(splitView(viewOf(saved), saved)).toEqual(saved));

  it('writes a removal’s part change to its patch, keeping the result and prompt', () => {
    const view = viewOf(saved).map((m) => (m.id === 'r1' ? { ...m, name: 'Bird', invert: true } : m));
    expect(splitView(view, saved).aiPatches[0]).toEqual({ ...saved.aiPatches[0], name: 'Bird', invert: true });
  });

  it('deletes a removal without moving the patches around it', () => {
    const view = viewOf(saved).filter((m) => m.id !== 'r1');
    expect(splitView(view, saved).aiPatches.map((p) => p.id)).toEqual(['heal', 'r2']);
  });

  it('keeps a copy of a removal a removal', () => {
    const [first] = viewOf(saved);
    const out = splitView([...viewOf(saved), { ...structuredClone(first), id: 'copy' }], saved);
    expect(out.aiPatches.map((p) => p.id)).toEqual(['r1', 'heal', 'r2', 'copy']);
    expect(out.masks).toEqual(saved.masks);
  });

  it('empties both on a reset, leaving the brush patches', () => {
    const out = splitView([], saved);
    expect(out.masks).toEqual([]);
    expect(out.aiPatches.map((p) => p.id)).toEqual(['heal']);
  });
});

describe('choosing Remove', () => {
  it.each([
    ['untouched', {}],
    ['adjusted', { adjustments: { ...INITIAL_MASK_ADJUSTMENTS, exposure: 1 } }],
  ])('keeps a mask that is %s and gives it a linked removal with the same parts', (_, extra) => {
    const source = mask('m', [Mask.Radial], extra);
    const out = switchToRemove({ masks: [source], aiPatches: [] }, 'm')!;
    expect(out.masks).toEqual([source]);
    expect(out.id).toBe('m');
    expect(out.aiPatches[0]).toMatchObject({ agMask: 'm', patchData: null, subMasks: source.subMasks });
    expect(out.aiPatches[0].id).not.toBe('m');
  });

  it('does not remove the same selection twice', () => {
    const once = switchToRemove({ masks: [mask('m', [Mask.Radial])], aiPatches: [] }, 'm')!;
    expect(switchToRemove(once, 'm')).toBeNull();
  });

  it.each([Mask.AiSky, Mask.AiDepth, Mask.Color, Mask.Luminance, Mask.Flow, Mask.All])(
    'is not offered with a %s part',
    (type) => {
      expect(canRemove([part(Mask.Radial), part(type)])).toBe(false);
      expect(switchToRemove({ masks: [mask('m', [type])], aiPatches: [] }, 'm')).toBeNull();
    },
  );

  it.each([Mask.Brush, Mask.Linear, Mask.Radial, Mask.AiSubject, Mask.AiForeground])('is offered on %s', (type) =>
    expect(canRemove([part(type)])).toBe(true),
  );
});

describe('choosing Adjust', () => {
  it.each([
    ['no result', {}],
    ['a result', { patchData: { color: 'x' } }],
  ])('gives a removal with %s a selection and links the two', (_, extra) => {
    const source = patch('r', [Mask.Radial], extra);
    const out = switchToAdjust({ masks: [], aiPatches: [source] }, 'r')!;
    expect(out.aiPatches).toEqual([{ ...source, agMask: out.id }]);
    expect(out.masks[0].subMasks).toEqual(source.subMasks);
    expect(out.masks[0].adjustments).toEqual(INITIAL_MASK_ADJUSTMENTS);
  });
});

/** One selection with a filled removal on it, and another without. */
const shared = () => {
  const made = switchToRemove(
    { masks: [mask('m', [Mask.Radial, Mask.Brush]), mask('n', [Mask.Linear])], aiPatches: [] },
    'm',
  )!;
  return { masks: made.masks, aiPatches: made.aiPatches.map((p) => ({ ...p, patchData: { color: 'x' } })) };
};

const inM = (lists: Lists, change: (m: MaskContainer) => MaskContainer): Lists => ({
  ...lists,
  masks: lists.masks.map((m) => (m.id === 'm' ? change(m) : m)),
});
const parts = (change: (p: SubMask[]) => SubMask[]) => (lists: Lists) =>
  inM(lists, (m) => ({ ...m, subMasks: change(m.subMasks) }));
const firstPart = (change: Partial<SubMask>) => parts(([first, ...rest]) => [{ ...first, ...change }, ...rest]);

/** Every way the app changes a mask. */
const MASK_ACTIONS: Array<[string, (lists: Lists) => Lists, boolean]> = [
  ['edit a part', firstPart({ parameters: { radiusX: 9 } }), true],
  ['feather or opacity of a part', firstPart({ opacity: 40 }), true],
  ['add a part', parts((p) => [...p, part(Mask.Brush, 'more')]), true],
  ['subtract a part', parts((p) => [...p, { ...part(Mask.Brush, 'less'), mode: SubMaskMode.Subtractive }]), true],
  ['intersect a part', parts((p) => [...p, { ...part(Mask.Linear, 'both'), mode: SubMaskMode.Intersect }]), true],
  ['delete a part', parts((p) => p.slice(1)), true],
  ['reorder parts', parts((p) => [...p].reverse()), true],
  ['invert a part', firstPart({ invert: true }), true],
  ['invert the selection', (l) => inM(l, (m) => ({ ...m, invert: !m.invert })), true],
  ['hide a part', firstPart({ visible: false }), true],
  ['hide the selection', (l) => inM(l, (m) => ({ ...m, visible: false })), false],
  ['rename', (l) => inM(l, (m) => ({ ...m, name: 'Bird' })), false],
  ['move a slider', (l) => inM(l, (m) => ({ ...m, adjustments: { ...m.adjustments, exposure: 1 } })), false],
  ['paste a part', parts((p) => [...p, { ...part(Mask.Radial, 'pasted') }]), true],
];

const expectCopy = (lists: Lists) => {
  const [removal] = lists.aiPatches;
  const source = lists.masks.find((m) => m.id === removal.agMask)!;
  expect(shapeOf(removal)).toBe(shapeOf(source));
  expect([removal.name, removal.visible]).toEqual([source.name, source.visible]);
};

describe('one selection shared by Adjust and Remove', () => {
  it.each(MASK_ACTIONS)('%s: the removal keeps a copy of the selection', (_, act, reshapes) => {
    const before = shared();
    const after = followSelections(before, act(before));
    expectCopy(after);
    expect(!!after.aiPatches[0].agStale).toBe(reshapes);
  });

  it('leaves the removal alone when only another selection changed', () => {
    const before = shared();
    const next = { ...before, masks: [before.masks[0], { ...before.masks[1], name: 'x' }] };
    expect(followSelections(before, next)).toBe(next);
  });

  it('takes the removal with the selection when it is deleted', () => {
    const before = shared();
    expect(followSelections(before, { ...before, masks: [before.masks[1]] }).aiPatches).toEqual([]);
    expect(followSelections(before, { ...before, masks: [] }).aiPatches).toEqual([]);
  });

  it('keeps the removal, unlinked, when the selections are replaced rather than deleted', () => {
    const before = shared();
    const out = followSelections(before, { ...before, masks: [mask('other', [Mask.Radial])] });
    expect(out.aiPatches).toHaveLength(1);
    expect(out.aiPatches[0]).not.toHaveProperty('agMask');
    expect(out.aiPatches[0].subMasks).toEqual(before.aiPatches[0].subMasks);
  });

  it('lists the selection once, and writing the list back keeps the removal', () => {
    const lists = shared();
    expect(viewOf(lists).map((row) => row.id)).toEqual(['m', 'n']);
    expect(splitView(viewOf(lists), lists)).toEqual(lists);
  });

  it('drops a link an older release broke, changing nothing that renders', () => {
    const lists = shared();
    const reshaped = firstPart({ parameters: { radiusX: 3 } })(lists);
    for (const broken of [reshaped, { ...lists, masks: [lists.masks[1]] }]) {
      const out = unlinkChanged(broken);
      expect(out.masks).toBe(broken.masks);
      expect(out.aiPatches[0]).toEqual({ ...lists.aiPatches[0], agMask: undefined });
    }
    expect(unlinkChanged(lists).aiPatches).toEqual(lists.aiPatches);
  });

  it('Put it back removes only the removal', () => {
    const lists = shared();
    const back = putBack(lists, lists.aiPatches[0].id)!;
    expect(back).toEqual({ masks: lists.masks, aiPatches: [], id: 'm' });
  });
});

describe('saved edits from earlier releases', () => {
  const fixtures = import.meta.glob('../../src-tauri/fixtures/compat/*/photo.agdata', {
    query: '?raw',
    import: 'default',
    eager: true,
  }) as Record<string, string>;

  it('are found', () => expect(Object.keys(fixtures).length).toBeGreaterThan(0));

  it.each(Object.entries(fixtures))('%s is written back as it was read', (_, text) => {
    const { adjustments } = JSON.parse(text);
    const saved = { masks: adjustments.masks ?? [], aiPatches: adjustments.aiPatches ?? [] };
    expect(splitView(viewOf(saved), saved)).toEqual(saved);
  });
});

describe('Put it back', () => {
  const removal = patch('r', [Mask.Radial], { patchData: { color: 'c', mask: 'm' } });

  it('takes the fill away and keeps the area as a selection', () => {
    const back = putBack({ masks: [], aiPatches: [removal] }, 'r')!;
    expect(back.aiPatches).toEqual([]);
    expect(back.masks).toHaveLength(1);
    expect(back.masks[0].subMasks.map((p) => p.type)).toEqual([Mask.Radial]);
    expect(back.id).toBe(back.masks[0].id);
  });

  it('does not add a second selection where the area is still listed', () => {
    const kept = mask('m', [Mask.Radial]);
    const lists = { masks: [{ ...kept, subMasks: [{ ...removal.subMasks[0], id: 'other' }] }], aiPatches: [removal] };
    const back = putBack(lists, 'r')!;
    expect(back.aiPatches).toEqual([]);
    expect(back.masks).toBe(lists.masks);
    expect(back.id).toBe('m');
  });

  it('leaves a brush edit alone', () => {
    expect(putBack({ masks: [], aiPatches: [patch('b', [Mask.Heal])] }, 'b')).toBeNull();
  });
});
