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

/** The kinds whose Grow and Feather move the edge of a found bitmap; drawn shapes and brushes have their own. */
const HAS_EDGE: ReadonlySet<Mask> = new Set([Mask.AiSubject, Mask.AiForeground]);

/** Growing a part that takes away would leave more behind, so those stay as they are. */
export function coveringEdge(parts: SubMask[], invert: boolean, edge = REMOVAL_EDGE): SubMask[] {
  if (invert) return parts;
  let changed = false;
  const covered = parts.map((part) => {
    if (!HAS_EDGE.has(part.type) || part.invert || part.mode === SubMaskMode.Subtractive) return part;
    const { grow = 0, feather = 0 } = part.parameters ?? {};
    if (grow >= edge.grow && feather >= edge.feather) return part;
    changed = true;
    return {
      ...part,
      parameters: {
        ...part.parameters,
        grow: Math.max(grow, edge.grow),
        feather: Math.max(feather, edge.feather),
      },
    };
  });
  return changed ? covered : parts;
}
