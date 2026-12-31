import { describe, expect, it } from 'vitest';
import { Mask, SubMaskMode, type SubMask } from '../components/panel/right/Masks';
import {
  INITIAL_MASK_ADJUSTMENTS,
  INITIAL_MASK_CONTAINER,
  type AiPatch,
  type MaskContainer,
} from '../utils/adjustments';
import { canRemove, isBrushPatch, putBack, splitView, switchToAdjust, switchToRemove, viewOf } from './removals';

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
  it('switches an untouched mask in place', () => {
    const out = switchToRemove({ masks: [mask('m', [Mask.Radial])], aiPatches: [] }, 'm')!;
    expect(out.masks).toEqual([]);
    expect(out.id).toBe('m');
    expect(out.aiPatches[0].subMasks.map((s) => s.id)).toEqual(['m-0']);
  });

  it.each([
    ['a moved slider', { adjustments: { ...INITIAL_MASK_ADJUSTMENTS, exposure: 1 } }],
    ['a lower opacity', { opacity: 40 }],
  ])('copies a mask with %s and leaves it as it was', (_, extra) => {
    const source = mask('m', [Mask.Radial], extra);
    const out = switchToRemove({ masks: [source], aiPatches: [] }, 'm')!;
    expect(out.masks).toEqual([source]);
    expect(out.id).not.toBe('m');
    expect(out.aiPatches[0].id).toBe(out.id);
    expect(out.aiPatches[0].subMasks[0].id).not.toBe('m-0');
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
  it('switches a removal with no result in place', () => {
    const out = switchToAdjust({ masks: [], aiPatches: [patch('r', [Mask.Radial])] }, 'r')!;
    expect(out.aiPatches).toEqual([]);
    expect(out.masks[0].id).toBe('r');
    expect(out.masks[0].adjustments).toEqual(INITIAL_MASK_ADJUSTMENTS);
  });

  it('keeps a removal with a result and copies its parts', () => {
    const source = patch('r', [Mask.Radial], { patchData: { color: 'x' } });
    const out = switchToAdjust({ masks: [], aiPatches: [source] }, 'r')!;
    expect(out.aiPatches).toEqual([source]);
    expect(out.masks[0].id).toBe(out.id);
    expect(out.id).not.toBe('r');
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
