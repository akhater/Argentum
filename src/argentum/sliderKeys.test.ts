// Slider Keys (argentum/sliderKeys.ts, sliderKeysInput.ts): the table, what the mode leaves alone,
// one History step per held letter, and the selected mask's slider.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Panel } from '../components/ui/AppProperties';
import type { SelectedImage } from '../components/ui/AppProperties';
import { debouncedSetHistory } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../utils/adjustments';
import { KEYBIND_DEFINITIONS, actionOfKey, keyMap } from '../utils/keyboardUtils';
import { SLIDER_KEYS, TOGGLE_SLIDER_KEYS, movedSlider, nudged, sliderKeyOf, sliderValue } from './sliderKeys';
import { typingInto } from './typingInto';
import { SliderKeysInput, sliderMover, type KeyLike } from './sliderKeysInput';

const key = (code: string, extra: Partial<KeyLike> = {}): KeyLike => ({
  code,
  key: code.replace('Key', '').toLowerCase(),
  repeat: false,
  shiftKey: false,
  altKey: false,
  ctrlKey: false,
  metaKey: false,
  target: null,
  ...extra,
});
const event = (code: string, extra: Partial<KeyboardEvent> = {}) =>
  ({ ...key(code), isComposing: false, ...extra }) as unknown as KeyboardEvent;
const bySlider = (name: string) => SLIDER_KEYS.find((k) => k.action === `slider_key_${name}`)!;

describe('the table', () => {
  it('has fifteen sliders, each with its own letter, action and slider', () => {
    expect(SLIDER_KEYS).toHaveLength(15);
    expect(new Set(SLIDER_KEYS.map((k) => k.letter)).size).toBe(15);
    expect(new Set(SLIDER_KEYS.map((k) => k.action)).size).toBe(15);
    expect(new Set(SLIDER_KEYS.map((k) => k.target)).size).toBe(15);
  });

  it('is in the shortcuts list once each, on its letter, in a section of its own', () => {
    for (const slider of SLIDER_KEYS) {
      const defs = KEYBIND_DEFINITIONS.filter((d) => d.action === slider.action);
      expect(defs).toHaveLength(1);
      expect(defs[0].defaultCombo).toEqual([`Key${slider.letter}`]);
      expect(defs[0].section).toBe('sliderKeys');
    }
    expect(KEYBIND_DEFINITIONS.filter((d) => d.section === 'sliderKeys')).toHaveLength(15);
  });

  it('turns on with Shift+K, which no other shortcut has', () => {
    const toggle = KEYBIND_DEFINITIONS.find((d) => d.action === TOGGLE_SLIDER_KEYS);
    expect(toggle?.defaultCombo).toEqual(['shift', 'KeyK']);
    expect(KEYBIND_DEFINITIONS.filter((d) => d.defaultCombo.join('+') === 'shift+KeyK')).toHaveLength(1);
  });
});

describe('the mode off', () => {
  it('leaves every command on its key: the letters are not in the map the window reads', () => {
    const commands = keyMap(undefined);
    expect(commands.get('KeyE')).toBe('toggle_export');
    expect(commands.get('KeyD')).toBe('toggle_adjustments');
    expect(commands.get('KeyB')).toBe('show_original');
    expect(commands.get('KeyL')).toBe('toggle_folder_tree');
    expect(commands.get('KeyA')).toBe('toggle_analytics');
    expect(commands.get('KeyS')).toBe('toggle_crop');
    expect(commands.get('KeyX')).toBe('toggle_reject');
    expect(commands.get('KeyT')).toBe('toggle_library_exif');
    expect([...commands.values()].some((a) => a.startsWith('slider_key_'))).toBe(false);
    // Every other command is as it was: the same keys, all but the new Shift+K.
    const others = KEYBIND_DEFINITIONS.filter((d) => d.section !== 'sliderKeys' && d.action !== TOGGLE_SLIDER_KEYS);
    expect(others).toHaveLength(60);
  });

  it('takes nothing: with the mode off no key is taken and nothing moves', () => {
    const moves: number[] = [];
    const input = new SliderKeysInput({
      active: () => false,
      actionOf: () => bySlider('exposure').action,
      move: (_s, amount) => (moves.push(amount), null),
      setDragging: () => {},
      show: () => {},
    });
    expect(input.keyDown(key('KeyE'))).toBe(false);
    expect(input.keyDown(key('ArrowUp'))).toBe(false);
    expect(input.wheel(-100, 0, false)).toBe(false);
    expect(moves).toEqual([]);
  });

  it('reads the letters on their own layer, with the user\u2019s keys over the defaults', () => {
    expect(actionOfKey(event('KeyE'), undefined, 'windows', 'sliderKeys')).toBe('slider_key_exposure');
    expect(actionOfKey(event('KeyE'), undefined, 'windows')).toBe('toggle_export');
    // Shift+E is no slider's letter: it stays the command's (there is none) and moves nothing.
    expect(actionOfKey(event('KeyE', { shiftKey: true }), undefined, 'windows', 'sliderKeys')).toBeUndefined();
    expect(actionOfKey(event('KeyQ'), { slider_key_exposure: ['KeyQ'] }, 'windows', 'sliderKeys')).toBe(
      'slider_key_exposure',
    );
  });
});

