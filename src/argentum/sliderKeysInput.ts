/**
 * Slider Keys: the keys, the wheel and the drag. Ours, after RAWmakase (see sliderKeys.ts).
 *
 * `SliderKeysInput` holds what is going on (which letter is down, which arrows were down when it
 * was let go, the wheel's and the drag's leftovers) and nothing of the screen: what it needs from
 * the app comes in as `SliderKeysDeps`, so a test drives it with plain objects. `useSliderKeys`
 * (below) is the one place that wires it to the stores and the window.
 *
 * The events are read on the window before the app's shortcuts (the capture phase) and what is
 * taken is stopped there, so a held letter never runs its command, and the arrows never step to
 * the next photo or zoom. Held and moving, the slider's change is one History step once the letter
 * is let go: the change asks for no step of its own while `isSliderDragging` is on, as a slider's
 * drag does (argentum/historyOnRelease.ts).
 */

import { useEffect } from 'react';
import { create } from 'zustand';
import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { useEditorActions } from '../hooks/useEditorActions';
import { actionOfKey } from '../utils/keyboardUtils';
import { getWhiteBalanceMode, WhiteBalanceMode } from '../utils/whiteBalance';
import type { Adjustments } from '../utils/adjustments';
import { dialogHasKeys } from './modalGate';
import { typingIntoText } from './typingInto';
import { findPhotoSvg } from './photoBox';
import { withMaskAdjustments } from './maskAdjustments';
import {
  movedSlider,
  sliderKeyOf,
  sliderValue,
  valueText,
  type SliderKey,
  type WhiteBalanceContext,
} from './sliderKeys';

/** The part of a keyboard event this reads. */
export interface KeyLike {
  code: string;
  key: string;
  repeat: boolean;
  shiftKey: boolean;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  /** Where the press went: a text field keeps its keys (the app's rule, typingInto.ts, but a focused slider is not text). */
  target: unknown;
}

/** Vertical pointer travel, in pixels, equal to one key step: a drag moves the slider continuously. */
export const DRAG_PIXELS_PER_STEP = 16;
/** A trackpad's scroll, in pixels, equal to one key step; a mouse wheel's notch is one. */
export const WHEEL_PIXELS_PER_STEP = 40;

const UP_KEYS = ['ArrowUp', 'ArrowRight'];
const ARROWS = [...UP_KEYS, 'ArrowDown', 'ArrowLeft'];

/** What the overlay says while a slider moves. */
export interface HeldSlider {
  label: string;
  value: string;
}

export const useSliderKeysHud = create<{ held: HeldSlider | null }>(() => ({ held: null }));

export interface SliderKeysDeps {
  /** Whether keys count at all: the mode is on, a photo is open in the editor and nothing else owns the keys. */
  active(): boolean;
  /** The shortcut a press is bound to, as the Settings list has it. */
  actionOf(e: KeyLike): string | undefined;
  /** Moves `slider` by `amount` steps (negative lowers); the text it now shows, and the mask's name if one moved. */
  move(slider: SliderKey, amount: number, fine: boolean): HeldSlider | null;
  /** Holds the History step while a slider moves, and records it when it is let go. */
  setDragging(on: boolean): void;
  show(held: HeldSlider | null): void;
}

const isFine = (e: { shiftKey: boolean; altKey: boolean }) => e.shiftKey || e.altKey;

export class SliderKeysInput {
  private held: { slider: SliderKey; code: string } | null = null;
  private moving = false;
  /** The arrows down now, and which of them were already down when their letter was let go. */
  private arrowsDown = new Set<string>();
  private orphans = new Set<string>();
  private wheelLeft = 0;
  private dragFrom: number | null = null;

  constructor(private readonly deps: SliderKeysDeps) {}

  /** The slider whose letter is down. */
  get slider(): SliderKey | null {
    return this.held?.slider ?? null;
  }

  /** Whether a drag over the photo is under way. */
  get dragging(): boolean {
    return this.dragFrom !== null;
  }

