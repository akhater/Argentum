// A part added to an inverted mask acts on the mask as it is shown.
// RAWmakase 5d0dbd4f4: crates/rawmakase-model/src/model/masks.rs
// (`MaskGroup::add_component` folds the mask's inversion into its parts first).
//
// The renderer combines a mask's parts and then applies the mask's Invert
// (`mask_generation.rs`, `generate_mask_bitmap`), so on an inverted mask a new
// Add part grew the hidden selection and shrank the one on screen. Rather than
// rewrite the parts already there, the new part is stored translated: with C
// the parts combined and 1 - C the mask shown,
//   shown Add p        max(1 - C, p) = 1 - min(C, 1 - p)  -> Intersect, inverted
//   shown Intersect p  min(1 - C, p) = 1 - max(C, 1 - p)  -> Add, inverted
//   shown Subtract p   min(1 - C, 1 - p) = 1 - max(C, p)  -> Add
// Add and Intersect are exact at the part's full opacity; Subtract takes the
// smaller of the two on a soft edge, where a plain Subtract takes the difference.
// Edits already saved are never translated, so they render as they did.
import { SubMask, SubMaskMode } from '../components/panel/right/Masks';

const AS_SHOWN: Record<SubMaskMode, { mode: SubMaskMode; flip: boolean }> = {
  [SubMaskMode.Additive]: { mode: SubMaskMode.Intersect, flip: true },
  [SubMaskMode.Intersect]: { mode: SubMaskMode.Additive, flip: true },
  [SubMaskMode.Subtractive]: { mode: SubMaskMode.Additive, flip: false },
};

/** The mask a part is added to: whether it is inverted, and the parts it holds. */
interface Target {
  invert: boolean;
  subMasks: ReadonlyArray<SubMask>;
}

/**
 * `part` as it is stored when added after the last of `target`'s parts, so it
 * acts on the mask as shown. Unchanged unless the mask is inverted and already
 * holds a part (an empty mask shows nothing to act on, as in RAWmakase).
 */
export function partAsShown<T extends SubMask>(part: T, target: Target): T {
  if (!target.invert || target.subMasks.length === 0) return part;
  const { mode, flip } = AS_SHOWN[part.mode];
  return { ...part, mode, invert: flip ? !part.invert : part.invert };
}

/**
 * `subMasks` with `part` put at `insertIndex` (or after the last when it is
 * negative or past the end). Only a part put after the last is translated
 * (`partAsShown`): one dropped between parts takes its place among them.
 */
export function withPartAdded<T extends SubMask>(target: Target, part: T, insertIndex: number = -1): Array<SubMask> {
  const parts = [...target.subMasks];
  if (insertIndex >= 0 && insertIndex < parts.length) {
    parts.splice(insertIndex, 0, part);
  } else {
    parts.push(partAsShown(part, target));
  }
  return parts;
}