describe('the steps', () => {
  const photo = (extra: Partial<Adjustments> = {}): Adjustments => ({ ...INITIAL_ADJUSTMENTS, ...extra });

  it('move Exposure by 0.1 and 0.02 and the percent sliders by 5 and 1, up and down', () => {
    expect(movedSlider(bySlider('exposure'), photo(), 1, false, false).exposure).toBe(0.1);
    expect(movedSlider(bySlider('exposure'), photo(), -1, true, false).exposure).toBe(-0.02);
    expect(movedSlider(bySlider('contrast'), photo(), 1, false, false).contrast).toBe(5);
    expect(movedSlider(bySlider('vibrance'), photo({ vibrance: 5 }), -1, true, false).vibrance).toBe(4);
    expect(movedSlider(bySlider('structure'), photo(), 2, false, false).structure).toBe(10);
  });

  it('stop at the ends, and never pull in or push out a value past one', () => {
    expect(movedSlider(bySlider('contrast'), photo({ contrast: 98 }), 1, false, false).contrast).toBe(100);
    expect(nudged(120, 5, -100, 100)).toBe(120);
    expect(nudged(120, -5, -100, 100)).toBe(115);
    expect(nudged(-120, -5, -100, 100)).toBe(-120);
  });

  it('ignore an amount that is not a number', () => {
    const before = photo();
    expect(movedSlider(bySlider('exposure'), before, Number.NaN, false, false)).toBe(before);
  });

  it('move a relative Temp and Tint, and a mask\u2019s by its own value', () => {
    expect(movedSlider(bySlider('temp'), photo(), 1, false, false).temperature).toBe(5);
    expect(movedSlider(bySlider('tint'), photo({ tint: 3 }), -1, true, false).tint).toBe(2);
    expect(sliderValue(bySlider('temp'), photo({ temperature: 7 }), true)).toBe(7);
  });

  it('move kelvin Temp by 50 K and 5 K', () => {
    const asShot = { temperature: 5500, tint: 0 };
    const wb = { asShot, kelvinAsShot: asShot };
    const up = movedSlider(bySlider('temp'), photo(), 1, false, false, wb);
    expect(up.whiteBalance?.temperature).toBe(5550);
    const fine = movedSlider(bySlider('temp'), up, -1, true, false, wb);
    expect(fine.whiteBalance?.temperature).toBe(5545);
  });

  it('are found by action', () => {
    expect(sliderKeyOf('slider_key_dehaze')?.letter).toBe('D');
    expect(sliderKeyOf('toggle_export')).toBeUndefined();
  });
});

