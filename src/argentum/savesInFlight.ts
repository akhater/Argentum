// The saves that write to disk start from timers and nobody waits for them. Closing the window has
// to, and so has anything about to act on a photo's files: they flush the timers (pendingSave.ts),
// then wait here for the writes those started.
import { SAVE_ANSWER_MS } from './editTimings';

/**
 * Settles once `write` has finished or failed, with true; or SAVE_ANSWER_MS after it was sent, with
 * false. A command that never answers would otherwise hold back everything that waits for it, for good.
 */
const answered = (write: Promise<unknown>) =>
  new Promise<boolean>((resolve) => {
    const timer = setTimeout(() => resolve(false), SAVE_ANSWER_MS);
    const done = () => {
      clearTimeout(timer);
      resolve(true);
    };
    write.then(done, done);
  });

/** The writes being waited for: each settles with whether it answered. */
const open = new Set<Promise<boolean>>();

const remember = (wait: Promise<boolean>) => {
  open.add(wait);
  void wait.then(() => open.delete(wait));
  return wait;
};

/** Remembers a write until it settles, or for SAVE_ANSWER_MS; hands the same promise back. */
export function trackSave<T>(write: Promise<T>): Promise<T> {
  remember(answered(write));
  return write;
}

/**
 * Settles once every write remembered so far, and any started while waiting, has finished or failed:
 * with true. With false as soon as one of them has not answered in SAVE_ANSWER_MS.
 */
export async function savesSettled(): Promise<boolean> {
  while (open.size > 0) {
    if ((await Promise.all([...open])).includes(false)) return false;
  }
  return true;
}

// The save commands run on worker threads, so two sent one after the other could finish in either
// order. A photo's next save is therefore sent only when its last one is done, or given up on.
const lastSave = new Map<string, Promise<boolean>>();

const earlier = (paths: readonly string[]) => paths.flatMap((path) => lastSave.get(path) ?? []);

/**
 * Settles once the saves already made to `paths` have finished or failed, or were given up on after
 * SAVE_ANSWER_MS. Await it before reading them.
 */
export const savedFirst = (paths: readonly string[]) => Promise.all(earlier(paths));

/**
 * Runs `write` after the earlier saves of `paths`, at once when there are none, and tracks it. Its
 * SAVE_ANSWER_MS start when it is sent, not while it waits its turn.
 */
export function inSaveOrder<T>(paths: readonly string[], write: () => Promise<T>): Promise<T> {
  const turn = earlier(paths).length > 0 ? savedFirst(paths) : null;
  const done = turn ? turn.then(write) : write();
  const wait = remember(turn ? turn.then(() => answered(done)) : answered(done));
  paths.forEach((path) => lastSave.set(path, wait));
  void wait.then(() => paths.forEach((path) => lastSave.get(path) === wait && lastSave.delete(path)));
  return done;
}
