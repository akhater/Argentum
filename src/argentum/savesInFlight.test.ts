import { afterEach, describe, expect, it, vi } from 'vitest';
import { SAVE_ANSWER_MS } from './editTimings';
import { inSaveOrder, savedFirst, savesSettled, savesSettledWithin } from './savesInFlight';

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

describe('a save that takes longer than the bound', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('ends a bounded wait at the bound, which says a save is still going', async () => {
    vi.useFakeTimers();
    const slow = held();
    void inSaveOrder(['/p/a'], () => slow.promise);
    let answered: boolean | undefined;
    void savesSettledWithin(SAVE_ANSWER_MS).then((all) => (answered = all));

    await vi.advanceTimersByTimeAsync(SAVE_ANSWER_MS - 1);
    expect(answered).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect(answered).toBe(false);

    slow.finish();
    expect(await savesSettledWithin(SAVE_ANSWER_MS)).toBe(true);
  });

  it('still holds back the next save of that photo, and a read of it, until it has finished', async () => {
    vi.useFakeTimers();
    const started: string[] = [];
    const slow = held();
    void inSaveOrder(['/p/a'], () => slow.promise);
    const next = inSaveOrder(['/p/a'], async () => void started.push('next'));
    let read = false;
    void savedFirst(['/p/a']).then(() => (read = true));

    await vi.advanceTimersByTimeAsync(3 * SAVE_ANSWER_MS);
    expect(started).toEqual([]);
    expect(read).toBe(false);

    slow.finish();
    await next;
    await vi.advanceTimersByTimeAsync(0);
    expect(started).toEqual(['next']);
    expect(read).toBe(true);
  });

  it('answers a bounded wait at once when every save has finished, failed ones included', async () => {
    const failing = held();
    const failed = inSaveOrder(['/p/a'], () => failing.promise);
    failing.fail();
    await expect(failed).rejects.toThrow('not saved');
    expect(await savesSettledWithin(SAVE_ANSWER_MS)).toBe(true);
  });
});
