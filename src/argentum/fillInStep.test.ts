import { beforeEach, describe, expect, it } from 'vitest';
import { useEditorStore } from '../store/useEditorStore';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../utils/adjustments';
import { fillStarted, fillEnded } from './fillInStep';
import './historyOnRelease';

const patch = { id: 'r', isLoading: false, patchData: null };
const before = { ...INITIAL_ADJUSTMENTS } as Adjustments;
const chosen = { ...before, aiPatches: [patch] } as unknown as Adjustments;
const now = () => useEditorStore.getState();
const patchNow = () => now().adjustments.aiPatches[0];

describe('the fill that choosing Remove starts', () => {
  beforeEach(() => {
    now().resetHistory(before);
    useEditorStore.setState({ adjustments: chosen });
    now().pushHistory(chosen);
  });

  it('adds no history step, so one Undo takes back the choice', () => {
    fillStarted('r');
    expect(patchNow().isLoading).toBe(true);
    fillEnded('r', { patchData: { color: 'x' } });
    expect(patchNow()).toMatchObject({ isLoading: false, patchData: { color: 'x' } });
    expect(now().history).toHaveLength(2);
    now().undo();
    expect(now().adjustments).toBe(before);
    now().redo();
    expect(patchNow()).toMatchObject({ isLoading: false, patchData: { color: 'x' } });
  });

  it('leaves no step loading when an edit was made meanwhile', () => {
    fillStarted('r');
    const edited = { ...now().adjustments, exposure: 1 };
    useEditorStore.setState({ adjustments: edited });
    now().pushHistory(edited);
    fillEnded('r', { patchData: { color: 'x' } });
    expect(
      now()
        .history.flatMap((step) => step.aiPatches ?? [])
        .filter((p) => p.isLoading),
    ).toEqual([]);
    expect(now().adjustments.exposure).toBe(1);
  });

  it('settles a step undone while it ran', () => {
    fillStarted('r');
    now().undo();
    fillEnded('r', {});
    now().redo();
    expect(patchNow().isLoading).toBe(false);
  });
});
