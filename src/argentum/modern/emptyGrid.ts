/**
 * What the grid shows when it has no photo to show.
 *
 * Every empty grid with no search and no shown filter used to say "No images
 * found that match your filter": a folder still loading, and a folder with no
 * photos at all, read as if a filter hid them.
 */

export type EmptyGrid = 'loading' | 'noSearchResults' | 'filtersHideAll' | 'emptyFolder' | 'noMatch';

export interface EmptyGridState {
  isLoading: boolean;
  hasSearch: boolean;
  hasShownFilters: boolean;
  /** Photos in the folder before any search or filter. */
  unfilteredCount: number;
}

// RapidRAW 8e84c0aa3: src/components/panel/MainLibrary.tsx (loading and empty-folder views)
export function emptyGrid(s: EmptyGridState): EmptyGrid {
  if (s.isLoading) return 'loading';
  if (s.hasSearch) return 'noSearchResults';
  if (s.hasShownFilters) return 'filtersHideAll';
  if (s.unfilteredCount === 0) return 'emptyFolder';
  return 'noMatch';
}
