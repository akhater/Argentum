/**
 * The held key while dragging a tone slider empties the picture. Ours; the
 * sliders after RAWmakase v0.12.0 (#1515), see thresholdSliders.ts.
 *
 * WHAT IT IS FOR
 *
 * Setting a white point means pushing Whites until the brightest thing in the
 * picture is *just* about to lose detail, and one step further is too far. You
 * cannot see that on the picture — the difference between 250 and 255 is
 * nothing to look at. So the picture goes away and only what is being blown is
 * drawn, on black. Push until the first speckles appear, back off. Exposure and
 * Highlights blow highlights too, so they show the same; Shadows and Blacks
 * show what is being crushed, on white.
 *
 * The key is Ctrl, Cmd on macOS (heldViewKey.ts); Lightroom holds Alt, which
 * here already means fine adjustment.
 *
 * WHY IT DOES NOT TOUCH THE PHOTO'S ADJUSTMENTS
 *
 * `showClipping` is saved per photo. A view you hold for two seconds must not
 * be saved, must not mark the photo edited, and must not change the thumbnail —
 * thumbnail cache keys are built from the adjustments, so writing to them mid
 * drag would rebuild the library.
 *
 * `previewOverride` is exactly this: adjustments used for rendering only,
 * never saved. The before/after view already works that way.
 *
 * WHY IT WATCHES THE STORE WHILE IT IS UP
 *
 * The override is a *copy* of the adjustments, so it freezes the moment it is
 * set — and the whole point is to drag the slider while looking at it. So it
 * follows: every change to the real adjustments while the view is up is copied
 * across. Without that the mask shows where the clipping was when you pressed
 * the key, which is worse than useless.
 */

import { useEffect } from 'react';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { holdsViewKey } from './heldViewKey';
import { thresholdViewFor, type ThresholdSlider, type ThresholdView } from './thresholdSliders';

/** A slider found under the pointer: the view it holds, and its label element for the hint. */
export interface SliderHit {
  readonly view: ThresholdView;
  readonly label: Element;
}

/**
 * The slider the pointer is on, if it is one in `sliders`.
 *
 * The sliders carry no id, so a slider is found by its visible label, which is
 * already there and already translated — the same translation the user sees,
 * in every language, with no list of our own. The slider is the nearest block
 * around the pointer holding one range input and some text (the inherited
 * Slider: its label, then its value, then the range); its label is its first
 * span, compared whole. A heading that only *contains* the word, like Colour
 * Grading's Shadows wheel over its Luminance slider, is not the slider's label.
 */
function sliderUnder(target: EventTarget | null, sliders: readonly ThresholdSlider[]): SliderHit | null {
  if (typeof HTMLElement === 'undefined' || !(target instanceof HTMLElement)) {
    return null;
  }
  const RANGE = 'input[type="range"]';
  let el: HTMLElement | null = target;
  for (let depth = 0; el && depth < 6; depth += 1, el = el.parentElement) {
    const ranges = el.matches(RANGE) ? 1 : el.querySelectorAll(RANGE).length;
    if (ranges === 0 || !(el.textContent ?? '').trim()) {
      continue;
    }
    if (ranges > 1) {
      return null; // More than one slider: the pointer is between them.
    }
    const label = el.querySelector('span');
    const view = label ? thresholdViewFor(label.textContent ?? '', sliders) : null;
    return view === null || !label ? null : { view, label };
  }
  return null;
}

/**
 * Listen on `win` for a held key during a drag of a slider `find` recognises,
 * and show its view through `previewOverride`. Returns the cleanup.
 */
export function attachThresholdPreview(
  win: EventTarget,
  find: (target: EventTarget | null) => SliderHit | null,
  hint: string,
): () => void {
  // Which slider is under the pointer, and whether the preview is actually
  // up, are two different facts, so they are two variables: pointer-down sets
  // the slider whether the key is held or not, and only `showing` says the
  // preview is up. Releasing the key clears `showing` and keeps the slider, so
  // pressing it again in the same drag brings the preview back.
  let slider: ThresholdView | null = null;
  let showing: ThresholdView | null = null;
  let dragging = false;
  let held = false;

  const show = (which: ThresholdView) => {
    const state = useEditorStore.getState() as any;
    if (useUIStore.getState().activeView !== 'editor' || !state.selectedImage?.isReady) {
      return;
    }
    // Never on top of somebody else's override — the before/after view
    // uses the same field.
    if (showing === null && state.previewOverride) {
      return;
    }
    showing = which;
    state.setEditor({ previewOverride: { ...state.adjustments, showClipping: which } });
  };

  const hide = () => {
    if (showing === null) {
      return;
    }
    showing = null;
    (useEditorStore.getState() as any).setEditor({ previewOverride: null });
  };

  const update = () => {
    if (dragging && held && slider !== null) {
      show(slider);
    } else {
      hide();
    }
  };

  const onPointerDown = (e: Event) => {
    const hit = find(e.target);
    if (hit === null) {
      return;
    }
    // Remember the slider either way; only `update` decides whether
    // anything is shown.
    slider = hit.view;
    dragging = true;
    held = holdsViewKey(e as PointerEvent);
    update();
  };

  const onPointerUp = () => {
    dragging = false;
    slider = null;
    hide();
  };

  // The key can be pressed and released mid drag, and holding it before the
  // drag starts is the more natural way round.
  const onKey = (e: Event) => {
    held = holdsViewKey(e as KeyboardEvent);
    update();
  };

  // The adjustments move while the slider is dragged, and the override is
  // a copy — so it has to be rewritten each time or the mask is stale.
  const unsubscribe = useEditorStore.subscribe((s: any, prev: any) => {
    if (showing !== null && s.adjustments !== prev.adjustments) {
      show(showing);
    }
  });

  // Nobody discovers a held key on their own. The hint goes on the sliders it
  // applies to, using their own global tooltip, and only while the pointer is
  // over one — so nothing is written into their DOM that outlives the hover.
  let hinted: Element | null = null;
  const onPointerOver = (e: Event) => {
    if (hinted) {
      hinted.removeAttribute('data-tooltip');
      hinted = null;
    }
    const label = find(e.target)?.label;
    if (!label || label.hasAttribute('data-tooltip')) {
      return; // Not one of ours, or theirs wins.
    }
    label.setAttribute('data-tooltip', hint);
    hinted = label;
  };

  win.addEventListener('pointerover', onPointerOver, true);
  win.addEventListener('pointerdown', onPointerDown, true);
  win.addEventListener('pointerup', onPointerUp, true);
  win.addEventListener('keydown', onKey, true);
  win.addEventListener('keyup', onKey, true);
  win.addEventListener('blur', onPointerUp);
  return () => {
    win.removeEventListener('pointerover', onPointerOver, true);
    win.removeEventListener('pointerdown', onPointerDown, true);
    if (hinted) {
      hinted.removeAttribute('data-tooltip');
    }
    win.removeEventListener('pointerup', onPointerUp, true);
    win.removeEventListener('keydown', onKey, true);
    win.removeEventListener('keyup', onKey, true);
    win.removeEventListener('blur', onPointerUp);
    unsubscribe();
    hide();
  };
}

/** `sliders` with their labels translated; keep it the same array between renders. */
export function useThresholdPreview(sliders: readonly ThresholdSlider[], hint: string) {
  useEffect(() => attachThresholdPreview(window, (target) => sliderUnder(target, sliders), hint), [sliders, hint]);
}
