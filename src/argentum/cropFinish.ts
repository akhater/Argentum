/**
 * Finishing a crop, as in Lightroom: Enter or a double-click inside the crop
 * leaves the Crop tool with the crop as it is (Escape cancels it: cropCancel.ts). The crop is already in the
 * edit (each drag commits it), so applying it is leaving the tool.
 */

import { Panel } from '../components/ui/AppProperties';
import { useUIStore } from '../store/useUIStore';

/** Applies the crop and leaves the Crop tool: the one action Enter and the double-click share. */
export function applyCrop(): void {
  useUIStore.getState().setPanel(Panel.Adjustments);
}

/**
 * The longest from one click to the next that still doubles it, in ms: Windows'
 * default double-click time. The one double-click time on the photo: the crop's
 * double-click and the Ctrl double-click that resets it (Editor.tsx).
 */
export const DOUBLE_CLICK_MS = 500;

/**
 * The farthest a click may travel from press to release, and from one click to
 * the next, in screen px. egui's `max_click_dist`, which RAWmakase's rule uses.
 */
export const CLICK_SLOP_PX = 6;

const distancePx = (a: { x: number; y: number }, b: { x: number; y: number }) => Math.hypot(a.x - b.x, a.y - b.y);

/** Where a press on the crop began. */
export interface CropPress {
  x: number;
  y: number;
  /** Pressed inside the crop, away from its handles and sides. */
  inside: boolean;
  /** The primary button, with no modifier (Ctrl's double-click resets the crop). */
  plain: boolean;
  /** Moved CLICK_SLOP_PX or more while held, even if it came back: a drag, not a click. */
  dragged: boolean;
}

/** The pointer fields a press on the crop reads. */
type CropPointer = Pick<PointerEvent, 'clientX' | 'clientY' | 'button' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/**
 * The press that begins on the crop. `inside`: on the crop away from its handles
 * and sides (insideCrop); `rulerReady`: the Straighten ruler or guided lines take
 * the photo, so no press counts as inside.
 */
export function cropPressOf(e: CropPointer, at: { inside: boolean; rulerReady: boolean }): CropPress {
  return {
    x: e.clientX,
    y: e.clientY,
    inside: !at.rulerReady && at.inside,
    plain: e.button === 0 && !e.ctrlKey && !e.metaKey && !e.shiftKey && !e.altKey,
    dragged: false,
  };
}

/** Marks a held press as a drag once the pointer goes CLICK_SLOP_PX or more from where it began. */
export function markCropDrag(press: CropPress | null, x: number, y: number): void {
  if (press && !press.dragged && distancePx(press, { x, y }) >= CLICK_SLOP_PX) press.dragged = true;
}

/** The release that ends a press. */
export interface CropRelease {
  x: number;
  y: number;
  /** When it was let go, in ms. */
  atMs: number;
  /** Let go inside the crop, away from its handles and sides. */
  inside: boolean;
}

/** The last click that the next one can double: where and when it was let go. */
export interface CropClick {
  x: number;
  y: number;
  atMs: number;
}

/**
 * Follows one press and release on the crop. A click is a plain press and
 * release, both inside the crop away from its handles and sides, that did not
 * drag; anything else (a drag, a handle, another button, outside the crop,
 * a press with no release) parts two clicks. Returns the click the next one can
 * double, and whether this one doubled the last and so applies the crop.
 */
// RAWmakase 7379a246 (#1530): src/app/develop/tools/crop_drag.rs (CropClicks::follow) and
// src/app/develop/viewport.rs (a click inside the crop, away from handles and sides).
export function followCropClick(
  last: CropClick | null,
  press: CropPress | null,
  release: CropRelease,
): { last: CropClick | null; applies: boolean } {
  const click =
    press &&
    press.plain &&
    press.inside &&
    !press.dragged &&
    release.inside &&
    distancePx(press, release) < CLICK_SLOP_PX
      ? { x: release.x, y: release.y, atMs: release.atMs }
      : null;
  const applies =
    !!click && !!last && click.atMs - last.atMs < DOUBLE_CLICK_MS && distancePx(last, click) < CLICK_SLOP_PX;
  return { last: applies ? null : click, applies };
}

/**
 * Whether a pointer event's target is inside the crop, away from its handles
 * and sides (react-image-crop marks those with `data-ord`).
 */
export function insideCrop(target: EventTarget | null): boolean {
  const el = target as Element | null;
  if (!el || typeof el.closest !== 'function') return false;
  return !!el.closest('.ReactCrop__crop-selection') && !el.closest('[data-ord]');
}
