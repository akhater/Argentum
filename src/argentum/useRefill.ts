/**
 * A removal whose selection changed is filled again by itself when the fill is
 * the built-in one. A described fill is slow and waits for its button
 * (RemoveControls.tsx). Ours.
 */

import { useEffect } from 'react';
import { useAiMasking } from '../hooks/useAiMasking';
import { useEditorStore } from '../store/useEditorStore';
import type { AiPatch } from '../utils/adjustments';
import { canRemove, isDrawn } from './removals';

/** Long enough that the strokes of one drag ask once. */
const SETTLED_MS = 400;

export const needsRefill = (patch: AiPatch): boolean =>
  !!patch.agStale && !patch.isLoading && !patch.prompt?.trim() && canRemove(patch.subMasks) && isDrawn(patch.subMasks);

export function useRefill(): void {
  const { handleGenerativeReplace } = useAiMasking();
  const patches = useEditorStore((s) => s.adjustments.aiPatches);
  const dragging = useEditorStore((s) => s.isSliderDragging);

  useEffect(() => {
    const stale = patches?.filter(needsRefill) ?? [];
    if (dragging || stale.length === 0) return;
    // Part of the step that changed the selection, so one Undo takes back both.
    const timer = setTimeout(
      () => stale.forEach((patch) => handleGenerativeReplace(patch.id, '', true, true)),
      SETTLED_MS,
    );
    return () => clearTimeout(timer);
  }, [patches, dragging, handleGenerativeReplace]);
}
