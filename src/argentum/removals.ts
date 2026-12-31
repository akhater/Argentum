/**
 * Remove as a choice on a mask. The saved edit is unchanged: `masks` are the
 * areas that adjust, `aiPatches` the areas that are filled in and the Retouch
 * brushes. The Masks list shows the first two together. Ours.
 */

import { Mask, type SubMask } from '../components/panel/right/Masks';
import {
  INITIAL_MASK_ADJUSTMENTS,
  INITIAL_MASK_CONTAINER,
  type AiPatch,
  type MaskContainer,
} from '../utils/adjustments';
import { isStandaloneMask } from './brushTools';
import { MASK_BITMAP_KEYS } from './maskBitmaps';

export interface Lists {
  masks: MaskContainer[];
  aiPatches: AiPatch[];
}

/** A row of the Masks list: a mask, or a removal carrying the patch it is. */
export type AreaItem = MaskContainer & { agRemove?: AiPatch };

/** A patch painted with a Retouch brush; any other patch is a mask with Remove. */
export const isBrushPatch = (patch: AiPatch): boolean =>
  !!patch.subMasks?.some((part) => isStandaloneMask(part.type) || part.type === Mask.QuickEraser);

/** The area kinds the fill can work from. */
const REMOVABLE: ReadonlySet<Mask> = new Set([
  Mask.Brush,
  Mask.Linear,
  Mask.Radial,
  Mask.AiSubject,
  Mask.AiForeground, // also what Object, Text, Face and Background are stored as
]);

export const isRemovableKind = (type: Mask): boolean => REMOVABLE.has(type);

export const canRemove = (parts: ReadonlyArray<SubMask>): boolean => parts.every((part) => isRemovableKind(part.type));

const removalRow = (patch: AiPatch): AreaItem => ({
  ...INITIAL_MASK_CONTAINER,
  adjustments: INITIAL_MASK_ADJUSTMENTS,
  agRemove: patch,
  id: patch.id,
  invert: patch.invert,
  name: patch.name,
  subMasks: patch.subMasks,
  visible: patch.visible,
});

/** Whether any part covers something yet: dragged, painted or found. */
export const isDrawn = (parts: ReadonlyArray<SubMask>): boolean =>
  parts.some(({ type, parameters }) => {
    const p = (parameters ?? {}) as Record<string, unknown>;
    if (type === Mask.Radial || type === Mask.Linear) return !p.isInitialDraw;
    if (type === Mask.Brush) return Array.isArray(p.lines) && p.lines.length > 0;
    return MASK_BITMAP_KEYS.some((key) => !!p[key]);
  });

/** Removals first, as they are applied first. */
export const viewOf = ({ masks, aiPatches }: Lists): AreaItem[] => [
  ...aiPatches.filter((patch) => !isBrushPatch(patch)).map(removalRow),
  ...masks,
];

const patchOf = ({ agRemove, id, invert, name, subMasks, visible }: AreaItem): AiPatch => ({
  ...agRemove!,
  id,
  invert,
  name,
  subMasks,
  visible,
});

/** The Masks list as changed, back in the two lists it is saved in. */
export const splitView = (view: ReadonlyArray<AreaItem>, { aiPatches }: Lists): Lists => {
  const removals = view.filter((row) => row.agRemove).map(patchOf);
  const byId = new Map(removals.map((patch) => [patch.id, patch]));
  const had = new Set(aiPatches.map((patch) => patch.id));
  const kept = aiPatches.filter((patch) => byId.has(patch.id)).map((patch) => patch.id);
  const now = removals.filter((patch) => had.has(patch.id)).map((patch) => patch.id);
  // Reordered removals take each other's places; brush patches never move.
  const reordered = kept.join() !== now.join();
  let next = 0;
  const patches = aiPatches.flatMap((patch) => {
    if (isBrushPatch(patch)) return [patch];
    if (!byId.has(patch.id)) return [];
    return [byId.get(reordered ? now[next++] : patch.id)!];
  });
  return {
    masks: view.filter((row) => !row.agRemove),
    aiPatches: [...patches, ...removals.filter((patch) => !had.has(patch.id))],
  };
};

/** No slider moved and full opacity: nothing a Remove, which holds neither, would lose. */
export const isUntouched = (mask: MaskContainer): boolean =>
  (mask.opacity ?? 100) === 100 &&
  Object.entries(INITIAL_MASK_ADJUSTMENTS).every(([key, value]) => {
    const set = (mask.adjustments as unknown as Record<string, unknown>)?.[key];
    return set === undefined || JSON.stringify(set) === JSON.stringify(value);
  });

const withNewIds = (parts: ReadonlyArray<SubMask>): SubMask[] =>
  parts.map((part) => ({ ...structuredClone(part), id: crypto.randomUUID() }));

/** A choice made: the two lists, and the id of the row that now has it. */
export type Switched = Lists & { id: string };

export const switchToRemove = ({ masks, aiPatches }: Lists, id: string): Switched | null => {
  const mask = masks.find((candidate) => candidate.id === id);
  if (!mask || !canRemove(mask.subMasks)) return null;
  const inPlace = isUntouched(mask);
  const patch: AiPatch = {
    id: inPlace ? mask.id : crypto.randomUUID(),
    invert: mask.invert,
    isLoading: false,
    name: mask.name,
    patchData: null,
    prompt: '',
    subMasks: inPlace ? mask.subMasks : withNewIds(mask.subMasks),
    visible: mask.visible,
  };
  return {
    masks: inPlace ? masks.filter((candidate) => candidate !== mask) : masks,
    aiPatches: [...aiPatches, patch],
    id: patch.id,
  };
};

export const switchToAdjust = ({ masks, aiPatches }: Lists, id: string): Switched | null => {
  const patch = aiPatches.find((candidate) => candidate.id === id);
  if (!patch || isBrushPatch(patch)) return null;
  const inPlace = !patch.patchData && !patch.prompt;
  const mask: MaskContainer = {
    ...INITIAL_MASK_CONTAINER,
    adjustments: structuredClone(INITIAL_MASK_ADJUSTMENTS),
    id: inPlace ? patch.id : crypto.randomUUID(),
    invert: patch.invert,
    name: patch.name,
    subMasks: inPlace ? patch.subMasks : withNewIds(patch.subMasks),
    visible: patch.visible,
  };
  return {
    masks: [...masks, mask],
    aiPatches: inPlace ? aiPatches.filter((candidate) => candidate !== patch) : aiPatches,
    id: mask.id,
  };
};

/** A shape, whatever ids its parts have. */
const shapeOf = ({ invert, subMasks }: { invert: boolean; subMasks: ReadonlyArray<SubMask> }) =>
  JSON.stringify([
    invert,
    subMasks.map(({ invert, mode, opacity, parameters, type, visible }) => [
      type,
      mode,
      invert,
      opacity,
      visible,
      parameters,
    ]),
  ]);

/** A removal taken off: its area stays a selection, listed once. */
export const putBack = (lists: Lists, id: string): Switched | null => {
  const patch = lists.aiPatches.find((candidate) => candidate.id === id);
  if (!patch || isBrushPatch(patch)) return null;
  const aiPatches = lists.aiPatches.filter((candidate) => candidate !== patch);
  const listed = lists.masks.find((mask) => shapeOf(mask) === shapeOf(patch));
  if (listed) return { masks: lists.masks, aiPatches, id: listed.id! };
  const emptied = { ...patch, patchData: null, prompt: '' };
  // With no fill left on it, the patch becomes the mask itself.
  return switchToAdjust({ masks: lists.masks, aiPatches: [...aiPatches, emptied] }, id);
};
