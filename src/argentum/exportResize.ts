/**
 * The export dialog's Resize: the size it gives the photo, and whether the
 * value typed is one Export can honour. Ours.
 *
 * The pixel limit is not written here: Rust owns it (`export_pixel_limit`,
 * from `mods/export_limits.rs`) and the panel passes it in, so the field and
 * the export refuse the same sizes.
 */

import type { FitValues, ResizeMode } from './ag.generated';

export interface SizePx {
  widthPx: number;
  heightPx: number;
}

/**
 * The exported photo's size after Resize, for the print size beside DPI.
 * Mirrors `calculate_resize_target` in src-tauri/src/export_processing.rs.
 */
export function resizedSizePx(
  widthPx: number,
  heightPx: number,
  mode: string,
  valuePx: number,
  dontEnlarge: boolean,
): SizePx {
  if (dontEnlarge) {
    const edgePx =
      mode === 'longEdge'
        ? Math.max(widthPx, heightPx)
        : mode === 'shortEdge'
          ? Math.min(widthPx, heightPx)
          : mode === 'width'
            ? widthPx
            : heightPx;
    if (edgePx <= valuePx) return { widthPx, heightPx };
  }
  const fixWidth =
    mode === 'longEdge' ? widthPx >= heightPx : mode === 'shortEdge' ? widthPx <= heightPx : mode === 'width';
  return fixWidth
    ? { widthPx: valuePx, heightPx: Math.round(valuePx * (heightPx / widthPx)) }
    : { widthPx: Math.round(valuePx * (widthPx / heightPx)), heightPx: valuePx };
}

export type ResizeCheck = 'ok' | 'invalid' | 'overLimit';

/**
 * Whether a typed Resize value can be exported. `invalid`: not a whole number
 * of at least 1 pixel. `overLimit`: the photo at `source` would have more than
 * `limit` pixels. With no `source` (several photos) or no `limit` (not asked
 * of Rust yet) only the first check applies; Rust refuses an oversized photo
 * either way.
 */
export function checkResize(
  source: SizePx | null,
  mode: string,
  value: number,
  dontEnlarge: boolean,
  limit: number | null,
): ResizeCheck {
  if (!Number.isInteger(value) || value < 1) return 'invalid';
  if (!source || limit === null) return 'ok';
  const size = resizedSizePx(source.widthPx, source.heightPx, mode, value, dontEnlarge);
  return size.widthPx * size.heightPx > limit ? 'overLimit' : 'ok';
}

// ---------------------------------------------------------------------------
// Resize to Fit beyond a single edge: a box, megapixels, a percentage and a
// print size. The sizes are RAWmakase's (6c24b086, fit.rs), worked out in Rust
// by mods/rm_resize_fit.rs; the functions below mirror it for what the panel
// shows before an export, as `resizedSizePx` mirrors the four above. The mode
// names are the Rust type's (`ResizeMode`, generated), not a second list.
// ---------------------------------------------------------------------------

const MM_PER_INCH = 25.4;
export const MEGAPIXELS_MIN = 0.01;
export const MEGAPIXELS_MAX = 900;
export const PERCENT_MIN = 1;
export const PERCENT_MAX_ENLARGING = 1000;

/** The sizes the dropdown offers after today's four (the strict box is left out). */
export const FIT_MODES = ['dimensions', 'megapixels', 'percent', 'printSize'] as const satisfies readonly ResizeMode[];
export type FitModeName = (typeof FIT_MODES)[number];
export const isFitMode = (mode: string): mode is FitModeName => (FIT_MODES as readonly string[]).includes(mode);

/** What a number field starts at when its size is first chosen. */
export const FIT_DEFAULTS = {
  heightPx: 2048,
  megapixels: 12,
  percent: 50,
  widthMm: 150,
  heightMm: 100,
} as const satisfies Required<{ [K in keyof FitValues]: number }>;

/** The numbers the panel holds: a saved preset's, with what it lacks at the default. */
export function readFit(saved: FitValues | null | undefined): Required<{ [K in keyof FitValues]: number }> {
  return {
    heightPx: saved?.heightPx ?? FIT_DEFAULTS.heightPx,
    megapixels: saved?.megapixels ?? FIT_DEFAULTS.megapixels,
    percent: saved?.percent ?? FIT_DEFAULTS.percent,
    widthMm: saved?.widthMm ?? FIT_DEFAULTS.widthMm,
    heightMm: saved?.heightMm ?? FIT_DEFAULTS.heightMm,
  };
}
export type FitNumbers = ReturnType<typeof readFit>;

