import { afterEach, describe, expect, it, vi } from 'vitest';
import { SAVE_ANSWER_MS } from './editTimings';
import { inSaveOrder, savedFirst, savesSettled, trackSave } from './savesInFlight';

const held = () => {
  let finish = () => {};
  let fail = () => {};
  const promise = new Promise<void>((resolve, reject) => {
    finish = resolve;
    fail = () => reject(new Error('not saved'));
  });
  return { promise, finish, fail };
};
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('saves of one photo', () => {
  it('reach the backend one at a time, in the order made, even after a failed one', async () => {
    const started: string[] = [];
    const first = held();
    const a = inSaveOrder(['/p/a'], () => (started.push('first'), first.promise));
    const b = inSaveOrder(['/p/a', '/p/b'], async () => void started.push('second'));
    const c = inSaveOrder(['/p/b'], async () => void started.push('third'));
    let read = false;
    void savedFirst(['/p/b']).then(() => (read = true));
    await settled();

    expect(started).toEqual(['first']);
    expect(read).toBe(false);

    first.fail();
    await expect(a).rejects.toThrow('not saved');
    await Promise.all([b, c, savesSettled()]);
    await settled();

    expect(started).toEqual(['first', 'second', 'third']);
    expect(read).toBe(true);
  });

  it('start at once when nothing is waiting, and do not wait for another photo', async () => {
    const started: string[] = [];
    const stuck = held();
    void inSaveOrder(['/p/stuck'], () => stuck.promise);

    void inSaveOrder(['/p/other'], async () => void started.push('other'));

    expect(started).toEqual(['other']);
    stuck.finish();
    await savesSettled();
  });
});

describe('a save that never answers', () => {
  const never = () => new Promise<void>(() => {});
  // The saves left unanswered are given up on before the next test, so none waits for them.
  afterEach(async () => {
    if (vi.isFakeTimers()) await vi.advanceTimersByTimeAsync(2 * SAVE_ANSWER_MS);
    vi.useRealTimers();
  });

  it('is waited for SAVE_ANSWER_MS and no longer, and the wait says it did not answer', async () => {
    vi.useFakeTimers();
    void trackSave(never());
    let answered: boolean | undefined;
    void savesSettled().then((all) => (answered = all));

    await vi.advanceTimersByTimeAsync(SAVE_ANSWER_MS - 1);
    expect(answered).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect(answered).toBe(false);

    // It is given up on once: what comes later does not wait for it again.
    expect(await savesSettled()).toBe(true);
  });

  it('does not hold back the next save of that photo for longer', async () => {
    vi.useFakeTimers();
    const started: string[] = [];
    void inSaveOrder(['/p/a'], never);
    const next = inSaveOrder(['/p/a'], async () => void started.push('next'));

    await vi.advanceTimersByTimeAsync(SAVE_ANSWER_MS - 1);
    expect(started).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    await next;
    expect(started).toEqual(['next']);
    expect(await savesSettled()).toBe(true);
  });

  it('gives a save sent late its own full time to answer', async () => {
    vi.useFakeTimers();
    const slow = held();
    void inSaveOrder(['/p/a'], never);
    void inSaveOrder(['/p/a'], () => slow.promise);
    await vi.advanceTimersByTimeAsync(SAVE_ANSWER_MS);

    let answered: boolean | undefined;
    void savesSettled().then((all) => (answered = all));
    await vi.advanceTimersByTimeAsync(SAVE_ANSWER_MS - 1);
    slow.finish();
    await vi.advanceTimersByTimeAsync(1);
    expect(answered).toBe(true);
  });

  it('says every save answered when they all did, failed ones included', async () => {
    const failing = held();
    const failed = inSaveOrder(['/p/a'], () => failing.promise);
    failing.fail();
    await expect(failed).rejects.toThrow('not saved');
    expect(await savesSettled()).toBe(true);
  });
});
