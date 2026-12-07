/**
 * The masks and AI tools painted with strokes on the photo. While one is active, Shift-drag and
 * Ctrl-click belong to the stroke: Shift-drag does not start the straighten line, Ctrl does not
 * pan the crop, and Ctrl double-click does not reset it.
 */

import { Mask } from '../components/panel/right/Masks';

/** The AI tools painted on their own, each in a patch of its own (moved from AIPanel.tsx). */
export const STANDALONE_MASK_TYPES: readonly Mask[] = [Mask.Clone, Mask.Heal, Mask.Liquify, Mask.Retouch];

export const isStandaloneMask = (type?: string): boolean =>
  type !== undefined && (STANDALONE_MASK_TYPES as readonly string[]).includes(type);

// RapidRAW 19427777f: src/components/panel/Editor.tsx (Clone, Heal, Liquify and Retouch paint too)
const PAINTED: ReadonlySet<string> = new Set([Mask.Brush, Mask.Flow, ...STANDALONE_MASK_TYPES]);

/** Whether a mask or AI tool of `type` is painted with strokes. */
export const isPainted = (type: string | undefined): boolean => type !== undefined && PAINTED.has(type);

export const paintsStrokes = (editing: boolean, type: string | undefined): boolean => editing && isPainted(type);
