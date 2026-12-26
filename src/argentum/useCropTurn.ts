/**
 * The Crop tool's turn-drag on the editor's image area (argentum/cropTurn.ts). Ours.
 *
 * While held it goes the way the Rotation slider's drag goes (CropPanel.tsx):
 * `liveRotation` turns the photo and refits the crop, and the release commits
 * the angle as one step.
 */

import { useCallback, useEffect, useRef, type PointerEvent } from 'react';
import { useEditorStore } from '../store/useEditorStore';
import type { Adjustments } from '../utils/adjustments';
import { angleAbout, turnedBy, turnsAt } from './cropTurn';

type Press = PointerEvent<HTMLDivElement>;

/** Set on the image area while a press would turn, or is turning (modern.css: the cursor). */
const TURN_ATTR = 'data-ag-turn';

/** Whether this event's place turns the photo: in Crop, with no ruler or guided lines taking it. */
function turnsHere(e: Press): boolean {
  const { isStraightenActive, isGuidedPerspectiveActive } = useEditorStore.getState();
  if (isStraightenActive || isGuidedPerspectiveActive) return false;
  const photo = e.currentTarget.querySelector('.ReactCrop');
  if (!photo) return false;
  const frame = photo.querySelector('.ReactCrop__crop-selection') ?? photo;
  return turnsAt(
    { x: e.clientX, y: e.clientY },
    photo.getBoundingClientRect(),
    frame.getBoundingClientRect(),
    !!(e.target as Element).closest('[data-ord]'),
  );
}

export function useCropTurn(isCropping: boolean, setAdjustments: (update: (prev: Adjustments) => Adjustments) => void) {
  const turn = useRef<{ centre: { x: number; y: number }; from: number; rotation: number; turned: boolean } | null>(
    null,
  );
  const setEditor = useEditorStore((s) => s.setEditor);

  const stop = useCallback(() => {
    if (!turn.current) return;
    turn.current = null;
    setEditor({ liveRotation: null, isRotationActive: false });
  }, [setEditor]);

  // Crop left with the button still down (a key): nothing to commit.
  useEffect(() => {
    if (!isCropping) stop();
  }, [isCropping, stop]);

  /** True when the press began a turn, and is this hook's. */
  const start = (e: Press) => {
    if (!isCropping || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey || !turnsHere(e)) {
      return false;
    }
    const box = e.currentTarget.querySelector('.ReactCrop')!.getBoundingClientRect();
    const centre = { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    turn.current = {
      centre,
      from: angleAbout({ x: e.clientX, y: e.clientY }, centre),
      rotation: useEditorStore.getState().adjustments.rotation || 0,
      turned: false,
    };
    // The crop library leaves a press that is already spoken for (ImageCanvas.tsx).
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    e.currentTarget.toggleAttribute(TURN_ATTR, true);
    return true;
  };

  /** True while turning; otherwise only marks whether a press here would. */
  const move = (e: Press) => {
    const held = turn.current;
    if (!held) {
      e.currentTarget.toggleAttribute(TURN_ATTR, isCropping && e.buttons === 0 && turnsHere(e));
      return false;
    }
    const to = angleAbout({ x: e.clientX, y: e.clientY }, held.centre);
    held.rotation = turnedBy(held.rotation, held.from, to);
    held.turned ||= to !== held.from;
    held.from = to;
    if (held.turned) setEditor({ liveRotation: Math.round(held.rotation * 10) / 10, isRotationActive: true });
    return true;
  };

  /** True when a turn ended here. */
  const end = () => {
    const held = turn.current;
    if (!held) return false;
    // `|| 0`: an angle turned back to nothing is 0, never -0.
    const rotation = Math.round(held.rotation * 10) / 10 || 0;
    stop();
    if (held.turned) setAdjustments((prev) => ({ ...prev, rotation }));
    return true;
  };

  return { start, move, end };
}
