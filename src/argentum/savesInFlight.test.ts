import { describe, expect, it } from 'vitest';
import { inSaveOrder, savedFirst, savesSettled } from './savesInFlight';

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
