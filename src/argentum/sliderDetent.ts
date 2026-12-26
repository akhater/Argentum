/**
 * The catch at a slider's default: dragged back towards it, the knob holds
 * there; Shift passes it.
 *
 * RAWmakase PR 1761, src/app/ui/widgets.rs (`DragDetent`, `detent_position` and
 * the drag in `slider_styled`), commit ef11cc55, MIT: the same rule, with
 * shorter distances. Theirs (arm 6, catch 4.5, escape 6, back in step by 18)
 * suit a track twice as long as ours; on ours they would swallow a third of a
 * stop of Exposure. Every distance is in screen pixels along the track, never
 * in the slider's own units. Theirs also snaps a plain click beside the
 * default; a click here still lands where it is.
 */

/** How far from the default a drag must have been before coming back catches. */
export const ARM_PX = 5;
/** A drag coming back this close to the default catches. */
export const CATCH_PX = 3;
/** A caught knob lets go past this. */
export const ESCAPE_PX = 4;
/** Where a released knob is back under the pointer, so it neither jumps nor lags. */
export const SYNC_PX = 12;

export interface Detent {
  state: 'free' | 'caught' | 'catchingUp';
  armed: boolean;
}

/** A drag starting `offset` px from the default. */
export const startDetent = (offset: number): Detent => ({ state: 'free', armed: Math.abs(offset) > ARM_PX });

/** The drag's next state as the pointer goes from `from` to `to`, both px from the default. */
export function moveDetent(detent: Detent, from: number, to: number, fine: boolean): Detent {
  const distance = Math.abs(to);
  if (fine) return { state: 'free', armed: distance > ARM_PX };

  if (detent.state === 'caught') {
    if (distance <= ESCAPE_PX) return detent;
    return distance >= SYNC_PX ? { state: 'free', armed: true } : { state: 'catchingUp', armed: false };
  }
  if (detent.state === 'catchingUp') {
    if (distance <= ESCAPE_PX) return { state: 'caught', armed: detent.armed };
    return distance >= SYNC_PX ? { state: 'free', armed: true } : detent;
  }
  const crossed = (from < 0 && to >= 0) || (from > 0 && to <= 0);
  const approaching = distance < Math.abs(from);
  if (detent.armed && from !== to && distance <= ESCAPE_PX && (crossed || (approaching && distance <= CATCH_PX))) {
    return { state: 'caught', armed: detent.armed };
  }
  return distance > ARM_PX ? { state: 'free', armed: true } : detent;
}

/** Where the knob shows, in px from the default, for a pointer `offset` px from it. */
export function detentOffset({ state }: Detent, offset: number): number {
  const distance = Math.abs(offset);
  if (state === 'caught') return 0;
  if (state === 'free' || distance >= SYNC_PX) return offset;
  if (distance <= ESCAPE_PX) return 0;
  return Math.sign(offset) * (distance - ESCAPE_PX) * (SYNC_PX / (SYNC_PX - ESCAPE_PX));
}

/** One drag's catch: the positions are the track's own, `pixels` its length on screen. */
export interface DetentDrag {
  detent: Detent;
  /** The default's place on the track. */
  home: number;
  pixelsPerUnit: number;
  fine: boolean;
}

/** A catch for a drag starting at `position`, or null for a default at either end of the track. */
export function startDrag(position: number, home: number, min: number, max: number, pixels: number): DetentDrag | null {
  if (!(home > min && home < max)) return null;
  const pixelsPerUnit = pixels / (max - min);
  return { detent: startDetent((position - home) * pixelsPerUnit), home, pixelsPerUnit, fine: false };
}

export interface DetentMove {
  drag: DetentDrag;
  /** The pointer's place, unheld: what the next move adds to. */
  raw: number;
  /** Where the knob shows. */
  shown: number;
  /** Held at the default: the value is the default itself, whatever the step. */
  caught: boolean;
}

/** The pointer moves `delta` track units from `raw`. */
export function moveDrag(drag: DetentDrag, raw: number, delta: number, fine: boolean): DetentMove {
  const { home, pixelsPerUnit } = drag;
  // Shift pressed mid-catch carries on from where the knob shows, not from the pointer.
  const start =
    fine && !drag.fine ? home + detentOffset(drag.detent, (raw - home) * pixelsPerUnit) / pixelsPerUnit : raw;
  const next = start + delta;
  const offset = (next - home) * pixelsPerUnit;
  const detent = moveDetent(drag.detent, (start - home) * pixelsPerUnit, offset, fine);
  return {
    drag: { ...drag, detent, fine },
    raw: next,
    shown: home + detentOffset(detent, offset) / pixelsPerUnit,
    caught: detent.state === 'caught',
  };
}
