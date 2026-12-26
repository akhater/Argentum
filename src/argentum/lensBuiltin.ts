/**
 * The camera's built-in lens correction, filled into the open photo's edit. Ours.
 *
 * Cameras store their lens's distortion, colour fringing and corner shading
 * in the RAW, for the focal length and aperture used: Fujifilm in every RAF,
 * Sony in an ARW, Nikon in a NEF or NRW, a DNG (Leica, DJI's drones, phones,
 * Lightroom's own) as opcodes. The engine's reader for each make says which
 * parts Lightroom applies by default, and so whether the switch starts on.
 * `lens_builtin` (mods/lens_builtin.rs) reads it from the file;
 * this puts it into the edit as `lensBuiltinParams`, with the switch,
 * `lensBuiltin`, at the photo's own default when the edit has none yet. From
 * there it travels like lensfun's numbers: preview, export, masks and the
 * thumbnail all read it from the edit.
 *
 * WHEN
 *
 * The file is asked once per photo per session, as soon as the photo is
 * chosen. The edit is filled the moment the photo is ready, which is before
 * its first render, so opening a photo saves nothing: the edit is only
 * written once something is changed. The same check runs on every change to
 * the editor while the photo is open, so a reset that drops the keys gets
 * them back, with the switch at its default.
 *
 * Not an edit, so not in the history: undoing past it fills it in again.
 */

import { useEffect } from 'react';
import { ag } from './ag';
import { useEditorStore } from '../store/useEditorStore';
import type { Adjustments } from '../utils/adjustments';
import type { BuiltinLens as Found, LensCorrection } from './ag.generated';
export type { LensCorrection, BuiltinLens as Found } from './ag.generated';

/** The edit's keys for it (mods/lens_builtin.rs). */
interface BuiltinEdit {
  lensBuiltin?: boolean;
  lensBuiltinParams?: LensCorrection | null;
  /** The file's distortion is already corrected (mods/lens_applied.rs). */
  lensDistortionApplied?: boolean;
}

const edit = (adjustments: Adjustments) => adjustments as Adjustments & BuiltinEdit;

/** The photo's own tables, when its edit holds them. */
export const builtinTables = (adjustments: Adjustments): LensCorrection | null =>
  edit(adjustments).lensBuiltinParams ?? null;

/** The correction the edit applies: the photo's tables while the switch is on. */
export const builtinInUse = (adjustments: Adjustments): LensCorrection | null =>
  edit(adjustments).lensBuiltin === true ? builtinTables(adjustments) : null;

/**
 * Is there vignetting for the camera's correction to apply? Not where the
 * camera corrected it in the RAW's own data (`in_raw`, Sony's shading): the
 * table is what it applied, and nothing applies it again.
 */
export const builtinCorrectsVignetting = (tables: LensCorrection): boolean =>
  tables.vignetting != null && !tables.in_raw?.vignetting;

/** Does the file say its distortion is already corrected? */
export const distortionApplied = (adjustments: Adjustments): boolean =>
  edit(adjustments).lensDistortionApplied === true;

/** Does the camera's correction in use, or else the lens profile, bend anything? */
export const hasDistortion = (adjustments: Adjustments): boolean => {
  const tables = builtinInUse(adjustments);
  const applied = distortionApplied(adjustments);
  // Already corrected: only what the file itself always applies still does.
  if (tables) return tables.distortion != null && (!applied || (tables.always?.distortion ?? true));
  const lens = adjustments.lensDistortionParams;
  return !applied && [lens?.k1, lens?.k2, lens?.k3].some((k) => Math.abs(k || 0) > 1e-6);
};

/** The edit with the switch set. */
export const withBuiltin = (adjustments: Adjustments, on: boolean): Adjustments =>
  ({ ...adjustments, lensBuiltin: on }) as Adjustments;

/**
 * The edit's keys for it, to spread wherever the photo's geometry is
 * copied out of the edit (AI masks, Show Original), so those see the same
 * correction as the preview.
 */
