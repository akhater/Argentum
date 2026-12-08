// The saves that write to disk start from timers and nobody waits for them. Closing the window has
// to: it flushes the timers, then waits here for the writes they started.
const open = new Set<Promise<unknown>>();

/** Remembers a write until it settles; hands the same promise back. */
export function trackSave<T>(write: Promise<T>): Promise<T> {
  open.add(write);
  const done = () => open.delete(write);
  write.then(done, done);
  return write;
}

/** Settles once every write remembered so far, and any started while waiting, has finished or failed. */
export async function savesSettled(): Promise<void> {
  while (open.size > 0) await Promise.allSettled([...open]);
}

// The save commands run on worker threads, so two sent one after the other could finish in either
// order. A photo's next save is therefore sent only when its last one is done.
const lastSave = new Map<string, Promise<unknown>>();

/** Settles once the saves already made to `paths` have finished or failed. Await it before reading them. */
export const savedFirst = (paths: readonly string[]) =>
  Promise.allSettled(paths.flatMap((path) => lastSave.get(path) ?? []));

/** Runs `write` after the earlier saves of `paths`, at once when there are none, and tracks it. */
export function inSaveOrder<T>(paths: readonly string[], write: () => Promise<T>): Promise<T> {
  const busy = paths.some((path) => lastSave.has(path));
  const done = trackSave(busy ? savedFirst(paths).then(write) : write());
  paths.forEach((path) => lastSave.set(path, done));
  const forget = () => paths.forEach((path) => lastSave.get(path) === done && lastSave.delete(path));
  done.then(forget, forget);
  return done;
}
