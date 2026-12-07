/**
 * Asks for the next photo, in the direction the user is going, to be decoded ahead of the arrow key
 * (`mods/preload.rs` says when Rust declines). Ours.
 *
 * It asks once the open photo has shown its first frame and the edit has stayed still for
 * `PRELOAD_QUIET_MS`, so a slider drag is never shared with a decode.
 */
// RapidRAW 9aae4523: src/hooks/useImagePreloader.ts (one photo ahead here, after a quiet moment)
import { useEffect, useRef } from 'react';
import { computeSortedLibrary } from '../hooks/useSortedLibrary';
import { useEditorStore } from '../store/useEditorStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { ag } from './ag';
import { stepFrom } from './nearestPhoto';

/** How long the edit stays still after the first frame before the next photo is decoded. */
export const PRELOAD_QUIET_MS = 500;

/** Which way a step from `previous` to `path` went through `list` (wrapping), else `direction` as it was. */
export function directionOfTravel(
  list: readonly string[],
  previous: string | null,
  path: string,
  direction: 1 | -1,
): 1 | -1 {
  if (previous === null || !list.includes(previous)) return direction;
  if (stepFrom(list, [], previous, 1) === path) return 1;
  if (stepFrom(list, [], previous, -1) === path) return -1;
  return direction;
}

const sortedPaths = () =>
  computeSortedLibrary(useLibraryStore.getState(), useSettingsStore.getState()).map((image) => image.path);

export function usePreloadNext() {
  const path = useEditorStore((s) => (s.selectedImage?.isReady ? s.selectedImage.path : null));
  const firstFrame = useEditorStore((s) => s.hasRenderedFirstFrame);
  const adjustments = useEditorStore((s) => s.adjustments);
  const inEditor = useUIStore((s) => s.activeView === 'editor');
  const travel = useRef<{ path: string | null; direction: 1 | -1 }>({ path: null, direction: 1 });

  useEffect(() => {
    if (!path || travel.current.path === path) return;
    const direction = directionOfTravel(sortedPaths(), travel.current.path, path, travel.current.direction);
    travel.current = { path, direction };
  }, [path]);

  useEffect(() => {
    if (!path || !firstFrame || !inEditor) return;
    const timer = setTimeout(() => {
      const next = stepFrom(sortedPaths(), [], path, travel.current.direction);
      if (next && next !== path) ag('preload_next', { path: next }).catch((err) => console.warn('Preload:', err));
    }, PRELOAD_QUIET_MS);
    return () => clearTimeout(timer);
  }, [path, firstFrame, inEditor, adjustments]);
}
