/**
 * Whether a Crop-view (uncropped) preview that just came back may be shown.
 *
 * Previews are requested while sliders move and answered out of order, and the
 * photo can change while one is on its way. Only the newest answer for the
 * photo still open is shown: an older job, an empty answer, or one for the
 * photo open before would put the wrong picture under the crop frame.
 */

export interface UncroppedPreviewAnswer {
  jobId: number;
  latestShownJobId: number;
  preview: string | null | undefined;
  requestedPath: string;
  openPath: string | null | undefined;
}

// RapidRAW 346a49eab: src/hooks/useImageProcessing.ts (path and empty-buffer checks)
export function showUncroppedPreview(a: UncroppedPreviewAnswer): boolean {
  return a.jobId >= a.latestShownJobId && !!a.preview && a.openPath === a.requestedPath;
}