export const builtinKeys = (adjustments: Adjustments): BuiltinEdit => {
  const { lensBuiltin, lensBuiltinParams, lensDistortionApplied } = edit(adjustments);
  return { lensBuiltin, lensBuiltinParams, lensDistortionApplied };
};

/** Spread into a reset: the switch goes back to the photo's own default. */
export const LENS_BUILTIN_RESET = { lensBuiltin: undefined } as Partial<Adjustments>;

/** Per path, for the session: a file's tables do not change while the app runs. */
const asked = new Map<string, Promise<Found>>();

/** What `lens_builtin` answers for `path`, asked once per session. */
export const ask = (path: string): Promise<Found> => {
  let answer = asked.get(path);
  if (!answer) {
    answer = ag('lens_builtin', { path });
    asked.set(path, answer);
    answer.catch(() => asked.delete(path));
  }
  return answer;
};

/**
 * The edit with the file's tables filled in, or `null` when it needs nothing.
 * An edit whose switch is on keeps the tables it was saved with, so a newer
 * reader never moves a photo already corrected, and the preview stays what
 * an export of the saved edit renders. Any other edit takes the file's.
 */
export const filled = (
  adjustments: Adjustments,
  correction: LensCorrection,
  defaultOn: boolean,
): Adjustments | null => {
  const current = edit(adjustments);
  if (current.lensBuiltin === true && current.lensBuiltinParams) return null;
  const same = JSON.stringify(current.lensBuiltinParams ?? null) === JSON.stringify(correction);
  if (same && current.lensBuiltin !== undefined) return null;
  return {
    ...adjustments,
    lensBuiltinParams: correction,
    lensBuiltin: current.lensBuiltin ?? defaultOn,
  } as Adjustments;
};

/** The edit marked as the file says, or `null` when it needs no mark. */
export const marked = (adjustments: Adjustments, applied: boolean): Adjustments | null =>
  applied && !distortionApplied(adjustments)
    ? ({ ...adjustments, lensDistortionApplied: true } as Adjustments)
    : null;

/** Fills the open photo's edit in, once it is this photo's and when it lacks a key. */
const fillFor = (path: string, found: Found) => {
  // The tables last found to need nothing, so most changes compare a reference.
  let checked: unknown = null;
  return () => {
    const { selectedImage, adjustments, setEditor } = useEditorStore.getState();
    // isReady: until then the adjustments may still be the last photo's.
    if (selectedImage?.path !== path || !selectedImage.isReady) return;
    const mark = marked(adjustments, found.distortionApplied);
    if (mark) {
      setEditor({ adjustments: mark });
      return;
    }
    if (!found.correction) return;
    const current = edit(adjustments);
    if (current.lensBuiltin !== undefined && current.lensBuiltinParams === checked) return;
    const next = filled(adjustments, found.correction, found.defaultOn);
    if (!next) {
      checked = current.lensBuiltinParams;
      return;
    }
    checked = found.correction;
    setEditor({ adjustments: next });
  };
};

/** Mounted once, in Argentum.tsx. */
export function useLensBuiltinOnOpen() {
  const path = useEditorStore((s) => s.selectedImage?.path);

  useEffect(() => {
    if (!path) return;
    let stopped = false;
    let unsubscribe = () => {};
    ask(path)
      .then((found) => {
        if (stopped || (!found.correction && !found.distortionApplied)) return;
        const fill = fillFor(path, found);
        fill();
        unsubscribe = useEditorStore.subscribe(fill);
      })
      .catch((err) => console.error('Built-in lens correction could not be read:', path, err));
    return () => {
      stopped = true;
      unsubscribe();
    };
  }, [path]);
}

/** The lensfun choice's look while the camera's correction replaces it. */
export const LENSFUN_UNUSED = 'opacity-50 grayscale pointer-events-none';
