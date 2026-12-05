import { describe, expect, it } from 'vitest';
import { comboCandidates } from './keyboardUtils';

/** The parts of a keydown the shortcut code reads. */
const press = (key: string, code: string, mods: { ctrl?: boolean; shift?: boolean } = {}) =>
  ({
    key,
    code,
    ctrlKey: !!mods.ctrl,
    metaKey: false,
    shiftKey: !!mods.shift,
    altKey: false,
    isComposing: false,
  }) as KeyboardEvent;

const first = (event: KeyboardEvent) => comboCandidates(event, 'windows')[0]?.join('+');

// RapidRAW 8e84c0aa3: Ctrl + "+" zooms in whichever key types "+".
describe('Ctrl + "+" on every layout', () => {
  it('US: Shift + = typing "+"', () => {
    expect(first(press('+', 'Equal', { ctrl: true, shift: true }))).toBe('ctrl+Equal');
  });

  it('German: its own "+" key', () => {
    expect(first(press('+', 'BracketRight', { ctrl: true }))).toBe('ctrl+Equal');
  });

  it('Nordic: "+" on the Minus key is not Ctrl + -', () => {
    expect(first(press('+', 'Minus', { ctrl: true }))).toBe('ctrl+Equal');
  });

  it('leaves every other key as it was', () => {
    expect(comboCandidates(press('-', 'Minus', { ctrl: true }), 'windows')).toEqual([['ctrl', 'Minus']]);
    expect(comboCandidates(press('=', 'Equal', { ctrl: true }), 'windows')).toEqual([['ctrl', 'Equal']]);
  });
});
