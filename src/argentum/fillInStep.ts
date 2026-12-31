/**
 * A fill is one History step, and that it is running is never one. The fill that
 * choosing Remove starts is part of that choice's step; one started on a patch
 * already there makes its step when its result arrives. Either way one Undo takes
 * it back, and no step is left showing a fill that is still running. Ours.
 */

import { useEditorStore } from '../store/useEditorStore';
import type { Adjustments, AiPatch } from '../utils/adjustments';
import { debouncedSetHistory, showInItsStep } from './historyOnRelease';
import { applyToPhoto } from './lateEdit';
import { stillOpen } from './stillOpen';
import { historyNames, keepNames } from './layout/historyNames';

const changed = (edit: Adjustments, id: string, change: Partial<AiPatch>): Adjustments => ({
  ...edit,
  aiPatches: edit.aiPatches.map((patch) => (patch.id === id ? { ...patch, ...change } : patch)),
});

/** The patch shows as running, in the step that holds it. */
export function fillStarted(id: string, change: Partial<AiPatch> = {}) {
  const running = { ...change, isLoading: true, agStale: undefined };
  showInItsStep(changed(useEditorStore.getState().adjustments, id, running));
}

/** The words of a described fill not run yet, kept on the patch in the step that made it. */
export function promptInStep(id: string, prompt: string) {
  showInItsStep(changed(useEditorStore.getState().adjustments, id, { prompt }));
}

/** The patch shows as running, in no step: a change still waiting is recorded first. */
export function fillRunning(id: string, change: Partial<AiPatch> = {}) {
  debouncedSetHistory.flush();
  const running = { ...change, isLoading: true, agStale: undefined };
  useEditorStore.setState({ adjustments: changed(useEditorStore.getState().adjustments, id, running) });
}

/**
 * The result, or nothing when it failed: into the edit shown and every step taken while it ran.
 * `ownStep` records the edit shown as a step when no step holds it yet (fillRunning).
 */
export function fillEnded(id: string, result: Partial<AiPatch>, ownStep = false) {
  const { adjustments, history } = useEditorStore.getState();
  const settled = (edit: Adjustments) =>
    edit.aiPatches?.some((patch) => patch.id === id && patch.isLoading)
      ? changed(edit, id, { ...result, isLoading: false })
      : edit;
  const steps = history.map(settled);
  const at = history.indexOf(adjustments);
  const shown = at < 0 ? settled(adjustments) : steps[at];
  // Each step keeps its own name in the History.
  steps.forEach((step, i) => step !== history[i] && keepNames([step], [historyNames(history)[i]]));
  useEditorStore.setState({ adjustments: shown, history: steps });
  if (ownStep && at < 0 && shown !== adjustments) useEditorStore.getState().pushHistory(shown);
}

/**
 * A fill's result, or nothing when it failed: on the open photo through
 * fillEnded, on a photo since left as a change to its saved edit.
 */
export function settleFill(
  path: string,
  id: string,
  change: (patch: AiPatch) => Partial<AiPatch>,
  setAdjustments: Parameters<typeof applyToPhoto>[2],
  ownStep = false,
) {
  const found = (edit: Adjustments) => edit.aiPatches?.find((patch) => patch.id === id);
  if (stillOpen(path)) {
    const patch = found(useEditorStore.getState().adjustments);
    if (patch) fillEnded(id, change(patch), ownStep);
    return;
  }
  applyToPhoto(
    path,
    (prev) => {
      const patch = found(prev);
      return patch ? changed(prev, id, { ...change(patch), isLoading: false }) : prev;
    },
    setAdjustments,
  );
}
