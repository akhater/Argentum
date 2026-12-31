/** Adjust, Remove or Put it back on a selection: the edit changes in one step and the result is selected. Ours. */

import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import type { Adjustments } from '../utils/adjustments';
import { isDrawn, putBack, switchToAdjust, switchToRemove, type Switched } from './removals';

export function chooseForMask(
  id: string,
  to: 'adjust' | 'remove' | 'putBack',
  setAdjustments: (update: (prev: Adjustments) => Adjustments, ownStep?: boolean) => void,
): { id: string; drawn: boolean } | null {
  const { adjustments, setEditor } = useEditorStore.getState();
  const choose = { adjust: switchToAdjust, remove: switchToRemove, putBack };
  const made: Switched | null = choose[to](adjustments, id);
  if (!made) return null;
  const { id: now, masks, aiPatches } = made;
  setAdjustments((prev) => ({ ...prev, masks, aiPatches }), true);
  setEditor(
    to === 'remove'
      ? { activeAiPatchContainerId: now, activeAiSubMaskId: null, activeMaskContainerId: null, activeMaskId: null }
      : { activeMaskContainerId: now, activeMaskId: null, activeAiPatchContainerId: null, activeAiSubMaskId: null },
  );
  useUIStore.getState().setPanel(to === 'remove' ? Panel.Ai : Panel.Masks);
  const row = to === 'remove' ? aiPatches.find((p) => p.id === now) : masks.find((m) => m.id === now);
  return { id: now, drawn: isDrawn(row?.subMasks ?? []) };
}
