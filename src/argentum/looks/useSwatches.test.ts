import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// The tests have no DOM, so the hook runs on just enough of React: slots by call
// order, effects after each render, their cleanups before the next and at unmount.
const react = vi.hoisted(() => {
  type Slot = { effect?: boolean; deps?: unknown[]; cleanup?: (() => void) | void; current?: unknown; value?: unknown };
  let slots: Slot[] = [];
  let at = 0;
  const due: (() => void)[] = [];
  const slot = (first: () => Slot) => {
    const i = at++;
    if (!(i in slots)) slots[i] = first();
    return i;
  };
  return {
    useState: (first: unknown) => {
      const state = slots[slot(() => ({ value: first }))];
      const set = (next: unknown) => (state.value = typeof next === 'function' ? next(state.value) : next);
      return [state.value, set];
    },
    useRef: (first: unknown) => slots[slot(() => ({ current: first }))],
    useEffect: (run: () => void | (() => void), deps: unknown[]) => {
      const effect = slots[slot(() => ({ effect: true }))];
      if (effect.deps && deps.every((d, k) => Object.is(d, effect.deps?.[k]))) return;
      effect.deps = deps;
      due.push(() => {
        effect.cleanup?.();
        effect.cleanup = run();
      });
    },
    render<T>(hook: () => T): T {
      at = 0;
      const out = hook();
      due.splice(0).forEach((run) => run());
      return out;
    },
    unmount: () => slots.forEach((s) => s.cleanup?.()),
    reset: () => {
      slots = [];
    },
  };
});
vi.mock('react', async (real) => ({
  ...(await real<typeof import('react')>()),
  useState: react.useState,
  useRef: react.useRef,
  useEffect: react.useEffect,
}));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));

const { invoke } = await import('@tauri-apps/api/core');
const { useSwatches } = await import('./LooksPanel');

const PHOTO = 'D:/photos/open.cr3';
const X = 'C:/luts/X.cube';

type Looks = Parameters<typeof useSwatches>[0];
type Luts = Parameters<typeof useSwatches>[3];
const lut = { id: X, kind: 'lut', name: 'X', lut: { path: X, isBuiltIn: false } };
const preset = (id: string) => ({ id, kind: 'preset', name: id, preset: {} });
const show = (looks: object[], list: object[] = []) =>
  react.render(() => useSwatches(looks as Looks, PHOTO, true, list as Luts));
const settle = () => new Promise<void>((done) => setTimeout(done, 0));

/** Every call waits to be answered. */
let calls: { answer: (value: unknown) => Promise<void>; fail: (why: Error) => Promise<void> }[];

beforeEach(() => {
  calls = [];
  react.reset();
  vi.mocked(invoke).mockImplementation(
    () =>
      new Promise((resolve, reject) => {
        calls.push({
          answer: (value) => (resolve(value), settle()),
          fail: (why) => (reject(why), settle()),
        });
      }),
  );
});
afterEach(() => vi.restoreAllMocks());

describe('the Looks panel’s swatches', () => {
  it('an older file’s answer does not go over the newer one at the same path', async () => {
    const list: object[] = [lut.lut];
    show([lut], list);
    // The file is removed and another imported at its path: the list is read again.
    const reread = [lut.lut];
    show([lut], reread);
    expect(calls).toHaveLength(2);
    await calls[1].answer([{ path: X, thumb: 'new' }]);
    await calls[0].answer([{ path: X, thumb: 'old' }]);
    expect(show([lut], reread)[X]).toBe('new');
  });

  it('a LUT removed while its swatch was on its way gets none', async () => {
    const list: object[] = [lut.lut];
    show([lut], list);
    const gone: object[] = [];
    show([], gone);
    await calls[0].answer([{ path: X, thumb: 'old' }]);
    expect(show([], gone)[X]).toBeUndefined();
  });

  it('a preset swatch that fails is logged, and the next one is still drawn', async () => {
    const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
    const looks = [preset('a'), preset('b')];
    show(looks);
    await calls[0].fail(new Error('no'));
    expect(logged).toHaveBeenCalled();
    expect(calls).toHaveLength(2);
    await calls[1].answer(new Uint8Array([1]));
    expect(show(looks).b).toMatch(/^blob:/);
  });

  it('frees the preset swatches when the panel goes, and makes none after', async () => {
    const made = vi.spyOn(URL, 'createObjectURL');
    const freed = vi.spyOn(URL, 'revokeObjectURL');
    const looks = [preset('a'), preset('b')];
    show(looks);
    await calls[0].answer(new Uint8Array([1]));
    const url = show(looks).a;
    react.unmount();
    expect(freed).toHaveBeenCalledWith(url);
    await calls[1].answer(new Uint8Array([1]));
    expect(made).toHaveBeenCalledOnce();
  });
});
