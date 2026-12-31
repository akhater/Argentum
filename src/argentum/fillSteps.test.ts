// A fill is one History step: that it is running is never one (argentum/fillInStep.ts).

import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../utils/adjustments';

let answer: () => Promise<string>;
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(() => answer()) }));
vi.mock('react-toastify', () => ({ toast: { error: vi.fn() } }));

const { useAiMasking } = await import('../hooks/useAiMasking');
const { useEditorStore } = await import('../store/useEditorStore');
await import('./historyOnRelease');

const patch = { id: 'r', name: 'r', isLoading: false, patchData: null, prompt: '', subMasks: [], visible: true };
const before = { ...INITIAL_ADJUSTMENTS, aiPatches: [patch] } as unknown as Adjustments;
const now = () => useEditorStore.getState();

const fill = () => {
  let run!: ReturnType<typeof useAiMasking>['handleGenerativeReplace'];
  renderToStaticMarkup(
    createElement(() => {
      run = useAiMasking().handleGenerativeReplace;
      return null;
    }),
  );
  return run('r', '', true);
};

describe('a fill started on a removal that is already there', () => {
  beforeEach(() => {
    answer = async () => '{"color":"x"}';
    now().resetHistory(before);
    useEditorStore.setState({ adjustments: before, selectedImage: { path: '/photos/a.CR3', isReady: true } as never });
  });

  it('is one History step, and one Undo takes it back', async () => {
    await fill();
    expect(now().history).toHaveLength(2);
    expect(now().adjustments.aiPatches[0]).toMatchObject({ isLoading: false, patchData: { color: 'x' } });
    now().undo();
    expect(now().adjustments).toBe(before);
  });

  it('is no step when it fails', async () => {
    answer = () => Promise.reject(new Error('no model'));
    await fill();
    expect(now().history).toHaveLength(1);
    expect(now().adjustments.aiPatches[0].isLoading).toBe(false);
  });

  it('leaves no step running after an edit made meanwhile', async () => {
    let finish!: (data: string) => void;
    answer = () => new Promise((done) => (finish = done));
    const running = fill();
    const edited = { ...now().adjustments, exposure: 1 };
    useEditorStore.setState({ adjustments: edited });
    now().pushHistory(edited);
    finish('{"color":"x"}');
    await running;
    expect(
      now()
        .history.flatMap((step) => step.aiPatches)
        .filter((p) => p.isLoading),
    ).toEqual([]);
    expect(now().adjustments).toMatchObject({ exposure: 1, aiPatches: [{ patchData: { color: 'x' } }] });
  });
});

describe.each(['handleQuickErase', 'handleDirectPatch'] as const)('a brush fill (%s)', (name) => {
  const stroke = { id: 'r', name: 'r', isLoading: false, patchData: null, subMasks: [{ id: 's' }], visible: true };
  const edit = { ...INITIAL_ADJUSTMENTS, aiPatches: [stroke] } as unknown as Adjustments;
  const brush = () => {
    let hook!: ReturnType<typeof useAiMasking>;
    renderToStaticMarkup(
      createElement(() => {
        hook = useAiMasking();
        return null;
      }),
    );
    return name === 'handleQuickErase'
      ? hook.handleQuickErase('s', { x: 0, y: 0 }, { x: 1, y: 1 })
      : hook.handleDirectPatch('s', 0, 0);
  };

  beforeEach(() => {
    now().resetHistory(edit);
    useEditorStore.setState({ adjustments: edit, selectedImage: { path: '/photos/a.CR3', isReady: true } as never });
  });

  it('adds one step for its result', async () => {
    answer = async () => '{"color":"x"}';
    await brush();
    expect(now().history).toHaveLength(2);
    expect(now().adjustments.aiPatches[0]).toMatchObject({ isLoading: false, patchData: { color: 'x' } });
  });

  it('adds none when it fails', async () => {
    answer = () => Promise.reject(new Error('no model'));
    await brush();
    expect(now().history).toHaveLength(1);
    expect(now().adjustments.aiPatches[0].isLoading).toBe(false);
  });
});
