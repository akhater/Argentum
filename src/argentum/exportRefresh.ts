// RapidRAW c36604d3: src/hooks/useTauriListeners.ts `refreshAfterExport`.
import type { ExportState } from '../components/ui/ExportImportProperties';
import { isInFolder } from './fileOps';

/**
 * Whether an export that just ended wrote into the folder on show, so the library lists the new files:
 * it went to that folder or one inside it (a one-photo export names a file there), or beside the
 * originals, which are the folder's photos.
 */
export function exportWroteInto(
  exportState: Pick<ExportState, 'destination' | 'isOriginalFolder'>,
  shownFolder: string | null,
): boolean {
  if (!shownFolder) return false;
  if (exportState.isOriginalFolder) return true;
  return !!exportState.destination && isInFolder(exportState.destination, shownFolder);
}
