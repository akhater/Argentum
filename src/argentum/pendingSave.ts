// The open photo's edit is queued for saving by an idle timer in useImageProcessing (EDIT_QUEUE_AFTER_MS),
// then held by debouncedSave (EDIT_SAVE_AFTER_MS). Leaving the photo inside the idle wait would lose
// the change: the flush finds nothing queued and the timer is then cancelled. Anything about to leave the open
// photo (another photo, another folder, the library, closing the window) calls flushPendingSave first.
//
// The photo's History waits in two more timers (HISTORY_STEP_AFTER_MS, HISTORY_WRITE_AFTER_MS).
// flushPendingWrites is the one list of all four, for closing the window and for anything about
// to copy, move or delete the photo's files.
import { useEditorStore } from '../store/useEditorStore';
import { debouncedSave } from '../hooks/useEditorActions';
import type { Adjustments } from '../utils/adjustments';
import { flushHistoryWrite } from './history/historyKeeper';
import { debouncedSetHistory } from './historyOnRelease';
import { agText } from './locales';
import { SAVE_ANSWER_MS } from './editTimings';
import { savesSettledWithin } from './savesInFlight';

/** What the timer last queued: the photo and the edit it was queued for. */
export interface QueuedEdit {
  path: string;
  adjustments: Adjustments;
}

/**
 * What the idle timer last queued for the open photo. It lives here, not in a component, so that
 * anything about to act on the photo's files can flush it without being handed a ref.
 */
export const queuedEdit: { current: QueuedEdit | null } = { current: null };

/**
 * Queues the open photo's edit if it differs from the one last queued for that same photo, then
 * writes everything queued. The save carries the path the edit was made for, read before anything
 * else opens.
 */
export function flushPendingSave(queued: { current: QueuedEdit | null }): void {
  const { selectedImage, adjustments, previewOverride } = useEditorStore.getState();
  const last = queued.current;
  if (
    selectedImage?.isReady &&
    !previewOverride &&
    last?.path === selectedImage.path &&
    last.adjustments !== adjustments
  ) {
    debouncedSave(selectedImage.path, adjustments);
    queued.current = { path: selectedImage.path, adjustments };
  }
  debouncedSave.flush();
}

/**
 * Sends every write of the open photo that still waits in a timer: its last change (the idle queue,
 * then the save timer) and its History (the step, then the write). In that order: each feeds the next.
 */
export function flushPendingWrites(): void {
  flushPendingSave(queuedEdit);
  debouncedSetHistory.flush();
  flushHistoryWrite();
}

/**
 * Writes what is pending and waits for every save in flight. Await it before a command that reads,
 * copies, moves or deletes a photo's files, its virtual copies' included: the command would take the
 * edit from before the last change, or a write landing afterwards would put a sidecar back where the
 * photo no longer is. Rejects when a save is still going after SAVE_ANSWER_MS: the command is then
 * not sent, and its own error message says why.
 */
export async function savesWritten(): Promise<void> {
  flushPendingWrites();
  if (!(await savesSettledWithin(SAVE_ANSWER_MS))) throw new Error(agText('saveNotAnswered'));
}