/** What the export request carries for Resize to Fit; the Rust `ResizeOptions`. */
export interface ResizeRequest extends FitValues {
  mode: string;
  value: number;
  dontEnlarge: boolean;
}

/**
 * The request for the panel's choice. Today's four send exactly the three
 * keys they always did; a new size sends only its own numbers (and `value` 0
 * unless it is the box's width).
 */
export function resizeRequest(mode: string, value: number, dontEnlarge: boolean, fit: FitNumbers): ResizeRequest {
  switch (mode) {
    case 'dimensions':
      return { mode, value, dontEnlarge, heightPx: fit.heightPx };
    case 'megapixels':
      return { mode, value: 0, dontEnlarge, megapixels: fit.megapixels };
    case 'percent':
      return { mode, value: 0, dontEnlarge, percent: fit.percent };
    case 'printSize':
      return { mode, value: 0, dontEnlarge, widthMm: fit.widthMm, heightMm: fit.heightMm };
    default:
      return { mode, value, dontEnlarge };
  }
}

export const mmToPx = (mm: number, ppi: number): number => (mm / MM_PER_INCH) * ppi;
export const pxToMm = (px: number, ppi: number): number => (px / ppi) * MM_PER_INCH;
export const cmToMm = (cm: number): number => cm * 10;
export const mmToCm = (mm: number): number => mm / 10;

function scaleOf(w: number, h: number, request: ResizeRequest, ppi: number): number {
  const long = Math.max(w, h);
  const short = Math.min(w, h);
  const either = (a: number, b: number) => Math.min(Math.max(a, b) / long, Math.min(a, b) / short);
  switch (request.mode) {
    case 'dimensions':
      return either(request.value, request.heightPx ?? NaN);
    case 'megapixels':
      return Math.sqrt(((request.megapixels ?? NaN) * 1e6) / (w * h));
    case 'percent':
      return (request.percent ?? NaN) / 100;
    default:
      return either(mmToPx(request.widthMm ?? NaN, ppi), mmToPx(request.heightMm ?? NaN, ppi));
  }
}

/** The size a `widthPx` x `heightPx` photo is exported at for any request. Mirrors `Fit::size_px`. */
export function resizedSize(source: SizePx, request: ResizeRequest, ppi: number): SizePx {
  if (!isFitMode(request.mode)) {
    return resizedSizePx(source.widthPx, source.heightPx, request.mode, request.value, request.dontEnlarge);
  }
  let scale = scaleOf(source.widthPx, source.heightPx, request, ppi);
  if (!Number.isFinite(scale)) return source;
  if (request.dontEnlarge) scale = Math.min(scale, 1);
  if (scale === 1) return source;
  const long = Math.max(source.widthPx, source.heightPx);
  const longPx = Math.max(1, Math.round(long * scale));
  const k = longPx / long;
  return {
    widthPx: Math.max(1, Math.round(source.widthPx * k)),
    heightPx: Math.max(1, Math.round(source.heightPx * k)),
  };
}

/** The numbers of the request that are not valid for its mode (mirrors `Fit::validate`), or null. */
export function fitProblem(request: ResizeRequest): 'invalid' | null {
  const positive = (v: number | null | undefined) => typeof v === 'number' && Number.isFinite(v) && v > 0;
  switch (request.mode) {
    case 'dimensions':
      return Number.isInteger(request.value) &&
        request.value >= 1 &&
        Number.isInteger(request.heightPx) &&
        (request.heightPx ?? 0) >= 1
        ? null
        : 'invalid';
    case 'megapixels': {
      const v = request.megapixels ?? NaN;
      return v >= MEGAPIXELS_MIN && v <= MEGAPIXELS_MAX ? null : 'invalid';
    }
    case 'percent': {
      const v = request.percent ?? NaN;
      const max = request.dontEnlarge ? 100 : PERCENT_MAX_ENLARGING;
      return v >= PERCENT_MIN && v <= max ? null : 'invalid';
    }
    case 'printSize':
      return positive(request.widthMm) && positive(request.heightMm) ? null : 'invalid';
    default:
      return null;
  }
}

/** `checkResize` for any request: the new sizes' numbers, then the photo over the limit. */
export function checkResizeRequest(
  source: SizePx | null,
  request: ResizeRequest,
  ppi: number,
  limit: number | null,
): ResizeCheck {
  if (!isFitMode(request.mode)) {
    return checkResize(source, request.mode, request.value, request.dontEnlarge, limit);
  }
  if (fitProblem(request)) return 'invalid';
  if (!source || limit === null) return 'ok';
  const size = resizedSize(source, request, ppi);
  return size.widthPx * size.heightPx > limit ? 'overLimit' : 'ok';
}
