/**
 * The built-in fill that choosing Remove starts is part of that choice in the
 * History: one Undo takes back both, and no step is left showing a fill that
 * is still running. Ours.
 */

import { useEditorStore } from '../store/useEditorStore';
import type { Adjustments, AiPatch } from '../utils/adjustments';
import { showInItsStep } from './historyOnRelease';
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

/** The result, or nothing when it failed: into the edit shown and every step taken while it ran. */
export function fillEnded(id: string, result: Partial<AiPatch>) {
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
}
