/**
 * Which handler a key press belongs to, so one press does one thing.
 *
 * The app's shortcuts listen on the window (hooks/useKeyboardShortcuts.ts). A
 * key that a text box, a menu or a drag has already acted on must stop before
 * it gets there, and a shortcut about the open photo must not run in the
 * Library, where the photo's mask or Crop state is still set but not shown.
 * Ported from RapidRAW 442a9227 and 8e84c0aa3; each use names its source.
 */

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
