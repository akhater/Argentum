/**
 * What a failed background load does when a photo was opened from the edit cache.
 *
 * A photo opened from the cache shows at once while the full image loads
 * behind it. When that load failed, 1.6.6 marked the editor ready even if
 * another photo had been opened since (that photo then rendered before its
 * own image was loaded), and a cancelled load left the photo never ready.
 */

export interface CachedOpenFailure {
  /** Mark the editor ready to render the photo still open. */
  markReady: boolean;
  /** Report the error: a cancellation is expected and stays quiet. */
  report: boolean;
}

// RapidRAW 8e84c0aa3: src/hooks/useAppNavigation.ts (cache-hit load_image catch)
export function cachedOpenFailure(error: unknown, loadedPath: string, openPath: string | null): CachedOpenFailure {
  if (openPath !== loadedPath) return { markReady: false, report: false };
  return { markReady: true, report: !String(error).includes('cancelled') };
}
