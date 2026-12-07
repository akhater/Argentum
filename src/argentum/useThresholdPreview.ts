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
import { viewDeclaredAt, type ThresholdView } from './thresholdSliders';

/**
 * Listen on `win` for a held key during a drag of a slider whose view `find`
 * reads, and show that view through `previewOverride`. Returns the cleanup.
 */
export function attachThresholdPreview(
  win: EventTarget,
  find: (target: EventTarget | null) => ThresholdView | null,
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
  // The override this put up: only that one is rewritten or taken down.
  let ours: object | null = null;

  const show = (which: ThresholdView) => {
    const state = useEditorStore.getState() as any;
    if (useUIStore.getState().activeView !== 'editor' || !state.selectedImage?.isReady) {
      return;
    }
    // Never on top of somebody else's override - the before/after view
    // uses the same field, and may be turned on during the hold.
    if (state.previewOverride && state.previewOverride !== ours) {
      return;
    }
    showing = which;
    ours = { ...state.adjustments, showClipping: which };
    state.setEditor({ previewOverride: ours });
  };

  const hide = () => {
    if (showing === null) {
      return;
    }
    showing = null;
    const state = useEditorStore.getState() as any;
    if (state.previewOverride === ours) {
      state.setEditor({ previewOverride: null });
    }
    ours = null;
  };

  const update = () => {
    if (dragging && held && slider !== null) {
      show(slider);
    } else {
      hide();
    }
  };

  const onPointerDown = (e: Event) => {
    const view = find(e.target);
    if (view === null) {
      return;
    }
    // Remember the slider either way; only `update` decides whether
    // anything is shown.
    slider = view;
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

  win.addEventListener('pointerdown', onPointerDown, true);
  win.addEventListener('pointerup', onPointerUp, true);
  // A pen or touch the system takes over ends the drag with no pointerup.
  win.addEventListener('pointercancel', onPointerUp, true);
  win.addEventListener('keydown', onKey, true);
  win.addEventListener('keyup', onKey, true);
  win.addEventListener('blur', onPointerUp);
  return () => {
    win.removeEventListener('pointerdown', onPointerDown, true);
    win.removeEventListener('pointerup', onPointerUp, true);
    win.removeEventListener('pointercancel', onPointerUp, true);
    win.removeEventListener('keydown', onKey, true);
    win.removeEventListener('keyup', onKey, true);
    win.removeEventListener('blur', onPointerUp);
    unsubscribe();
    hide();
  };
}

/** The held views on the sliders that declare one (Slider's `clippingView`). */
export function useThresholdPreview() {
  useEffect(() => attachThresholdPreview(window, viewDeclaredAt), []);
}
