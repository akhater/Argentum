import type { KeyboardEvent } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }));

const { onListKey } = await import('./listKeys');
const { useEditorStore } = await import('../../store/useEditorStore');

const LOOKS = [{ id: 'a' }, { id: 'b' }, { id: 'c' }];

/** A key on the list itself, and what it was told. */
function press(key: string, mods: Partial<Record<'altKey' | 'ctrlKey' | 'metaKey', boolean>> = {}) {
  const list = { querySelectorAll: () => [] };
  const event = {
    key,
    target: list,
    currentTarget: list,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    ...mods,
    preventDefault: vi.fn(),
    stopPropagation: vi.fn(),
  };
  return event as typeof event & KeyboardEvent<HTMLElement>;
}

function list(cursor: string | null, more: { on?: string; escapeElsewhere?: boolean } = {}) {
  return {
    looks: LOOKS,
    cursor,
    setCursor: vi.fn(),
    isOn: (look: { id: string }) => look.id === more.on,
    startPreview: vi.fn(),
    stopPreview: vi.fn(),
    choose: vi.fn(),
    escapeElsewhere: more.escapeElsewhere,
  };
}

beforeEach(() => useEditorStore.setState({ previewOverride: null }));

describe('the keys of a list of looks', () => {
  it('Down from nowhere goes to the first look and shows it', () => {
    const keyed = list(null);
    const event = press('ArrowDown');
    onListKey(event, keyed);
    expect(keyed.setCursor).toHaveBeenCalledWith('a');
    expect(keyed.startPreview).toHaveBeenCalledWith(LOOKS[0]);
    expect(event.stopPropagation).toHaveBeenCalled();
    expect(event.preventDefault).toHaveBeenCalled();
  });

  it('Up from nowhere goes to the last; both stop at the ends', () => {
    const up = list(null);
    onListKey(press('ArrowUp'), up);
    expect(up.setCursor).toHaveBeenCalledWith('c');
    const end = list('c');
    onListKey(press('ArrowDown'), end);
    expect(end.setCursor).toHaveBeenCalledWith('c');
    const top = list('a');
    onListKey(press('ArrowUp'), top);
    expect(top.setCursor).toHaveBeenCalledWith('a');
  });

  it('the look on the photo shows the photo as it is', () => {
    const keyed = list('a', { on: 'b' });
    onListKey(press('ArrowDown'), keyed);
    expect(keyed.setCursor).toHaveBeenCalledWith('b');
    expect(keyed.startPreview).not.toHaveBeenCalled();
    expect(keyed.stopPreview).toHaveBeenCalled();
  });

  it('Enter does what a click does on the look the arrows are on, and nothing with none', () => {
    const keyed = list('b');
    onListKey(press('Enter'), keyed);
    expect(keyed.choose).toHaveBeenCalledWith(LOOKS[1]);
    const none = list(null);
    const event = press('Enter');
    onListKey(event, none);
    expect(none.choose).not.toHaveBeenCalled();
    expect(event.stopPropagation).not.toHaveBeenCalled();
  });

  it('Esc puts the photo back, and stops here only with a preview on screen', () => {
    const keyed = list('a');
    const quiet = press('Escape');
    onListKey(quiet, keyed);
    expect(keyed.stopPreview).toHaveBeenCalled();
    expect(quiet.stopPropagation).not.toHaveBeenCalled();
    useEditorStore.setState({ previewOverride: {} as never });
    const shown = press('Escape');
    onListKey(shown, keyed);
    expect(shown.stopPropagation).toHaveBeenCalled();
  });

  it('Esc goes on when it has something else to do first', () => {
    const keyed = list('a', { escapeElsewhere: true });
    onListKey(press('Escape'), keyed);
    expect(keyed.stopPreview).not.toHaveBeenCalled();
  });

  it('Left and Right go on to change the photo; a key with Ctrl or Alt is not the list’s', () => {
    for (const event of [press('ArrowLeft'), press('ArrowRight'), press('ArrowDown', { ctrlKey: true })]) {
      const keyed = list('a');
      onListKey(event, keyed);
      expect(event.stopPropagation).not.toHaveBeenCalled();
      expect(keyed.setCursor).not.toHaveBeenCalled();
    }
  });

  it('a key on a control inside the list is that control’s', () => {
    const keyed = list(null);
    const event = { ...press('ArrowDown'), target: {} } as ReturnType<typeof press>;
    onListKey(event, keyed);
    expect(keyed.setCursor).not.toHaveBeenCalled();
  });
});