describe('a held letter', () => {
  const photo = (path: string) => ({ path }) as SelectedImage;
  const steps = () => useEditorStore.getState().history.length - 1;
  const current = () => useEditorStore.getState().adjustments;
  const setAdjustments = (change: (prev: Adjustments) => Adjustments) => {
    const adjustments = change(useEditorStore.getState().adjustments);
    useEditorStore.setState({ adjustments });
    debouncedSetHistory(adjustments);
  };
  const LETTERS = { KeyE: 'exposure', KeyC: 'contrast', KeyN: 'muted_colours', KeyJ: 'vivid_colours' };
  const make = () =>
    new SliderKeysInput({
      active: () => true,
      actionOf: (e) => `slider_key_${LETTERS[e.code as keyof typeof LETTERS]}`,
      move: sliderMover(setAdjustments),
      setDragging: (on) => useEditorStore.setState({ isSliderDragging: on }),
      show: () => {},
    });

  beforeEach(() => {
    vi.useFakeTimers();
    useEditorStore.setState({ selectedImage: photo('a.raf'), isSliderDragging: false });
    useEditorStore.getState().resetHistory(INITIAL_ADJUSTMENTS);
    useUIStore.setState({ activePanel: null });
  });
  afterEach(() => {
    debouncedSetHistory.cancel();
    vi.useRealTimers();
  });

  it('is one History step, however many arrows and however long, once the letter is let go', () => {
    const input = make();
    expect(input.keyDown(key('KeyE'))).toBe(true);
    for (let i = 0; i < 5; i += 1) expect(input.keyDown(key('ArrowUp'))).toBe(true);
    vi.advanceTimersByTime(3000);
    expect(steps()).toBe(0);
    expect(current().exposure).toBeCloseTo(0.5);
    input.keyUp(key('KeyE'));
    expect(steps()).toBe(1);
    expect(useEditorStore.getState().history[1].exposure).toBeCloseTo(0.5);
    vi.advanceTimersByTime(3000);
    expect(steps()).toBe(1);
  });

  it('makes a step of its own for each letter', () => {
    const input = make();
    input.keyDown(key('KeyE'));
    input.keyDown(key('ArrowUp'));
    input.keyUp(key('KeyE'));
    input.keyDown(key('KeyC'));
    input.keyDown(key('ArrowDown', { shiftKey: true }));
    input.keyUp(key('KeyC'));
    expect(steps()).toBe(2);
    expect(current().contrast).toBe(-1); // Shift is the fine step, as on the sliders
  });

  it('moves nothing, and makes no step, when no arrow is pressed', () => {
    const input = make();
    input.keyDown(key('KeyE'));
    input.keyUp(key('KeyE'));
    expect(steps()).toBe(0);
  });

  it('does not take an arrow with no letter held, nor one still down after the letter is let go', () => {
    const input = make();
    expect(input.keyDown(key('ArrowRight'))).toBe(false);
    input.keyUp(key('ArrowRight'));
    input.keyDown(key('KeyE'));
    input.keyDown(key('ArrowRight'));
    input.keyUp(key('KeyE'));
    // The arrow is still down: its repeat moves nothing and does not step to the next photo.
    expect(input.keyDown(key('ArrowRight', { repeat: true }))).toBe(true);
    expect(current().exposure).toBeCloseTo(0.1);
    input.keyUp(key('ArrowRight'));
    expect(input.keyDown(key('ArrowRight'))).toBe(false);
  });

  it('does not take a letter with Ctrl or Cmd, which stays the command\u2019s', () => {
    expect(make().keyDown(key('KeyE', { ctrlKey: true }))).toBe(false);
    expect(make().keyDown(key('KeyE', { metaKey: true }))).toBe(false);
  });

  it('turns the wheel into steps: up raises, a notch one step, a trackpad\u2019s pixels summed', () => {
    const input = make();
    input.keyDown(key('KeyC'));
    input.wheel(-100, 1, false);
    expect(current().contrast).toBe(5);
    input.wheel(10, 0, false);
    input.wheel(10, 0, false);
    expect(current().contrast).toBe(5);
    input.wheel(20, 0, false);
    expect(current().contrast).toBe(0);
    input.keyUp(key('KeyC'));
    expect(steps()).toBe(1);
  });

  it('drags up and down continuously, 16 pixels to a step', () => {
    const input = make();
    input.keyDown(key('KeyC'));
    expect(input.pointerDown(200)).toBe(true);
    input.pointerMove(168, false);
    expect(current().contrast).toBe(10);
    input.pointerMove(176, false);
    expect(current().contrast).toBe(7.5);
    input.pointerUp();
    input.keyUp(key('KeyC'));
    expect(steps()).toBe(1);
  });

  it('leaves a text field its letters and arrows: nothing is held, nothing moves, no overlay', () => {
    const shown: unknown[] = [];
    const input = new SliderKeysInput({
      active: () => true,
      actionOf: () => 'slider_key_exposure',
      move: sliderMover(setAdjustments),
      setDragging: (on) => useEditorStore.setState({ isSliderDragging: on }),
      show: (held) => shown.push(held),
    });
    const fields = [
      { tagName: 'INPUT', type: 'text' },
      { tagName: 'INPUT', type: 'number' },
      { tagName: 'TEXTAREA' },
      { tagName: 'SELECT' },
      { tagName: 'DIV', isContentEditable: true },
    ];
    for (const target of fields) {
      expect(input.keyDown(key('KeyE', { target }))).toBe(false);
      expect(input.keyDown(key('ArrowUp', { target }))).toBe(false);
      input.keyUp(key('ArrowUp'));
    }
    expect(input.slider).toBeNull();
    expect(current().exposure).toBe(0);
    expect(shown).toEqual([]);
    // A slider left focused by a drag in its panel is not a text field: the letter is Slider Keys'.
    expect(typingInto({ tagName: 'INPUT', type: 'range' })).toBe(true); // for the app's shortcuts it still is
    expect(input.keyDown(key('KeyE', { target: { tagName: 'INPUT', type: 'range' } }))).toBe(true);
    input.keyUp(key('KeyE'));
    // Off the field, with a button or the page focused, the same letter is a slider's.
    expect(input.keyDown(key('KeyE', { target: { tagName: 'BUTTON' } }))).toBe(true);
    expect(input.slider?.action).toBe('slider_key_exposure');
  });

  it('is held once: the repeat of the letter starts no second hold and no second step', () => {
    const dragging = vi.fn();
    const input = new SliderKeysInput({
      active: () => true,
      actionOf: () => 'slider_key_exposure',
      move: sliderMover(setAdjustments),
      setDragging: dragging,
      show: () => {},
    });
    input.keyDown(key('KeyE'));
    input.keyDown(key('ArrowUp'));
    for (let i = 0; i < 5; i += 1) expect(input.keyDown(key('KeyE', { repeat: true }))).toBe(true);
    input.keyDown(key('ArrowUp'));
    expect(current().exposure).toBeCloseTo(0.2);
    expect(dragging.mock.calls).toEqual([[true]]);
    input.keyUp(key('KeyE'));
    expect(dragging.mock.calls).toEqual([[true], [false]]);
  });

  it('lets go when keys stop counting (another photo, a dialog, a tool) and closes the one step', () => {
    let on = true;
    const input = new SliderKeysInput({
      active: () => on,
      actionOf: () => 'slider_key_exposure',
      move: sliderMover(setAdjustments),
      setDragging: (d) => useEditorStore.setState({ isSliderDragging: d }),
      show: () => {},
    });
    input.keyDown(key('KeyE'));
    input.keyDown(key('ArrowUp'));
    expect(useEditorStore.getState().isSliderDragging).toBe(true);
    on = false;
    expect(input.keyDown(key('ArrowUp'))).toBe(false);
    expect(input.slider).toBeNull();
    expect(useEditorStore.getState().isSliderDragging).toBe(false);
    expect(steps()).toBe(1);
  });

  it('lets go when the window loses the keys', () => {
    const input = make();
    input.keyDown(key('KeyE'));
    input.keyDown(key('ArrowUp'));
    input.release();
    expect(input.slider).toBeNull();
    expect(steps()).toBe(1);
    input.keyDown(key('ArrowUp'));
    expect(current().exposure).toBeCloseTo(0.1);
  });

  it('moves the selected mask\u2019s slider, not the photo\u2019s', () => {
    const mask = { id: 'm1', name: 'Sky', adjustments: { ...INITIAL_ADJUSTMENTS } };
    useEditorStore.setState({
      adjustments: { ...INITIAL_ADJUSTMENTS, masks: [mask] } as unknown as Adjustments,
      activeMaskContainerId: 'm1',
    });
    useUIStore.setState({ activePanel: Panel.Masks });
    const input = make();
    input.keyDown(key('KeyE'));
    input.keyDown(key('ArrowUp'));
    input.keyUp(key('KeyE'));
    const after = current() as unknown as { exposure: number; masks: { adjustments: { exposure: number } }[] };
    expect(after.exposure).toBe(0);
    expect(after.masks[0].adjustments.exposure).toBeCloseTo(0.1);
    useEditorStore.setState({ activeMaskContainerId: null });
  });

  it('moves the photo\u2019s Muted colours and Vivid colours with a mask selected: a mask has neither', () => {
    const mask = { id: 'm1', name: 'Sky', adjustments: { ...INITIAL_ADJUSTMENTS } };
    useEditorStore.setState({
      adjustments: { ...INITIAL_ADJUSTMENTS, masks: [mask] } as unknown as Adjustments,
      activeMaskContainerId: 'm1',
    });
    useUIStore.setState({ activePanel: Panel.Masks });
    const input = make();
    for (const letter of ['KeyN', 'KeyJ']) {
      input.keyDown(key(letter));
      input.keyDown(key('ArrowDown'));
      input.keyUp(key(letter));
    }
    const after = current() as unknown as Record<string, number> & { masks: { adjustments: Record<string, number> }[] };
    expect([after.mutedSaturation, after.vividSaturation]).toEqual([-5, -5]);
    expect(after.masks[0].adjustments.mutedSaturation).toBeUndefined();
    expect(after.masks[0].adjustments.vividSaturation).toBeUndefined();
    useEditorStore.setState({ activeMaskContainerId: null });
  });
});
