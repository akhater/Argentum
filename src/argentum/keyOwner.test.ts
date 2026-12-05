import { describe, expect, it, vi } from 'vitest';
import { TYPED_VALUE_KEYS, claimKey, deleteRemovesMask } from './keyOwner';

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

  it('lets the key go on when this handler does not own it', () => {
    const e = press('Escape');
    expect(claimKey(e, ['Escape'], false)).toBe(false);
    expect(e.stopPropagation).not.toHaveBeenCalled();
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
