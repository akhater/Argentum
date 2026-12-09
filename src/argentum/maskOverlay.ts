/**
 * The selected mask's red overlay: shown, or turned off with O, the user's own choice.
 *
 * RAWmakase 3fc76cae1: src/app/develop/tools/mask_tool.rs (MaskTool::overlay,
 * dragging_slider). The overlay hides only while a mask slider is dragged and
 * comes back on release; moving a slider no longer turns the overlay off until
 * O, the rule of RAWmakase d2bafbff that 3fc76cae1 reverses. The hiding while
 * dragging is ImageCanvas's maskOpacity, which also hides it while the pointer
 * is over the mask's sliders. An overlay turned off with O stays off for the
 * next mask. Masks only: the AI panel's patches keep their own rules.
 */

import { create } from 'zustand';

interface MaskOverlayState {
  shown: boolean;
  /** O: on or off. */
  toggle(): void;
}

export const useMaskOverlay = create<MaskOverlayState>((set) => ({
  shown: true,
  toggle: () => set((o) => ({ shown: !o.shown })),
}));
