/**
 * The masks and AI tools painted with strokes on the photo. While one is active, Shift-drag and
 * Ctrl-click belong to the stroke: Shift-drag does not start the straighten line, Ctrl does not
 * pan the crop, and Ctrl double-click does not reset it.
 */

import { Mask } from '../components/panel/right/Masks';

// RapidRAW 19427777f: src/components/panel/Editor.tsx (Clone, Heal, Liquify and Retouch paint too)
const PAINTED: ReadonlySet<string> = new Set([
  Mask.Brush,
  Mask.Flow,
  Mask.Clone,
  Mask.Heal,
  Mask.Liquify,
  Mask.Retouch,
]);

export const paintsStrokes = (editing: boolean, type: string | undefined): boolean =>
  editing && type !== undefined && PAINTED.has(type);
