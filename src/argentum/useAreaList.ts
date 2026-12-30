/**
 * What the Masks panel reads and writes in place of the edit's `masks`: the
 * masks and the removals as one list, and which of the two lists a selected
 * row is in. The panel's own handlers work on either without knowing. Ours.
 */

import { useCallback, useMemo } from 'react';
import { Panel } from '../components/ui/AppProperties';
import { useEditorActions } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import type { Adjustments } from '../utils/adjustments';
import { splitView, viewOf, type AreaItem } from './removals';

const shown = (adjustments: Adjustments): Adjustments => ({ ...adjustments, masks: viewOf(adjustments) });

/** Whether the canvas is on a removal: its parts are a patch's. */
const onRemoval = (panel: Panel | null) => panel === Panel.Ai;

export function useAreaList() {
  const { setAdjustments: write } = useEditorActions();
  const adjustments = useEditorStore((s) => s.adjustments);
  const setEditor = useEditorStore((s) => s.setEditor);
  const panel = useUIStore((s) => s.activePanel);
  const removal = onRemoval(panel);
  const containerId = useEditorStore((s) => (removal ? s.activeAiPatchContainerId : s.activeMaskContainerId));
  const subId = useEditorStore((s) => (removal ? s.activeAiSubMaskId : s.activeMaskId));
  const view = useMemo(() => shown(adjustments), [adjustments]);

  const setAdjustments = useCallback(
    (update: Partial<Adjustments> | ((prev: Adjustments) => Adjustments), ownStep?: boolean) =>
      write((prev: Adjustments) => {
        const before = shown(prev);
        const next = typeof update === 'function' ? update(before) : { ...before, ...update };
        return next === before ? prev : { ...next, ...splitView(next.masks as AreaItem[], prev) };
      }, ownStep),
    [write],
  );

  const selectContainer = useCallback(
    (id: string | null) => {
      const isRemoval = !!id && viewOf(useEditorStore.getState().adjustments).some((r) => r.id === id && r.agRemove);
      setEditor(
        isRemoval
          ? { activeAiPatchContainerId: id, activeMaskContainerId: null, activeMaskId: null }
          : { activeMaskContainerId: id, activeAiPatchContainerId: null, activeAiSubMaskId: null },
      );
      useUIStore.getState().setPanel(isRemoval ? Panel.Ai : Panel.Masks);
    },
    [setEditor],
  );

  const selectSubMask = useCallback(
    (id: string | null) =>
      setEditor(onRemoval(useUIStore.getState().activePanel) ? { activeAiSubMaskId: id } : { activeMaskId: id }),
    [setEditor],
  );

  return { view, setAdjustments, containerId, subId, selectContainer, selectSubMask };
}
