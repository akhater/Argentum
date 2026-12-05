/**
 * The key held during a slider drag to swap the photo for a view of what the
 * slider is doing: the clipping views (useThresholdPreview.ts) and the
 * sharpening masks (sharpenSettings.ts). Ours.
 *
 * Lightroom and RAWmakase hold Alt (Option). Here Alt and Shift on a slider
 * already mean fine adjustment, so it is Ctrl on Windows and Linux. On macOS it
 * is Cmd: Ctrl-click there is the secondary click, which opens the context menu
 * instead of starting a drag. Ctrl is accepted on macOS too, and Cmd's key
 * (the Windows key) elsewhere, so one test serves every platform.
 */
export function holdsViewKey(e: { readonly ctrlKey: boolean; readonly metaKey: boolean }): boolean {
  return e.ctrlKey || e.metaKey;
}
