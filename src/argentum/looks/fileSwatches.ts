/**
 * The swatches of the open photo's look files, for the external LUT tool's
 * list (ProviderLooks.tsx). Ours, shaped as the regular list's LUT swatches
 * (LooksPanel.tsx `useSwatches`): the files with no swatch yet go in one
 * generate_lut_previews call, which draws the photo once for all of them.
 *
 * Swatches stay on screen until another photo opens. A file that comes later
 * asks for its own only; a file made again at the same path (Remake) asks
 * again for its own, and its old swatch shows until the new one comes. One
 * call at a time per photo: files that come while one runs, as Preview all
 * makes them, go together in the next.
 */

import type { LookFile } from '../ag.generated';
import type { MadeFile } from './providerLooksStore';

/** What generate_lut_previews answers, by file. */
export interface FileSwatch {
  path: string;
  thumb: string | null;
}

export interface FileSwatches {
  /** The open photo and the files to draw on it now: none while it cannot draw. */
  show: (photo: string | null, files: readonly LookFile[]) => void;
  /** A file the tool made: if it is on screen, its swatch is asked for again. */
  remade: (made: MadeFile) => void;
}

/**
 * `ask` draws the swatches of these files on the open photo; `changed` hears
 * every new set. An answer for another photo, or for a file asked again since,
 * is dropped.
 */
export function fileSwatches(
  ask: (paths: string[]) => Promise<FileSwatch[]>,
  changed: (swatches: Readonly<Record<string, string>>) => void,
): FileSwatches {
  let photo: string | null = null;
  let files: readonly LookFile[] = [];
  let swatches: Record<string, string> = {};
  /** By path, the request that asked for it last. */
  let asked = new Map<string, number>();
  let requests = 0;
  /** The photo's `asked` while its call runs. */
  let running: Map<string, number> | null = null;

  function request() {
    if (!photo || running === asked) return;
    const paths = [...new Set(files.map((f) => f.path))].filter((path) => !asked.has(path));
    if (paths.length === 0) return;
    const mine = ++requests;
    const round = asked;
    running = round;
    paths.forEach((path) => round.set(path, mine));
    ask(paths)
      .then((results) => {
        const fresh = results.filter((r) => r.thumb && round === asked && asked.get(r.path) === mine);
        if (fresh.length === 0) return;
        swatches = { ...swatches, ...Object.fromEntries(fresh.map((r) => [r.path, r.thumb as string])) };
        changed(swatches);
      })
      .catch((err) => console.warn('Provider looks: swatches:', err))
      .finally(() => {
        if (running !== round) return;
        running = null;
        request();
      });
  }

  return {
    show: (next, nextFiles) => {
      if (next !== photo) {
        photo = next;
        asked = new Map();
        if (Object.keys(swatches).length > 0) {
          swatches = {};
          changed(swatches);
        }
      }
      files = nextFiles;
      request();
    },
    remade: (made) => {
      if (made.photo !== photo) return;
      files.filter((f) => f.camera === made.camera && f.look === made.look).forEach((f) => asked.delete(f.path));
      request();
    },
  };
}
