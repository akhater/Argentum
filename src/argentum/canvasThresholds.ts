/**
 * Canvas thresholds as distances on screen.
 *
 * The editor's canvas measures pointer moves in its stage units (the fitted
 * photo before zoom) or in the photo's own pixels. Thresholds written as plain
 * numbers there grow on screen with the zoom: at 8x a 10-unit minimum is
 * 80 screen px, so a small radial or linear mask drawn while zoomed in snapped
 * back to its default size, brush points were spaced too far apart, and drags
 * needed a long pull to start. These convert a screen distance instead.
 */

/** `screenPx` on screen, in stage units at `zoom`. */
// RapidRAW dc4032588: src/components/panel/editor/ImageCanvas.tsx (thresholds divided by effectiveZoomScale)
export function screenToStagePx(screenPx: number, zoom: number): number {
  return screenPx / zoom;
}

/** `screenPx` on screen, in the photo's own pixels, with the photo fitted at `renderScale` and zoomed by `zoom`. */
// RapidRAW dc4032588: src/components/panel/editor/ImageCanvas.tsx (`screenThreshold / (scale * effectiveZoomScale)`)
export function screenToImagePx(screenPx: number, renderScale: number, zoom: number): number {
  return screenPx / (renderScale * zoom);
}
