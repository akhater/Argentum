// Closing a merge window without saving frees the merged image the backend holds for it.
import { beforeEach, describe, expect, it, vi } from 'vitest';

const calls = vi.hoisted(() => [] as string[]);
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string) => {
    calls.push(command);
    return Promise.resolve(undefined);
  },
}));

import { closeFocusStackModal, closeHdrModal, closePanoramaModal } from './mergeModals';
import { useUIStore } from '../store/useUIStore';

describe('closing a merge window', () => {
  beforeEach(() => {
    calls.length = 0;
  });

  it.each([
    ['Panorama', closePanoramaModal, () => useUIStore.getState().panoramaModalState.isOpen],
    ['HDR', closeHdrModal, () => useUIStore.getState().hdrModalState.isOpen],
    ['Focus Stack', closeFocusStackModal, () => useUIStore.getState().focusStackModalState.isOpen],
  ])('%s closes and discards the unsaved result', (_name, close, isOpen) => {
    close();
    expect(isOpen()).toBe(false);
    expect(calls).toEqual(['discard_merge_results']);
  });
});
