import { describe, expect, it } from 'vitest';
import { deleteRemovesMask } from './keyOwner';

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
