// Auto lens correction on the open photo is its own History step, not merged into a slider change
// made just before it (RapidRAW 0570602f, argentum/autoLens.ts).
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('react', async (importOriginal) => ({
  ...(await importOriginal<typeof import('react')>()),
  // Run the real hook body once, outside React: the callbacks are the plain functions.
  useCallback: <T>(fn: T) => fn,
}));
// The hook reads the editor store as a React hook; outside React it reads the live state directly.
// The store itself (getState, setState, subscribe) is the real one.
vi.mock('../store/useEditorStore', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../store/useEditorStore')>();
  const hook = (selector: (state: unknown) => unknown) => selector(actual.useEditorStore.getState());
  return { ...actual, useEditorStore: Object.assign(hook, actual.useEditorStore) };
});
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string) =>
    command === 'autodetect_lens' ? Promise.resolve(null) : Promise.reject(new Error(`unexpected ${command}`)),
}));

import { useEditorActions } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { HISTORY_STEP_AFTER_MS } from './editTimings';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../utils/adjustments';
import type { SelectedImage } from '../components/ui/AppProperties';

const path = '/p/a.CR3';
const withExposure = (exposure: number): Adjustments => ({ ...INITIAL_ADJUSTMENTS, exposure });
const steps = () => useEditorStore.getState().history.length - 1;

describe('auto lens correction is its own undo step', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useUIStore.setState({ activeView: 'editor' });
    useEditorStore.setState({
      selectedImage: { path, exif: { Make: 'Canon', Model: 'Canon EOS R6m3' } } as unknown as SelectedImage,
      isSliderDragging: false,
    });
    useEditorStore.getState().resetHistory(INITIAL_ADJUSTMENTS);
  });

  it('keeps a slider change made just before it in a step of its own', async () => {
    const { setAdjustments, handleAutoLensCorrection } = useEditorActions();

    // A slider move (a typed or clicked change: its step waits HISTORY_STEP_AFTER_MS).
    setAdjustments(withExposure(0.5));
    await handleAutoLensCorrection([path]);
    vi.advanceTimersByTime(HISTORY_STEP_AFTER_MS * 2);

    // One Undo must take back the lens correction alone: the slider change is a step before it.
    expect(steps()).toBe(2);
    const history = useEditorStore.getState().history;
    expect(history[1].exposure).toBe(0.5);
    expect(history[1].lensCorrectionMode).not.toBe('auto');
    expect(history[2].lensCorrectionMode).toBe('auto');
  });
});
