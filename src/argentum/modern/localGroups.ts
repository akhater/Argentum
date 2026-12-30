/**
 * The Local tab's two groups: Masks (areas) and Retouch (brushes). Each is its
 * own panel as before, so the keys and the canvas do not change; the tab goes
 * back to the one last shown, for the session. Ours.
 */

import { Panel } from '../../components/ui/AppProperties';
import { useEditorStore } from '../../store/useEditorStore';
import { useUIStore } from '../../store/useUIStore';
import type { AiPatch } from '../../utils/adjustments';
import { isBrushPatch } from '../removals';

/**
 * The group a panel is: a removal is picked from the Masks list but edited the
 * way patches are, so Panel.Ai with one selected is still Masks.
 */
export const groupOf = (panel: Panel | null, patchId: string | null, patches: ReadonlyArray<AiPatch> = []) => {
  const patch = panel === Panel.Ai ? patches.find((candidate) => candidate.id === patchId) : undefined;
  return panel === Panel.Ai && !(patch && !isBrushPatch(patch)) ? Panel.Ai : Panel.Masks;
};

/** The shown group of the Local tab, as the panel that lists it. */
export const useLocalGroup = (): Panel => {
  const panel = useUIStore((s) => s.activePanel);
  const patchId = useEditorStore((s) => s.activeAiPatchContainerId);
  const patches = useEditorStore((s) => s.adjustments.aiPatches);
  return groupOf(panel, patchId, patches);
};

/** Shows a group: Retouch lets go of a selected removal, which Masks lists. */
export const openGroup = (panel: Panel.Masks | Panel.Ai) => {
  const { activeAiPatchContainerId: id, adjustments, setEditor } = useEditorStore.getState();
  const patch = adjustments.aiPatches?.find((candidate) => candidate.id === id);
  if (panel === Panel.Ai && patch && !isBrushPatch(patch)) {
    setEditor({ activeAiPatchContainerId: null, activeAiSubMaskId: null });
  }
  useUIStore.getState().setPanel(panel);
};

let last: Panel = Panel.Masks;

useUIStore.subscribe((state) => {
  if (state.activePanel === Panel.Masks || state.activePanel === Panel.Ai) last = state.activePanel;
});

export const localPanel = (): Panel => last;

/**
 * Undo, Redo or a delete can move the selected row between `masks` and
 * `aiPatches`; the selection goes with it, so the Masks list stays shown.
 */
useEditorStore.subscribe((state, prev) => {
  if (state.adjustments === prev.adjustments) return;
  const panel = useUIStore.getState().activePanel;
  const removal = panel === Panel.Ai;
  const id = removal ? state.activeAiPatchContainerId : state.activeMaskContainerId;
  if ((!removal && panel !== Panel.Masks) || !id) return;
  const inMasks = (edit: typeof state.adjustments) => !!edit.masks?.some((mask) => mask.id === id);
  const asRemoval = (edit: typeof state.adjustments) =>
    !!edit.aiPatches?.some((patch) => patch.id === id && !isBrushPatch(patch));
  if (removal ? !asRemoval(prev.adjustments) || asRemoval(state.adjustments) : !inMasks(prev.adjustments)) return;
  if (inMasks(state.adjustments) && removal) {
    state.setEditor({ activeMaskContainerId: id, activeAiPatchContainerId: null, activeAiSubMaskId: null });
  } else if (!inMasks(state.adjustments) && asRemoval(state.adjustments)) {
    state.setEditor({ activeAiPatchContainerId: id, activeMaskContainerId: null, activeMaskId: null });
    useUIStore.getState().setPanel(Panel.Ai);
    return;
  } else if (!removal) return;
  else state.setEditor({ activeAiPatchContainerId: null, activeAiSubMaskId: null });
  useUIStore.getState().setPanel(Panel.Masks);
});
