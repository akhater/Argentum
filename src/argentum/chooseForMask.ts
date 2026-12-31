/** Adjust, Remove or Put it back on a selection: the edit changes in one step and the result is selected. Ours. */

import { useCallback } from 'react';
import { Panel } from '../components/ui/AppProperties';
import { useEditorActions } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import type { Adjustments } from '../utils/adjustments';
import type { Edge } from './removalEdge';
import { isDrawn, linkedRemoval, putBack, switchToAdjust, switchToRemove, type Switched } from './removals';

type Choice = 'adjust' | 'remove' | 'putBack';

/**
 * The writer is taken here: what is chosen is the saved edit's two lists, and the Masks list's own
 * writer (useAreaList.ts) would read them as its rows and drop every removal.
 */
export function useChooseForMask() {
  const { setAdjustments } = useEditorActions();
  return useCallback(
    (id: string, to: Choice, edge?: Edge) => chooseForMask(id, to, setAdjustments, edge),
    [setAdjustments],
  );
}

function chooseForMask(
  id: string,
  to: Choice,
  setAdjustments: (update: (prev: Adjustments) => Adjustments, ownStep?: boolean) => void,
  edge?: Edge,
): { id: string; removal?: string; drawn: boolean } | null {
  const { adjustments, setEditor } = useEditorStore.getState();
  const choose = { adjust: switchToAdjust, remove: switchToRemove, putBack };
  const made: Switched | null = choose[to](adjustments, id, edge);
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
