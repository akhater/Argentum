/**
 * A removal covers the edge of what it removes. A found selection stops at the
 * outline, so its rim and contact shadow would stay; the removal's own copy of
 * the shape is grown and feathered as the Quick Eraser is, and the selection
 * that Adjust works on is left alone. Ours.
 */

import { Mask, SubMaskMode, type SubMask } from '../components/panel/right/Masks';

/** RapidRAW b407d348's Quick Eraser sizes (utils/maskUtils.ts). */
export const REMOVAL_EDGE = { grow: 150, feather: 75 };

/** The kinds whose Grow and Feather move the edge of a found bitmap; drawn shapes and brushes have their own. */
const HAS_EDGE: ReadonlySet<Mask> = new Set([Mask.AiSubject, Mask.AiForeground]);

/** Growing a part that takes away would leave more behind, so those stay as they are. */
export function coveringEdge(parts: SubMask[], invert: boolean): SubMask[] {
  if (invert) return parts;
  let changed = false;
  const covered = parts.map((part) => {
    if (!HAS_EDGE.has(part.type) || part.invert || part.mode === SubMaskMode.Subtractive) return part;
    const { grow = 0, feather = 0 } = part.parameters ?? {};
    if (grow >= REMOVAL_EDGE.grow && feather >= REMOVAL_EDGE.feather) return part;
    changed = true;
    return {
      ...part,
      parameters: {
        ...part.parameters,
        grow: Math.max(grow, REMOVAL_EDGE.grow),
        feather: Math.max(feather, REMOVAL_EDGE.feather),
      },
    };
  });
  return changed ? covered : parts;
}
