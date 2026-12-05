/**
 * Which AI patches and mask images the backend already holds, so a preview sends only an id for
 * them. Loading a photo or clearing the session caches empties the backend's copy; a render that
 * was under way then must not mark its patches as held when it finishes, or later previews leave
 * them out and the backend has nothing to put back.
 */

import { invoke } from '@tauri-apps/api/core';
import { useEditorStore } from '../store/useEditorStore';

// RapidRAW 8e84c0aa3: src/utils/backendPayload.ts (sent epoch, resets in flight)
let epoch = 0;
let resetsInFlight = 0;

/** The backend's copy is gone: send everything again. */
export const forgetSentPatches = (): void => {
  epoch += 1;
  useEditorStore.getState().patchesSentToBackend.clear();
};

/** A command that empties the backend's copy, with what was sent forgotten before and after it. */
export const resettingSentPatches = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
  forgetSentPatches();
  resetsInFlight += 1;
  try {
    return await invoke<T>(command, args);
  } finally {
    resetsInFlight -= 1;
    forgetSentPatches();
  }
};

/** Taken as a render is sent; returns the mark to call once it is done, which does nothing after a reset. */
export const markSentLater = (ids: ReadonlySet<string>): (() => void) => {
  const sentAt = epoch;
  return () => {
    if (sentAt !== epoch || resetsInFlight > 0) return;
    const sent = useEditorStore.getState().patchesSentToBackend;
    ids.forEach((id) => sent.add(id));
  };
};
