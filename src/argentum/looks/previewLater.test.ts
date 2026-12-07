import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { useEditorStore } from '../../store/useEditorStore';
import { previewLater } from './previewLater';

const open = (path: string) => useEditorStore.setState({ selectedImage: { path }, previewOverride: null } as never);

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('window', globalThis);
  open('D:/photos/open.cr3');
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('a look’s preview after the pointer’s rest', () => {
  it('shows on the photo it was pointed at', () => {
    const show = vi.fn();
    previewLater(show, 120);
    vi.advanceTimersByTime(120);
    expect(show).toHaveBeenCalledOnce();
  });

  it('shows nothing once another photo is open', () => {
    const show = vi.fn();
    previewLater(show, 120);
    open('D:/photos/other.cr3');
    vi.advanceTimersByTime(120);
    expect(show).not.toHaveBeenCalled();
  });
});
