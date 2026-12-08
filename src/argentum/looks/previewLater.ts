/** A look's preview after the pointer's rest (both look lists). Ours. */

import { useEditorStore } from '../../store/useEditorStore';

const openPath = () => useEditorStore.getState().selectedImage?.path;

/**
 * Runs `show` after `ms`, unless another photo has opened by then: its edit is
 * not the one pointed at. Returns the timer, for clearTimeout.
 */
export function previewLater(show: () => void, ms: number): number {
  const photo = openPath();
  return window.setTimeout(() => {
    if (openPath() === photo) show();
  }, ms);
}
