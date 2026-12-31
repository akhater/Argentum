/**
 * A removal covers the edge of what it removes. A found selection stops at the
 * outline, so its rim and contact shadow would stay; the removal's own copy of
 * the shape is grown and feathered, and the selection that Adjust works on is
 * left alone. Ours.
 */

import { Mask, SubMaskMode, type SubMask } from '../components/panel/right/Masks';

/** RapidRAW b407d348's Quick Eraser sizes (utils/maskUtils.ts): it starts from a rough box. */
export const QUICK_ERASER_EDGE = { grow: 150, feather: 75 };

/**
 * Where the old Inpainting started on a Subject or Foreground part: the slider defaults of
 * src/components/panel/right/AIPanel.tsx at release 26.52.3 (e118860f7). A found outline
 * needs no more, and a wider hole fills softer.
 */
export const REMOVAL_EDGE = { grow: 50, feather: 25 };

export interface Edge {
  grow: number;
  feather: number;
}

/** The kinds whose Grow and Feather move the edge of a found bitmap; drawn shapes and brushes have their own. */
export const HAS_EDGE: ReadonlySet<Mask> = new Set([Mask.AiSubject, Mask.AiForeground]);

/** A part a removal's edge applies to: growing one that takes away would leave more behind. */
const takesEdge = (part: SubMask): boolean =>
  HAS_EDGE.has(part.type) && !part.invert && part.mode !== SubMaskMode.Subtractive;

export const hasEdge = (parts: ReadonlyArray<SubMask>, invert: boolean): boolean => !invert && parts.some(takesEdge);

/** A part's own value wins when it was set and is the larger. */
const covering = (own: number | undefined, edge: number): number => (own ? Math.max(own, edge) : edge);

const withSizes = (part: SubMask, { grow, feather }: Edge): SubMask =>
  part.parameters?.grow === grow && part.parameters?.feather === feather
    ? part
    : { ...part, parameters: { ...part.parameters, grow, feather } };

const mapEdged = (parts: SubMask[], invert: boolean, change: (part: SubMask) => SubMask): SubMask[] => {
  if (invert) return parts;
  const next = parts.map((part) => (takesEdge(part) ? change(part) : part));
  return next.some((part, i) => part !== parts[i]) ? next : parts;
};

/** A selection's parts as its removal holds them. */
export const coveringEdge = (parts: SubMask[], invert: boolean, edge: Edge = REMOVAL_EDGE): SubMask[] =>
  mapEdged(parts, invert, (part) =>
    withSizes(part, {
      grow: covering(part.parameters?.grow, edge.grow),
      feather: covering(part.parameters?.feather, edge.feather),
    }),
  );

/** The parts of a removal with no selection of its own, set to the edge as it is. */
export const settingEdge = (parts: SubMask[], invert: boolean, edge: Edge): SubMask[] =>
  mapEdged(parts, invert, (part) => withSizes(part, edge));

/** The edge the parts of a removal carry. */
export const edgeOf = (parts: ReadonlyArray<SubMask>): Edge => {
  const { grow = 0, feather = 0 } = parts.find(takesEdge)?.parameters ?? {};
  return { grow, feather };
};
