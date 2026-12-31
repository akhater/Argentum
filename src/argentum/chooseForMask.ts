/** Adjust, Remove or Put it back on a selection: the edit changes in one step and the result is selected. Ours. */

import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import type { Adjustments } from '../utils/adjustments';
import { isDrawn, linkedRemoval, putBack, switchToAdjust, switchToRemove, type Switched } from './removals';

export function chooseForMask(
  id: string,
  to: 'adjust' | 'remove' | 'putBack',
  setAdjustments: (update: (prev: Adjustments) => Adjustments, ownStep?: boolean) => void,
): { id: string; removal?: string; drawn: boolean } | null {
  const { adjustments, setEditor } = useEditorStore.getState();
  const choose = { adjust: switchToAdjust, remove: switchToRemove, putBack };
  const made: Switched | null = choose[to](adjustments, id);
  if (!made) return null;
  const { id: now, masks, aiPatches } = made;
  setAdjustments((prev) => ({ ...prev, masks, aiPatches }), true);
  setEditor({
    activeMaskContainerId: now,
    activeMaskId: null,
    activeAiPatchContainerId: null,
    activeAiSubMaskId: null,
  });
  useUIStore.getState().setPanel(Panel.Masks);
  const row = masks.find((mask) => mask.id === now);
  return { id: now, removal: linkedRemoval(aiPatches, now)?.id, drawn: isDrawn(row?.subMasks ?? []) };
}
