/**
 * Changes one mask's adjustments inside the photo's adjustments.
 *
 * The mask panel used to compute a mask's new adjustments from the copy it was
 * rendered with, so two changes made before the next render (a slider and an
 * eye toggle, say) started from the same old copy and the second dropped the
 * first. Applied inside the editor's functional `setAdjustments`, this reads
 * the latest mask each time instead.
 */

import type { Adjustments, MaskAdjustments } from '../utils/adjustments';

export type MaskAdjustmentsUpdate = MaskAdjustments | ((current: MaskAdjustments) => MaskAdjustments);

// RapidRAW f3e9fe4f1: src/components/panel/right/MasksPanel.tsx (setMaskContainerAdjustments)
export function withMaskAdjustments(
  prev: Adjustments,
  containerId: string,
  update: MaskAdjustmentsUpdate,
): Adjustments {
  return {
    ...prev,
    masks: prev.masks.map((m) =>
      m.id === containerId ? { ...m, adjustments: typeof update === 'function' ? update(m.adjustments) : update } : m,
    ),
  };
}
