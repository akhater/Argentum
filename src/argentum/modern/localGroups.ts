/**
 * The Selective tab's three groups: Masks makes and edits selections, Adjust
 * moves a selection's sliders, Retouch fills it in or paints by hand. The canvas
 * still works off the panel (Panel.Masks on a mask, Panel.Ai on a patch), so the
 * group is kept here and the panel follows what is picked. Ours.
 */

import { create } from 'zustand';
import { Panel } from '../../components/ui/AppProperties';
import { useEditorStore } from '../../store/useEditorStore';
import { useUIStore } from '../../store/useUIStore';
import { isBrushPatch } from '../removals';

export type Group = 'masks' | 'adjust' | 'retouch';

/** The group shown, for the session. */
export const useSelectiveGroup = create<{ group: Group }>(() => ({ group: 'masks' }));

const patchIn = (id: string | null) =>
  id ? useEditorStore.getState().adjustments.aiPatches?.find((candidate) => candidate.id === id) : undefined;

/** Shows a group. A picked selection stays picked; a by-hand edit is Retouch's alone. */
export const openGroup = (group: Group) => {
  const { activeAiPatchContainerId: patchId, activeMaskContainerId: maskId, setEditor } = useEditorStore.getState();
  const patch = patchIn(patchId);
  const byHand = !!patch && isBrushPatch(patch);
  if (byHand && group !== 'retouch') setEditor({ activeAiPatchContainerId: null, activeAiSubMaskId: null });
  // Adjust works on the whole selection, not one of its parts.
  if (group === 'adjust') setEditor({ activeMaskId: null, activeAiSubMaskId: null });
  useSelectiveGroup.setState({ group });
  const removal = !!patch && !byHand;
  const panel = removal || (group === 'retouch' && (byHand || !maskId)) ? Panel.Ai : Panel.Masks;
  useUIStore.getState().setPanel(panel);
};

/** The tab itself: back on the group last shown. */
export const openSelective = () => openGroup(useSelectiveGroup.getState().group);

/** Picks a by-hand edit, on the panel that paints it. */
export const pickByHand = (id: string) => {
  useEditorStore.getState().setEditor({
    activeAiPatchContainerId: id,
    activeAiSubMaskId: null,
    activeMaskContainerId: null,
    activeMaskId: null,
  });
  useUIStore.getState().setPanel(Panel.Ai);
};

/**
 * Undo, Redo or a delete can move the selected row between `masks` and
 * `aiPatches`; the selection goes with it.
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
