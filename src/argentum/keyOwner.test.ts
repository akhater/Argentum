import { describe, expect, it, vi } from 'vitest';
import { Panel } from '../components/ui/AppProperties';
import {
  TYPED_VALUE_KEYS,
  claimKey,
  deleteRemovesMask,
  enterAppliesCrop,
  keyFinishesCrop,
  keyIsTyped,
  ownDropdownKey,
} from './keyOwner';

// The window's shortcut handler, as Vite reads it.
const shortcutsSource = Object.values(
  import.meta.glob('../hooks/useKeyboardShortcuts.ts', { query: '?raw', import: 'default', eager: true }),
)[0] as string;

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

describe('enterAppliesCrop', () => {
  const editorCrop = { activeView: 'editor', activePanel: Panel.Crop };

  it('applies the crop on Enter in the editor', () => {
    expect(enterAppliesCrop({ key: 'Enter' }, editorCrop)).toBe(true);
  });

  it('leaves other keys, the Library and other panels alone', () => {
    expect(enterAppliesCrop({ key: 'a' }, editorCrop)).toBe(false);
    expect(enterAppliesCrop({ key: 'Enter' }, { activeView: 'library', activePanel: Panel.Crop })).toBe(false);
    expect(enterAppliesCrop({ key: 'Enter' }, { activeView: 'editor', activePanel: Panel.Adjustments })).toBe(false);
  });

  it('is what the window shortcut matches', () => {
    expect(shortcutsSource).toContain('enterAppliesCrop(e, s.ui)');
  });
});

describe('ownDropdownKey', () => {
  it('owns Enter on a closed dropdown: its button opens, the crop is not applied', () => {
    const e = press('Enter');
    expect(ownDropdownKey(e, false, 5)).toBe('native');
    expect(e.stopPropagation).toHaveBeenCalledOnce();
  });

  it('owns Enter on an open list: the focused option is picked, or the one match typing left', () => {
    expect(ownDropdownKey(press('Enter'), true, 5)).toBe('native');
    expect(ownDropdownKey(press('Enter'), true, 1)).toBe('pickOnlyMatch');
  });

  it('closes on Escape, which never reaches the window', () => {
    const e = press('Escape');
    expect(ownDropdownKey(e, true, 5)).toBe('close');
    expect(e.stopPropagation).toHaveBeenCalledOnce();
  });

  it('lets other keys go on', () => {
    const e = press('ArrowDown');
    expect(ownDropdownKey(e, true, 5)).toBeNull();
    expect(e.stopPropagation).not.toHaveBeenCalled();
  });
});

describe('keyIsTyped', () => {
  // No DOM: a target is whatever has the properties typingInto reads.
  const target = (tagName: string) => ({ tagName, isContentEditable: false });

  it("reads the key's own target: a field that blurred itself on Enter still owns that Enter", () => {
    // By the time the window sees the Enter, an export size or slider number has blurred, so
    // document.activeElement is the body; the key's target is still the field.
    expect(keyIsTyped({ target: target('INPUT') })).toBe(true);
  });

  it('is not typing on a button or the body', () => {
    expect(keyIsTyped({ target: target('BUTTON') })).toBe(false);
    expect(keyIsTyped({ target: target('BODY') })).toBe(false);
  });

  it('is what the window shortcuts ask, never document.activeElement', () => {
    expect(shortcutsSource).toContain('if (keyIsTyped(event)) return;');
    expect(shortcutsSource).not.toContain('document.activeElement');
  });
});
