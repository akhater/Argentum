// How the library orders photos by file name.
// RapidRAW 9d3f0d1e: src/hooks/useSortedLibrary.ts. Digits read as numbers, so IMG_2 sorts before
// IMG_10; names the numeric order calls equal (IMG_01, IMG_1) still get a fixed order.
const nameCollator = new Intl.Collator(undefined, { numeric: true });

export function fileNameOf(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

export function compareFileNames(a: string, b: string): number {
  return nameCollator.compare(a, b) || a.localeCompare(b);
}
