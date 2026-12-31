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
import { coveringEdge, HAS_EDGE, settingEdge, REMOVAL_EDGE, type Edge } from './removalEdge';

export interface Lists {
  masks: MaskContainer[];
  aiPatches: AiPatch[];
}

/** A row of the Masks list: a selection, or a removal saved without one, carrying the patch it is. */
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

/** A patch with its own row: a removal not linked to a selection. */
const listedRemoval = (patch: AiPatch) => !isBrushPatch(patch) && !patch.agMask;

/** Removals first, as they are applied first. */
export const viewOf = ({ masks, aiPatches }: Lists): AreaItem[] => [
  ...aiPatches.filter(listedRemoval).map(removalRow),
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
  // Brush patches and linked removals are not in the list: they stay as they are.
  const hidden = (patch: AiPatch) => !listedRemoval(patch) && !byId.has(patch.id);
  const now = removals.filter((patch) => had.has(patch.id)).map((patch) => patch.id);
  // Reordered removals take each other's places; hidden patches never move.
  const reordered = kept.join() !== now.join();
  let next = 0;
  const patches = aiPatches.flatMap((patch) => {
    if (hidden(patch)) return [patch];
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

/** A choice made: the two lists, and the id of the row that now has it. */
export type Switched = Lists & { id: string };

/** The removal on a selection, if it has one. */
export const linkedRemoval = (aiPatches: ReadonlyArray<AiPatch>, maskId: string | null | undefined) =>
  maskId ? aiPatches.find((patch) => patch.agMask === maskId) : undefined;

/** A removal's copy of its selection; the app's Rust side and older releases read the shape from the patch. */
const copyOf = ({ invert, name, subMasks, visible }: MaskContainer, edge?: Edge) => ({
  invert: !!invert,
  name,
  subMasks: coveringEdge(subMasks, !!invert, edge),
  visible,
});

const unlinked = ({ agMask: _link, agStale: _stale, agEdge: _edge, ...patch }: AiPatch): AiPatch => patch;

const sameEdge = (a: Edge = REMOVAL_EDGE, b: Edge = REMOVAL_EDGE) => a.grow === b.grow && a.feather === b.feather;

export const switchToRemove = ({ masks, aiPatches }: Lists, id: string, edge?: Edge): Switched | null => {
  const mask = masks.find((candidate) => candidate.id === id);
  if (!mask || !canRemove(mask.subMasks) || linkedRemoval(aiPatches, id)) return null;
  const patch: AiPatch = {
    ...copyOf(mask, edge),
    ...(edge && !sameEdge(edge) && { agEdge: edge }),
    agMask: id,
    id: crypto.randomUUID(),
    isLoading: false,
    patchData: null,
    prompt: '',
  };
  return { masks, aiPatches: [...aiPatches, patch], id };
};

/** A removal saved on its own gets a selection to adjust, and the link to it. */
export const switchToAdjust = ({ masks, aiPatches }: Lists, id: string): Switched | null => {
  const patch = aiPatches.find((candidate) => candidate.id === id);
  if (!patch || isBrushPatch(patch) || patch.agMask) return null;
  const mask: MaskContainer = {
    ...INITIAL_MASK_CONTAINER,
    adjustments: structuredClone(INITIAL_MASK_ADJUSTMENTS),
    id: crypto.randomUUID(),
    invert: patch.invert,
    name: patch.name,
    subMasks: patch.subMasks,
    visible: patch.visible,
  };
  return {
    masks: [...masks, mask],
    aiPatches: aiPatches.map((candidate) => (candidate === patch ? { ...patch, agMask: mask.id } : candidate)),
    id: mask.id!,
  };
};

/** A shape, whatever ids its parts have. */
export const shapeOf = ({ invert, subMasks }: { invert: boolean; subMasks: ReadonlyArray<SubMask> }) =>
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

/** A shape without the Grow and Feather of its found parts. */
const outlineOf = ({ invert, subMasks }: { invert: boolean; subMasks: ReadonlyArray<SubMask> }) =>
  shapeOf({
    invert: !!invert,
    subMasks: subMasks.map((part) => {
      if (!HAS_EDGE.has(part.type)) return part;
      const { grow: _grow, feather: _feather, ...parameters } = part.parameters ?? {};
      return { ...part, parameters };
    }),
  });

/** Whether a removal is still of its selection's shape, whatever edge either has. */
const sameArea = (mask: MaskContainer, patch: AiPatch): boolean => outlineOf(mask) === outlineOf(patch);

/** The parts a fill works from: a removal on a selection takes today's edge, whatever it was saved with. */
export const filledParts = (patch: AiPatch, masks: ReadonlyArray<MaskContainer>): SubMask[] => {
  const mask = masks.find((candidate) => candidate.id === patch.agMask);
  return mask ? copyOf(mask, patch.agEdge).subMasks : patch.subMasks;
};

/** A removal's Grow and Feather chosen: its copy takes them, and a fill that no longer fits is out of date. */
export function setRemovalEdge<T extends Lists>(lists: T, id: string, edge: Edge): T {
  const patch = lists.aiPatches.find((candidate) => candidate.id === id);
  if (!patch) return lists;
  const mask = lists.masks.find((candidate) => candidate.id === patch.agMask);
  const subMasks = mask ? copyOf(mask, edge).subMasks : settingEdge(patch.subMasks, patch.invert, edge);
  const reshaped = shapeOf({ invert: patch.invert, subMasks }) !== shapeOf(patch);
  if (!reshaped && (!mask || sameEdge(edge, patch.agEdge))) return lists;
  const next: AiPatch = {
    ...patch,
    subMasks,
    ...(mask && { agEdge: edge }),
    ...(reshaped && patch.patchData && { agStale: true }),
  };
  return { ...lists, aiPatches: lists.aiPatches.map((candidate) => (candidate === patch ? next : candidate)) };
}

/**
 * Every change to the masks goes through here (useEditorActions.ts), so a removal's copy is never
 * behind its selection: written in the same step, marked stale when a fill no longer fits, deleted
 * with its selection. Masks replaced rather than deleted (a paste) leave the removal on its own.
 */
export function followSelections<T extends Lists>(prev: Lists, next: T): T {
  if (prev.masks === next.masks && prev.aiPatches === next.aiPatches) return next;
  if (!next.aiPatches?.some((patch) => patch.agMask)) return next;
  const now = new Map(next.masks.map((mask) => [mask.id, mask]));
  const before = new Map((prev.masks ?? []).map((mask) => [mask.id, mask]));
  const onlyDeleted = next.masks.every((mask) => before.has(mask.id));
  const linkedBefore = new Set((prev.aiPatches ?? []).map((patch) => `${patch.id} ${patch.agMask}`));
  let changed = false;
  const aiPatches = next.aiPatches.flatMap((patch) => {
    if (!patch.agMask) return [patch];
    const mask = now.get(patch.agMask);
    if (!mask) {
      changed = true;
      return onlyDeleted && before.has(patch.agMask) ? [] : [unlinked(patch)];
    }
    if (mask === before.get(patch.agMask) && linkedBefore.has(`${patch.id} ${patch.agMask}`)) return [patch];
    const prior = before.get(patch.agMask);
    // Another outline, or the selection's own Grow or Feather now reaching past the removal's.
    const reshaped =
      (mask.subMasks !== patch.subMasks || !!mask.invert !== patch.invert) &&
      (!sameArea(mask, patch) ||
        (!!prior && prior !== mask && shapeOf(copyOf(prior, patch.agEdge)) !== shapeOf(copyOf(mask, patch.agEdge))));
    if (!reshaped && mask.name === patch.name && mask.visible === patch.visible) return [patch];
    changed = true;
    const copy = copyOf(mask, patch.agEdge);
    // A removal saved with another edge, or none, keeps its parts until its selection changes shape.
    const parts = reshaped || shapeOf(copy) === shapeOf(patch) ? copy.subMasks : patch.subMasks;
    return [{ ...patch, ...copy, subMasks: parts, ...(reshaped && patch.patchData && { agStale: true }) }];
  });
  return changed ? { ...next, aiPatches } : next;
}

/**
 * On opening an edit: an older release knows nothing of the link and may have changed one side's
 * shape, or deleted the selection. The link is dropped; nothing is lost or rendered again.
 */
export function unlinkChanged<T extends Lists>(lists: T): T {
  const broken = (patch: AiPatch) => {
    if (!patch.agMask) return false;
    const mask = (lists.masks ?? []).find((candidate) => candidate.id === patch.agMask);
    return !mask || !sameArea(mask, patch);
  };
  if (!lists.aiPatches?.some(broken)) return lists;
  return { ...lists, aiPatches: lists.aiPatches.map((patch) => (broken(patch) ? unlinked(patch) : patch)) };
}

/** A removal taken off: its area stays a selection, listed once. */
export const putBack = (lists: Lists, id: string): Switched | null => {
  const patch = lists.aiPatches.find((candidate) => candidate.id === id);
  if (!patch || isBrushPatch(patch)) return null;
  const aiPatches = lists.aiPatches.filter((candidate) => candidate !== patch);
  if (patch.agMask) return { masks: lists.masks, aiPatches, id: patch.agMask };
  // A removal saved before the link existed says nothing of its selection: the same shape is taken to be it.
  const listed = lists.masks.find((mask) => sameArea(mask, patch));
  if (listed) return { masks: lists.masks, aiPatches, id: listed.id! };
  const emptied = { ...patch, patchData: null, prompt: '' };
  const made = switchToAdjust({ masks: lists.masks, aiPatches: [...aiPatches, emptied] }, id)!;
  return { ...made, aiPatches };
};
