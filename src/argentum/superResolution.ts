export const SUPER_RESOLUTION_OPEN_EVENT = 'argentum:open-super-resolution';

/** What opens the Enhance window: its photos, and whether Denoise starts ticked. */
export interface EnhanceRequest {
  paths: string[];
  denoise?: boolean;
}

/** Open Enhance on `paths`; `denoise` ticks Denoise, as Detail's and the menu's Denoise… do. */
export function openSuperResolution(paths: string[], { denoise = false }: { denoise?: boolean } = {}) {
  if (paths.length === 0) return;
  window.dispatchEvent(
    new CustomEvent<EnhanceRequest>(SUPER_RESOLUTION_OPEN_EVENT, {
      detail: { paths, denoise },
    }),
  );
}

/**
 * What Enhance works on: the open photo, or every photo selected in the grid.
 * None when the grid has nothing selected.
 */
export function enhanceTargets(openPhotoPath: string | null | undefined, gridSelection: readonly string[]): string[] {
  return openPhotoPath ? [openPhotoPath] : [...gridSelection];
}
