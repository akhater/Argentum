/**
 * Which handler a key press belongs to, so one press does one thing.
 *
 * The app's shortcuts listen on the window (hooks/useKeyboardShortcuts.ts). A
 * key that a text box, a menu or a drag has already acted on must stop before
 * it gets there, and a shortcut about the open photo must not run in the
 * Library, where the photo's mask or Crop state is still set but not shown.
 * Ported from RapidRAW 442a9227 and 8e84c0aa3; each use names its source.
 */

import { Panel } from '../components/ui/AppProperties';

/** Enter confirms and Escape reverts a typed value: both are the text box's, never a shortcut. */
export const TYPED_VALUE_KEYS: readonly string[] = ['Enter', 'Escape'];

/** The part of a keyboard event this module reads or stops. */
type ClaimableKey = Pick<KeyboardEvent, 'key' | 'stopPropagation'>;

/**
 * Stops `e` here when it is one of `keys` and this handler acts on it (`owns`),
 * so the window's shortcuts never see it. True when it was stopped.
 */
// RapidRAW 442a9227: src/components/ui/Slider.tsx, src/components/panel/right/CropPanel.tsx (stopPropagation)
export function claimKey(e: ClaimableKey, keys: readonly string[], owns = true): boolean {
  if (!owns || !keys.includes(e.key)) return false;
  e.stopPropagation();
  return true;
}

/**
 * Escape and Enter finish Crop only in the editor; in the Library Escape goes on to
 * the Library's own Escape and Enter opens the photo.
 */
// RapidRAW 8e84c0aa3: src/hooks/useKeyboardShortcuts.ts (Escape's Crop branch gated on the editor)
export function keyFinishesCrop(activeView: string, activePanel: Panel | null): boolean {
  return activeView === 'editor' && activePanel === Panel.Crop;
}

/** The editor state the Delete shortcuts read. */
interface MaskSelection {
  activeMaskContainerId?: string | null;
  activeAiPatchContainerId?: string | null;
}

/**
 * Delete removes the selected mask or AI patch only in the editor, where it is
 * shown; in the Library it deletes the selected files.
 */
// RapidRAW 8e84c0aa3: src/hooks/useKeyboardShortcuts.ts (delete_selected and the mask Delete gated on the editor)
export function deleteRemovesMask(activeView: string, editor: MaskSelection): boolean {
  return activeView === 'editor' && (!!editor.activeMaskContainerId || !!editor.activeAiPatchContainerId);
}