  /** True when the press was taken: the caller stops it. */
  keyDown(e: KeyLike): boolean {
    if (ARROWS.includes(e.code)) this.arrowsDown.add(e.code);
    // Typing into a field: its letters and arrows are the field's, whether or not the mode is on.
    if (typingIntoText(e.target)) return false;
    if (!this.live()) return false;
    if (e.ctrlKey || e.metaKey) return false;

    if (ARROWS.includes(e.code)) {
      // An arrow still down after its letter was let go moves nothing, rather than step to the next photo.
      if (!this.held) return this.orphans.has(e.code);
      this.step(UP_KEYS.includes(e.code) ? 1 : -1, isFine(e));
      return true;
    }

    const slider = sliderKeyOf(this.deps.actionOf(e));
    if (!slider) return false;
    if (this.held?.code === e.code) return true; // the OS repeat of the letter
    this.release();
    this.held = { slider, code: e.code };
    this.orphans.clear();
    return true;
  }

  keyUp(e: KeyLike): void {
    this.arrowsDown.delete(e.code);
    this.orphans.delete(e.code);
    if (this.held?.code === e.code) this.release();
  }

  /** The wheel: one notch a step, a trackpad's pixels summed up to one. True when taken. */
  wheel(deltaY: number, deltaMode: number, fine: boolean): boolean {
    if (!this.held || !this.live()) return false;
    this.wheelLeft += deltaMode === 0 ? deltaY / WHEEL_PIXELS_PER_STEP : Math.sign(deltaY);
    const whole = Math.trunc(this.wheelLeft);
    if (whole !== 0) {
      this.wheelLeft -= whole;
      this.step(-whole, fine); // the wheel turned up (negative) raises
    }
    return true;
  }

  /** A press of the pointer on the photo while a letter is down starts a drag. True when taken. */
  pointerDown(y: number): boolean {
    if (!this.held || !this.live()) return false;
    this.dragFrom = y;
    return true;
  }

  pointerMove(y: number, fine: boolean): void {
    if (this.dragFrom === null) return;
    const amount = (this.dragFrom - y) / DRAG_PIXELS_PER_STEP;
    this.dragFrom = y;
    if (amount !== 0) this.step(amount, fine);
  }

  pointerUp(): void {
    this.dragFrom = null;
  }

  /** Whether keys count now; when they stop counting (another photo, a dialog, a tool) a held letter is let go. */
  private live(): boolean {
    if (this.deps.active()) return true;
    this.release();
    return false;
  }

  /** The letter is let go, or the window lost the keys: the slider's History step ends. */
  release(): void {
    if (this.held) {
      // The arrows still down belong to no letter now.
      for (const code of this.arrowsDown) this.orphans.add(code);
    }
    this.held = null;
    this.dragFrom = null;
    this.wheelLeft = 0;
    if (this.moving) {
      this.moving = false;
      this.deps.setDragging(false);
    }
    this.deps.show(null);
  }

  private step(amount: number, fine: boolean) {
    if (!this.held) return;
    if (!this.moving) {
      this.moving = true;
      this.deps.setDragging(true);
    }
    this.deps.show(this.deps.move(this.held.slider, amount, fine));
  }
}

/** The state the app's side of the deps reads: one place, so the tests and the hook agree. */
export function sliderKeysTarget(): {
  isMask: boolean;
  containerId: string | null;
  wb: WhiteBalanceContext;
} {
  const editor = useEditorStore.getState();
  const isMask = useUIStore.getState().activePanel === Panel.Masks && !!editor.activeMaskContainerId;
  const asShot = editor.selectedImage?.asShotWhiteBalance;
  const kelvin = getWhiteBalanceMode(useSettingsStore.getState().appSettings) === WhiteBalanceMode.Kelvin;
  return {
    isMask,
    containerId: isMask ? editor.activeMaskContainerId : null,
    wb: { asShot, kelvinAsShot: kelvin ? asShot : undefined },
  };
}

/**
 * How a move reaches the photo, or the selected mask, through the editor's own `setAdjustments`, as a
 * drag of the slider in its panel does. Returns what the overlay says.
 */
