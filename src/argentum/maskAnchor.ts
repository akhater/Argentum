/**
 * A mask's anchor: the photo's geometry it was drawn under, so it stays on its
 * subject when the photo is rotated, flipped, straightened, warped or
 * corrected later. Ours, on RapidRAW 067526501 (`src/utils/maskUtils.ts`
 * `geometryAnchor`, `withAnchors`).
 *
 * The Rust side moves a mask whose anchor is not the edit's geometry
 * (`mods/mask_anchor.rs`); this side stamps the anchor when a sub-mask is
 * drawn or changed, and asks for the shown ones to be moved
 * (`useMaskAnchoring.ts`). A sub-mask never drawn or changed since this
 * existed has no anchor and is never moved: old edits render as before.
 */

import type { SubMask } from '../components/panel/right/Masks';
import type { Adjustments, MaskContainer } from '../utils/adjustments';
import { MASK_ANCHOR_KEYS, MASK_ANCHOR_KINDS, MASK_ANCHOR_PHOTO_KEYS } from './ag.generated';

/** The photo's size (before its turns) and the edit's geometry, by path. */
export interface Anchor {
  size: [number, number];
  edit: Record<string, unknown>;
}

type Edit = Partial<Adjustments> | Record<string, unknown>;

const pick = (edit: Edit, path: string): unknown =>
  path
    .split('.')
    .reduce<unknown>(
      (value, key) => (value && typeof value === 'object' ? (value as Record<string, unknown>)[key] : undefined),
      edit,
    ) ?? null;

const byPath = (edit: Edit, keys: ReadonlyArray<string>) =>
  Object.fromEntries(keys.map((key) => [key, pick(edit, key)]));

/** The geometry an anchor keeps of `edit`. */
export const geometryOf = (edit: Edit): Record<string, unknown> => byPath(edit, MASK_ANCHOR_KEYS);

/** The geometry sent to be moved onto: the anchor's keys and what the photo itself adds. */
export const sentGeometry = (edit: Edit): Record<string, unknown> => ({
  ...geometryOf(edit),
  ...byPath(edit, MASK_ANCHOR_PHOTO_KEYS),
});

export const anchorOf = (edit: Edit, size: [number, number]): Anchor => ({ size, edit: geometryOf(edit) });

const sameValue = (a: unknown, b: unknown) =>
  typeof a === 'number' && typeof b === 'number'
    ? Math.abs(a - b) <= 1e-9
    : JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/** Whether a sub-mask was drawn under another geometry than `edit`'s, one the Rust side moves. */
export function isStale(subMask: { type: string; parameters?: SubMask['parameters'] }, edit: Edit): boolean {
  const anchor: Anchor | undefined = subMask.parameters?.anchor;
  if (!anchor?.edit || !(MASK_ANCHOR_KINDS as ReadonlyArray<string>).includes(subMask.type)) return false;
  return Object.entries(anchor.edit).some(([key, kept]) => !sameValue(kept, pick(edit, key)));
}

function stampContainers(
  containers: Array<MaskContainer> | undefined,
  before: Array<MaskContainer> | undefined,
  anchor: () => Anchor,
): Array<MaskContainer> | undefined {
  const previous = new Map(
    (before ?? []).flatMap((container) => container.subMasks.map((subMask) => [subMask.id, subMask.parameters])),
  );
  const unstamped = (subMask: SubMask) =>
    !subMask.parameters?.anchor && (!previous.has(subMask.id) || previous.get(subMask.id) !== subMask.parameters);
  if (!containers?.some((container) => container.subMasks?.some(unstamped))) return containers;
  return containers.map((container) =>
    container.subMasks?.some(unstamped)
      ? {
          ...container,
          subMasks: container.subMasks.map((subMask) =>
            unstamped(subMask) ? { ...subMask, parameters: { ...subMask.parameters, anchor: anchor() } } : subMask,
          ),
        }
      : container,
  );
}

/**
 * `next` with an anchor on every mask drawn or changed since `prev` that has
 * none, on a photo of `size` pixels. Masks left as they were keep no anchor,
 * so an edit saved before anchors renders as it did.
 */
export function withAnchors(prev: Adjustments, next: Adjustments, size: [number, number] | null): Adjustments {
  if (!size || !size[0] || !size[1] || next.masks === prev.masks) return next;
  let stamped: Anchor | undefined;
  const anchor = () => (stamped ??= anchorOf(next, size));
  const masks = stampContainers(next.masks, prev.masks, anchor);
  return masks === next.masks ? next : { ...next, masks: masks ?? [] };
}
