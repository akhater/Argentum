import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { INITIAL_ADJUSTMENTS } from '../utils/adjustments';
import { useEditorStore } from '../store/useEditorStore';
import { directionOfTravel, PRELOAD_QUIET_MS, runWhenEditStill } from './preloadNext';

describe('directionOfTravel', () => {
  const list = ['a', 'b', 'c', 'd'];

  it('follows the arrow that was pressed', () => {
    expect(directionOfTravel(list, 'b', 'c', -1)).toBe(1);
    expect(directionOfTravel(list, 'c', 'b', 1)).toBe(-1);
  });

  it('follows a step that wrapped at either end', () => {
    expect(directionOfTravel(list, 'd', 'a', -1)).toBe(1);
    expect(directionOfTravel(list, 'a', 'd', 1)).toBe(-1);
  });

  it('keeps the way it was after a jump, a first photo or a photo out of the list', () => {
    expect(directionOfTravel(list, 'a', 'c', -1)).toBe(-1);
    expect(directionOfTravel(list, null, 'c', 1)).toBe(1);
    expect(directionOfTravel(list, 'gone', 'c', -1)).toBe(-1);
  });
});

describe('runWhenEditStill', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('runs once the edit has been still for the quiet time', () => {
    const run = vi.fn();
    const stop = runWhenEditStill(run, useEditorStore);
    vi.advanceTimersByTime(PRELOAD_QUIET_MS - 1);
    expect(run).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(run).toHaveBeenCalledOnce();
    stop();
  });

  it('restarts the wait on each change to the edit', () => {
    const run = vi.fn();
    const stop = runWhenEditStill(run, useEditorStore);
    vi.advanceTimersByTime(300);
    useEditorStore.setState({ adjustments: { ...INITIAL_ADJUSTMENTS, exposure: 1 } });
    vi.advanceTimersByTime(PRELOAD_QUIET_MS - 1);
    expect(run).not.toHaveBeenCalled();
    useEditorStore.setState({ adjustments: { ...INITIAL_ADJUSTMENTS, exposure: 2 } });
    vi.advanceTimersByTime(PRELOAD_QUIET_MS - 1);
    expect(run).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(run).toHaveBeenCalledOnce();
    stop();
  });

  it('is not restarted by a change to something other than the edit', () => {
    const run = vi.fn();
    const stop = runWhenEditStill(run, useEditorStore);
    vi.advanceTimersByTime(300);
    useEditorStore.setState({ hasRenderedFirstFrame: true });
    vi.advanceTimersByTime(PRELOAD_QUIET_MS - 300);
    expect(run).toHaveBeenCalledOnce();
    stop();
  });

  it('cancels the wait and stops listening when stopped', () => {
    const run = vi.fn();
    const stop = runWhenEditStill(run, useEditorStore);
    stop();
    useEditorStore.setState({ adjustments: { ...INITIAL_ADJUSTMENTS, exposure: 3 } });
    vi.advanceTimersByTime(PRELOAD_QUIET_MS * 2);
    expect(run).not.toHaveBeenCalled();
  });
});
