/**
 * Cancelling a crop, as in Lightroom: Escape in the Crop tool puts back the
 * crop, straighten, rotation, flips and perspective the photo had when the tool
 * opened, and leaves the tool. Enter and a double-click inside the crop keep
 * them (cropFinish.ts). Lens corrections stay as they are: they are optics, and
 * the panel can set them itself when it opens.
 *
 * Where the tool opened is noted here, at import, by watching the stores: when
 * Crop opens on a photo, when the photo changes under it, and when the photo's
 * edit is loaded or reset (its History starts again).
 */

import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { ADJUSTMENT_GROUPS, type Adjustments } from '../utils/adjustments';
import { applyCrop } from './cropFinish';
import { keyFinishesCrop } from './keyOwner';

/** What Escape puts back: the photo's geometry groups (as Copy and Paste names them), without lens corrections. */
export const CROP_CANCEL_KEYS: readonly (keyof Adjustments)[] = ADJUSTMENT_GROUPS.geometry
  .filter((group) => group.label !== 'modals.copyPaste.groups.lensCorrection')
  .flatMap((group) => group.keys as (keyof Adjustments)[]);

/** The geometry of an edit, the part Escape puts back. */
export function geometryOf(adjustments: Readonly<Adjustments>): Partial<Adjustments> {
  return Object.fromEntries(CROP_CANCEL_KEYS.map((key) => [key, adjustments[key]])) as Partial<Adjustments>;
}

/** `adjustments` with `geometry` put back; the same object when nothing differs, so no History step is made. */
export function withGeometry(adjustments: Adjustments, geometry: Readonly<Partial<Adjustments>>): Adjustments {
  const differs = CROP_CANCEL_KEYS.some((key) => JSON.stringify(adjustments[key]) !== JSON.stringify(geometry[key]));
  return differs ? { ...adjustments, ...geometry } : adjustments;
}

/** The photo Crop opened on and its geometry then. */
interface CropEntry {
  path: string;
  geometry: Partial<Adjustments>;
}

let entry: CropEntry | null = null;

const cropOpenOn = (): string | null => {
  const { activeView, activePanel } = useUIStore.getState();
  const path = useEditorStore.getState().selectedImage?.path;
  return path && keyFinishesCrop(activeView, activePanel) ? path : null;
};

const noteEntry = () => {
  const path = cropOpenOn();
  entry = path ? { path, geometry: geometryOf(useEditorStore.getState().adjustments) } : null;
};

useUIStore.subscribe((state, prev) => {
  const opened = state.activePanel === Panel.Crop && state.activeView === 'editor';
  const wasOpen = prev.activePanel === Panel.Crop && prev.activeView === 'editor';
  if (opened !== wasOpen) noteEntry();
});

useEditorStore.subscribe((state, prev) => {
  // A new History of one step is a loaded or reset edit (pushHistory always leaves two or more).
  const historyStarted = state.history !== prev.history && state.history.length === 1;
  if (state.selectedImage?.path !== prev.selectedImage?.path || historyStarted) noteEntry();
});

/** Cancels the crop: puts back the geometry the photo had when Crop opened (its own History step) and leaves the tool. */
export function cancelCrop(
  setAdjustments: (change: (prev: Adjustments) => Adjustments, ownStep?: boolean) => void,
): void {
  const before = entry;
  if (before && before.path === useEditorStore.getState().selectedImage?.path) {
    setAdjustments((prev) => withGeometry(prev, before.geometry), true);
  }
  applyCrop();
}
