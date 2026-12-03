// RapidRAW 7af29d6f: src/components/panel/Filmstrip.tsx `requestRenderedThumbnails`.
/**
 * The photos in the filmstrip's rendered range (inclusive) with no thumbnail yet.
 * The filmstrip asks for these when its cells render and again when its list
 * changes: a virtual copy or a panorama added inside the rendered range renders
 * no new cell, so it would otherwise wait for an edit to get a thumbnail.
 */
export function missingThumbnails(
  imageList: readonly { path: string }[],
  range: { start: number; stop: number } | null,
  cached: Readonly<Record<string, unknown>>,
): string[] {
  if (!range) return [];
  const missing: string[] = [];
  for (let i = range.start; i <= range.stop; i++) {
    const image = imageList[i];
    if (image && !cached[image.path]) missing.push(image.path);
  }
  return missing;
}
