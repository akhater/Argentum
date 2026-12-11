export const SUPER_RESOLUTION_OPEN_EVENT = 'argentum:open-super-resolution';

export function openSuperResolution(paths: string[]) {
  if (paths.length === 0) return;
  window.dispatchEvent(
    new CustomEvent<{ paths: string[] }>(SUPER_RESOLUTION_OPEN_EVENT, {
      detail: { paths },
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