export function sliderMover(setAdjustments: (change: (prev: Adjustments) => Adjustments) => void) {
  return (slider: SliderKey, amount: number, fine: boolean): HeldSlider => {
    const target = sliderKeysTarget();
    // A slider a mask does not have moves the photo's, mask selected or not.
    const isMask = target.isMask && !slider.photoOnly;
    const { containerId, wb } = target;
    setAdjustments((prev) =>
      isMask && containerId
        ? withMaskAdjustments(prev, containerId, (cur) => movedSlider(slider, cur, amount, fine, true, wb))
        : movedSlider(slider, prev, amount, fine, false, wb),
    );
    const now = useEditorStore.getState().adjustments;
    const mask = isMask && containerId ? now.masks?.find((m) => m.id === containerId) : undefined;
    const value = valueText(
      slider,
      sliderValue(slider, mask?.adjustments ?? now, isMask, wb),
      !isMask && !!wb.kelvinAsShot,
    );
    return { label: mask?.name ? `${mask.name}: ${slider.label}` : slider.label, value };
  };
}

/**
 * The window's side: which presses count, and how a move reaches the photo (or the selected mask)
 * through the editor's own `setAdjustments`, as a drag of the slider in its panel does.
 */
export function useSliderKeys() {
  const { setAdjustments } = useEditorActions();

  useEffect(() => {
    const active = () => {
      const { appSettings } = useSettingsStore.getState();
      const ui = useUIStore.getState();
      return (
        appSettings?.sliderKeysOn === true &&
        ui.activeView === 'editor' &&
        !!useEditorStore.getState().selectedImage &&
        !ui.isSettingsOpen &&
        !dialogHasKeys(ui.openModals) &&
        // The open tool keeps its own keys (Crop's S and A, and its straighten tool).
        ui.activePanel !== Panel.Crop
      );
    };

    const input = new SliderKeysInput({
      active,
      actionOf: (e) => {
        const { appSettings, osPlatform } = useSettingsStore.getState();
        return actionOfKey(e as KeyboardEvent, appSettings?.keybinds, osPlatform, 'sliderKeys');
      },
      move: sliderMover(setAdjustments),
      setDragging: (on) => useEditorStore.getState().setEditor({ isSliderDragging: on }),
      show: (held) => useSliderKeysHud.setState({ held }),
    });

    const take = (e: Event) => {
      e.preventDefault();
      e.stopPropagation();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (input.keyDown(e)) take(e);
    };
    const onKeyUp = (e: KeyboardEvent) => input.keyUp(e);
    const onWheel = (e: WheelEvent) => {
      if (input.wheel(e.deltaY, e.deltaMode, isFine(e))) take(e);
    };
    const onPointerDown = (e: PointerEvent) => {
      if (!input.slider) return;
      // A click anywhere but the photo (the filmstrip, a panel) ends the hold before it acts: one step, on this photo.
      if (!overThePhoto(e.target)) return input.release();
      if (e.button !== 0) return;
      if (input.pointerDown(e.clientY)) take(e);
    };
    const onPointerMove = (e: PointerEvent) => input.pointerMove(e.clientY, isFine(e));
    const onPointerUp = () => input.pointerUp();
    const onLost = () => input.release();

    // The photo changing ends the hold too, however it came about.
    const unwatchPhoto = useEditorStore.subscribe((state, before) => {
      if (state.selectedImage?.path !== before.selectedImage?.path) input.release();
    });
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('keyup', onKeyUp, true);
    window.addEventListener('wheel', onWheel, { capture: true, passive: false });
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('pointermove', onPointerMove, true);
    window.addEventListener('pointerup', onPointerUp, true);
    window.addEventListener('blur', onLost);
    return () => {
      unwatchPhoto();
      input.release();
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('keyup', onKeyUp, true);
      window.removeEventListener('wheel', onWheel, true);
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('pointermove', onPointerMove, true);
      window.removeEventListener('pointerup', onPointerUp, true);
      window.removeEventListener('blur', onLost);
    };
  }, [setAdjustments]);
}

/** Whether the pointer is in the photo's area, not a panel or the filmstrip. */
function overThePhoto(target: EventTarget | null): boolean {
  const photo = findPhotoSvg();
  if (!photo || !(target instanceof Element)) return false;
  // The photo's area: the box the pan and zoom move the photo inside.
  const area = photo.closest('.overflow-hidden') ?? photo.parentElement?.parentElement;
  return !!area && area.contains(target);
}
