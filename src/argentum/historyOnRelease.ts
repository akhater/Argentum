/**
 * When a change becomes a History step. Ours.
 *
 * Their editor records a step HISTORY_STEP_AFTER_MS after the last change (debouncedSetHistory,
 * which lived in src/hooks/useEditorActions.ts), whether or not the mouse is
 * still down. So a drag that paused now and then left a step at every pause:
 * eight "LUT Intensity" steps for one drag.
 *
 * While isSliderDragging is on, the step they ask for is held here instead, and
 * letting go records the latest one at once. Their sliders, curves, colour
 * wheels and the crop's pan and wheel-zoom all set that flag, so each of them
 * becomes one step. A change made without a drag (a click, a typed value, a
 * double-click reset) keeps their HISTORY_STEP_AFTER_MS.
 *
 * Undo, redo and a jump in the History record a change still waiting in that
 * delay first, so Undo right after a click or a typed value undoes it rather
 * than the step before, and the first change of a photo can be undone at once.
 *
 * A change that belongs to the step before it (masks moved onto the geometry
 * that step set) is shown through showInItsStep: it takes that step's place,
 * made or still waiting, and is no step of its own.
 *
 * Installed at import by replacing the store's pushHistory, undo, redo and
 * goToHistoryIndex.
 */

import debounce from 'lodash.debounce';
import { useEditorStore } from '../store/useEditorStore';
import type { Adjustments } from '../utils/adjustments';
import { HISTORY_STEP_AFTER_MS } from './editTimings';
import { historyNames, keepNames, stepName } from './layout/historyNames';

const { pushHistory: recordStep, undo, redo, goToHistoryIndex } = useEditorStore.getState();

/** A step asked for, and the photo it belongs to. */
type Asked = { path: string | undefined; adjustments: Adjustments };

/** The change waiting in the HISTORY_STEP_AFTER_MS delay to become a step, if one is. */
let waiting: Asked | null = null;

// The step carries the photo it was asked on: after a switch it is dropped, not pushed onto the new photo.
const stepSoon = debounce(() => {
  const asked = waiting;
  waiting = null;
  if (!asked || useEditorStore.getState().selectedImage?.path !== asked.path) return;
  useEditorStore.getState().pushHistory(asked.adjustments);
}, HISTORY_STEP_AFTER_MS);

/** Their step after a change (HISTORY_STEP_AFTER_MS), moved here from useEditorActions.ts so this module knows one is waiting. */
// RapidRAW 5720d633: src/store/useEditorStore.ts (the debounce moved where undo can flush it)
export const debouncedSetHistory = Object.assign(
  (adjustments: Adjustments) => {
    waiting = { path: useEditorStore.getState().selectedImage?.path, adjustments };
    stepSoon();
  },
  {
    flush: () => stepSoon.flush(),
    cancel: () => {
      waiting = null;
      stepSoon.cancel();
    },
  },
);

/**
 * A whole action (a preset, a paste, Auto, Reset) as a History step of its own: a click still
 * waiting in the delay is recorded first, and the action is recorded at once, so neither joins
 * the other's step.
 */
// RapidRAW caeb9940: src/hooks/useEditorActions.ts (a labelled action flushes before and after)
export function asOwnStep(change: () => void): void {
  debouncedSetHistory.flush();
  change();
  debouncedSetHistory.flush();
}

/** Whether Undo has something to undo: a step behind, or a change not yet a step. */
// RapidRAW 5720d633: src/hooks/useKeyboardShortcuts.ts, useAppContextMenus.ts (undo enabled for a pending edit)
export const canUndo = (state: { historyIndex: number }): boolean => state.historyIndex > 0 || waiting !== null;

/** The latest step asked for during the drag, and the photo it belongs to. */
let held: Asked | null = null;

/**
 * Shows `to` in place of the edit shown, as part of the step that edit is: the step made, held
 * during a drag or still waiting that holds the edit shown holds `to` instead, under the same
 * name. No step is made, and none is asked for.
 */
export function showInItsStep(to: Adjustments): void {
  const { adjustments: from, history, historyIndex } = useEditorStore.getState();
  const isStep = history[historyIndex] === from;
  const toBeStep = waiting?.adjustments === from || held?.adjustments === from;
  if (isStep) keepNames([to], [historyNames(history)[historyIndex]]);
  else if (toBeStep) keepNames([to], [stepName(history[historyIndex], from)]);
  if (waiting?.adjustments === from) waiting = { ...waiting, adjustments: to };
  if (held?.adjustments === from) held = { ...held, adjustments: to };
  useEditorStore.setState({
    adjustments: to,
    ...(isStep && { history: history.map((state, i) => (i === historyIndex ? to : state)) }),
  });
}

// RapidRAW 5720d633: src/store/useEditorStore.ts (undo, redo and history jumps flush the pending step)
const afterPendingStep =
  <A extends unknown[]>(move: (...args: A) => void) =>
  (...args: A) => {
    debouncedSetHistory.flush();
    move(...args);
  };

useEditorStore.setState({
  pushHistory: (adjustments: Adjustments) => {
    const { isSliderDragging, selectedImage } = useEditorStore.getState();
    if (isSliderDragging) {
      held = { path: selectedImage?.path, adjustments };
      return;
    }
    held = null;
    recordStep(adjustments);
  },
  undo: afterPendingStep(undo),
  redo: afterPendingStep(redo),
  goToHistoryIndex: afterPendingStep(goToHistoryIndex),
});

useEditorStore.subscribe((state, prev) => {
  if (!prev.isSliderDragging || state.isSliderDragging) return;
  // A change in the drag's last HISTORY_STEP_AFTER_MS is still waiting in their debounce:
  // recorded now, through the pushHistory above, and newer than anything held.
  debouncedSetHistory.flush();
  // A photo opened mid-drag started a new history; the held step was the old photo's.
  if (held && held.path === state.selectedImage?.path) recordStep(held.adjustments);
  held = null;
});
