import { beforeEach, describe, expect, it, vi } from 'vitest';

let finishLoad: () => void = () => {};
vi.mock('@tauri-apps/api/core', () => ({
  invoke: () => new Promise<void>((resolve) => (finishLoad = resolve)),
}));

import { useEditorStore } from '../store/useEditorStore';
import { forgetSentPatches, markSentLater, resettingSentPatches } from './sentPatches';

const sent = () => useEditorStore.getState().patchesSentToBackend;

describe('patches the backend holds', () => {
  beforeEach(() => forgetSentPatches());

  it('are marked once their render is done', () => {
    markSentLater(new Set(['p1']))();
    expect(sent().has('p1')).toBe(true);
  });

  it('are not marked by a render that finishes after a reset', () => {
    const mark = markSentLater(new Set(['p1']));
    forgetSentPatches();
    mark();
    expect(sent().has('p1')).toBe(false);
  });

  it('are not marked while a photo is loading, nor by a render begun before it loaded', async () => {
    const before = markSentLater(new Set(['p1']));
    const loading = resettingSentPatches('load_image', { path: 'a.raf' });
    const during = markSentLater(new Set(['p2']));
    during();
    expect(sent().has('p2')).toBe(false);
    finishLoad();
    await loading;
    before();
    during();
    expect(sent().size).toBe(0);
    markSentLater(new Set(['p3']))();
    expect(sent().has('p3')).toBe(true);
  });
});
