import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useProcessStore } from './useProcessStore';

describe('Copied / Pasted badge', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useProcessStore.setState({ isCopied: false, isPasted: false, thumbnails: {} });
  });
  afterEach(() => vi.useRealTimers());

  // RapidRAW 7d6dd5c03: src/store/useProcessStore.ts
  it('clears a second after copying while thumbnails keep streaming in', () => {
    const { setProcess } = useProcessStore.getState();
    setProcess({ isCopied: true });
    for (let i = 0; i < 6; i += 1) {
      vi.advanceTimersByTime(400);
      setProcess((prev) => ({ thumbnails: { ...prev.thumbnails, [`/p${i}.raf`]: 'blob:x' } }));
    }
    expect(useProcessStore.getState().isCopied).toBe(false);
  });

  it('clears a second after pasting while other updates arrive', () => {
    const { setProcess } = useProcessStore.getState();
    setProcess({ isPasted: true });
    vi.advanceTimersByTime(600);
    setProcess({ thumbnails: { '/a.raf': 'blob:a' } });
    vi.advanceTimersByTime(500);
    expect(useProcessStore.getState().isPasted).toBe(false);
  });
});
