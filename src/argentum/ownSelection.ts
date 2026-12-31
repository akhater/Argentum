/** A part moved out into a selection of its own, right after the one it left. Ours. */

import { SubMaskMode } from '../components/panel/right/Masks';
import { INITIAL_MASK_ADJUSTMENTS, INITIAL_MASK_CONTAINER, type MaskContainer } from '../utils/adjustments';

/**
 * The part keeps its own settings and is added rather than taken away; the new selection changes
 * nothing yet. A selection's only part is already its own.
 */
export function ownSelection(
  masks: ReadonlyArray<MaskContainer>,
  containerId: string,
  partId: string,
  name: string,
): { id: string; masks: MaskContainer[] } | null {
  const from = masks.findIndex((mask) => mask.id === containerId);
  const part = masks[from]?.subMasks.find((candidate) => candidate.id === partId);
  if (!part || masks[from].subMasks.length < 2) return null;
  const made: MaskContainer = {
    ...INITIAL_MASK_CONTAINER,
    adjustments: structuredClone(INITIAL_MASK_ADJUSTMENTS),
    id: crypto.randomUUID(),
    name,
    subMasks: [{ ...part, mode: SubMaskMode.Additive }],
  };
  const next = [...masks];
  next[from] = { ...next[from], subMasks: next[from].subMasks.filter((candidate) => candidate.id !== partId) };
  next.splice(from + 1, 0, made);
  return { id: made.id!, masks: next };
}
