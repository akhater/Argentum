import { describe, expect, it, vi } from 'vitest';
import { Panel } from '../components/ui/AppProperties';
import { TYPED_VALUE_KEYS, claimKey, deleteRemovesMask, keyFinishesCrop } from './keyOwner';

const press = (key: string) => ({ key, stopPropagation: vi.fn() });

describe('claimKey', () => {
  it('stops Enter and Escape at a typed value, so the window shortcuts never see them', () => {
    for (const key of ['Enter', 'Escape']) {
      const e = press(key);
      expect(claimKey(e, TYPED_VALUE_KEYS)).toBe(true);
      expect(e.stopPropagation).toHaveBeenCalledOnce();
    }
  });

  it('lets every other key go on', () => {
    for (const key of ['ArrowUp', 'a', 'Delete', 'Tab']) {
      const e = press(key);
      expect(claimKey(e, TYPED_VALUE_KEYS)).toBe(false);
      expect(e.stopPropagation).not.toHaveBeenCalled();
    }
  });

  it('stops the Escape that closes a context menu, and only that key (ContextMenuContext.tsx)', () => {
    const escape = press('Escape');
    expect(claimKey(escape, ['Escape'])).toBe(true);
    expect(escape.stopPropagation).toHaveBeenCalledOnce();
    expect(claimKey(press('Enter'), ['Escape'])).toBe(false);
  });

  it('stops Escape only while a thumbnail drag is on (App.tsx)', () => {
    const dragging = press('Escape');
    expect(claimKey(dragging, ['Escape'], true)).toBe(true);
    expect(dragging.stopPropagation).toHaveBeenCalledOnce();

    const idle = press('Escape');
    expect(claimKey(idle, ['Escape'], false)).toBe(false);
    expect(idle.stopPropagation).not.toHaveBeenCalled();
  });
});

describe('deleteRemovesMask', () => {
  it('removes the selected mask or AI patch in the editor', () => {
    expect(deleteRemovesMask('editor', { activeMaskContainerId: 'm1' })).toBe(true);
    expect(deleteRemovesMask('editor', { activeAiPatchContainerId: 'p1' })).toBe(true);
  });

  it('leaves Delete to the selected files in the Library, though the last photo kept its mask selected', () => {
    expect(deleteRemovesMask('library', { activeMaskContainerId: 'm1' })).toBe(false);
    expect(deleteRemovesMask('library', { activeAiPatchContainerId: 'p1' })).toBe(false);
  });

  it('has nothing to remove when no mask or patch is selected', () => {
    expect(deleteRemovesMask('editor', { activeMaskContainerId: null, activeAiPatchContainerId: null })).toBe(false);
  });
});

describe('keyFinishesCrop', () => {
  it('finishes Crop in the editor', () => {
    expect(keyFinishesCrop('editor', Panel.Crop)).toBe(true);
  });

  it('leaves Escape and Enter to the Library while Crop is still the right panel', () => {
    expect(keyFinishesCrop('library', Panel.Crop)).toBe(false);
  });

  it('has no Crop to finish on another panel', () => {
    expect(keyFinishesCrop('editor', Panel.Adjustments)).toBe(false);
    expect(keyFinishesCrop('editor', null)).toBe(false);
  });
});
