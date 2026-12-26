/**
 * Turning the photo by dragging outside the crop frame: where a press turns,
 * and by how much.
 *
 * RAWmakase PR 1756, src/app/develop/tools/crop_drag.rs (`grip_at`: outside the
 * frame and its handles turns) and docs/transform.md "Turning" (the angle
 * follows the pointer around the photo's centre, stops at 45 degrees and turns
 * back at once), commit d7785929, MIT. The code is ours. One rule differs:
 * theirs turns from anywhere outside, but here a press on the photo farther
 * than TURN_BAND_PX from the frame still draws a new crop, as before.
 */

/** How far outside the frame, on the photo, a press still turns. Off the photo any press does. */
export const TURN_BAND_PX = 40;
/** As far as the Rotation slider goes (CropPanel.tsx). */
export const MAX_TURN_DEG = 45;

interface Point {
  x: number;
  y: number;
}

export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

const distanceOutside = ({ x, y }: Point, { left, top, right, bottom }: Box) =>
  Math.hypot(Math.max(left - x, 0, x - right), Math.max(top - y, 0, y - bottom));

/** Whether a press at `at` turns the photo. A handle keeps its press. */
export function turnsAt(at: Point, photo: Box, frame: Box, onHandle: boolean): boolean {
  if (onHandle) return false;
  const fromFrame = distanceOutside(at, frame);
  if (fromFrame === 0) return false;
  return distanceOutside(at, photo) > 0 || fromFrame <= TURN_BAND_PX;
}

/** The pointer's direction from `centre`, in degrees, clockwise on screen. */
export const angleAbout = (at: Point, centre: Point) => (Math.atan2(at.y - centre.y, at.x - centre.x) * 180) / Math.PI;

/** `rotation` after the pointer goes from direction `from` to `to`. */
export function turnedBy(rotation: number, from: number, to: number): number {
  const delta = ((((to - from + 180) % 360) + 360) % 360) - 180;
  return Math.max(-MAX_TURN_DEG, Math.min(MAX_TURN_DEG, rotation + delta));
}
