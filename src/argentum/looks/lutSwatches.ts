/**
 * The regular list's LUT swatches (LooksPanel.tsx `useSwatches`) when the LUT
 * list is read again: an import, a move, a removal. A swatch is asked for once
 * per photo by the LUT's path, but a file can change under the same path:
 * remove X.cube and import another X.cube. So every LUT asked for is asked for
 * again; a listed one keeps its old swatch until its new one comes (as
 * fileSwatches.ts does for a remade file), and one no longer listed loses it.
 * RapidRAW 34781a58b cleared its swatch cache on a reload too.
 */

/** Of the LUTs asked for, which to ask for again and which to drop, now that `listed` is the list. */
export function lutSwatchesAfterReload(
  askedLuts: Iterable<string>,
  listed: ReadonlySet<string>,
): { askAgain: string[]; drop: string[] } {
  const asked = [...askedLuts];
  return { askAgain: asked.filter((path) => listed.has(path)), drop: asked.filter((path) => !listed.has(path)) };
}

/** What generate_lut_previews answers, by LUT. */
export interface LutSwatch {
  path: string;
  thumb: string | null;
}

/** `was` with each answered swatch over the old one; a LUT whose swatch could not be made loses its old one. */
export function withLutSwatches(
  was: Readonly<Record<string, string>>,
  results: readonly LutSwatch[],
): Record<string, string> {
  const next = { ...was };
  for (const r of results) {
    if (r.thumb) next[r.path] = r.thumb;
    else delete next[r.path];
  }
  return next;
}
