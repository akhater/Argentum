// How an open photo's edit gets the camera's lens tables (filled in argentum/lensBuiltin.ts).
import { describe, expect, it } from 'vitest';
import {
  builtinCorrectsVignetting,
  builtinKeys,
  filled,
  hasDistortion,
  marked,
  type LensCorrection,
} from './lensBuiltin';
import type { Adjustments } from '../utils/adjustments';

const tables = (corner: number): LensCorrection => ({
  source: 'Fujifilm built-in',
  default_on: true,
  vignetting: { knots: [0, 1], values: [1, corner] },
  distortion: null,
  chromatic: null,
});
const asEdit = (keys: object) => ({ exposure: 0.5, ...keys }) as unknown as Adjustments;

describe('the vignetting the camera’s correction applies', () => {
  it('is its table, unless the camera corrected the vignetting in the RAW', () => {
    expect(builtinCorrectsVignetting(tables(1.5))).toBe(true);
    expect(builtinCorrectsVignetting({ ...tables(1.5), vignetting: null })).toBe(false);
    const in_raw = { distortion: false, chromatic: false, vignetting: true };
    expect(builtinCorrectsVignetting({ ...tables(1.5), in_raw })).toBe(false);
    expect(builtinCorrectsVignetting({ ...tables(1.5), in_raw: { ...in_raw, vignetting: false } })).toBe(true);
  });
});

describe('the camera tables an edit gets', () => {
  it('fills a photo with no edit yet, the switch at the photo’s default', () => {
    expect(filled(asEdit({}), tables(1.5), true)).toEqual(
      asEdit({ lensBuiltinParams: tables(1.5), lensBuiltin: true }),
    );
    expect(filled(asEdit({}), tables(1.5), false)).toMatchObject({ lensBuiltin: false });
  });

  it('keeps a stored switch, on or off', () => {
    expect(filled(asEdit({ lensBuiltin: false }), tables(1.5), true)).toMatchObject({ lensBuiltin: false });
    expect(filled(asEdit({ lensBuiltin: true }), tables(1.5), false)).toMatchObject({ lensBuiltin: true });
  });

  it('keeps the tables a switched-on edit was saved with when the file now reads differently', () => {
    const saved = asEdit({ lensBuiltin: true, lensBuiltinParams: tables(1.4) });
    expect(filled(saved, tables(1.5), true)).toBeNull();
  });

  it('gives a switched-off edit the file’s tables, so turning it on uses them', () => {
    const saved = asEdit({ lensBuiltin: false, lensBuiltinParams: tables(1.4) });
    expect(filled(saved, tables(1.5), true)).toMatchObject({ lensBuiltin: false, lensBuiltinParams: tables(1.5) });
  });

  it('changes nothing when the edit already holds the file’s tables', () => {
    expect(filled(asEdit({ lensBuiltin: false, lensBuiltinParams: tables(1.5) }), tables(1.5), true)).toBeNull();
    expect(filled(asEdit({ lensBuiltin: true, lensBuiltinParams: tables(1.5) }), tables(1.5), true)).toBeNull();
  });

  it('fills a switched-on edit that lost its tables', () => {
    expect(filled(asEdit({ lensBuiltin: true, lensBuiltinParams: null }), tables(1.5), false)).toMatchObject({
      lensBuiltin: true,
      lensBuiltinParams: tables(1.5),
    });
  });
});

describe('a file whose distortion is already corrected', () => {
  const lens = { lensDistortionParams: { k1: -0.05, k2: 0, k3: 0 } };
  const bent = { ...tables(1.5), distortion: { knots: [0, 1], values: [1, 1.03] } };

  it('is marked once, and the mark goes wherever the lens keys are copied', () => {
    expect(marked(asEdit({}), false)).toBeNull();
    const next = marked(asEdit({}), true)!;
    expect(next).toMatchObject({ lensDistortionApplied: true });
    expect(marked(next, true)).toBeNull();
    expect(builtinKeys(next).lensDistortionApplied).toBe(true);
  });

  it('takes no distortion from a profile or from tables standing in for one', () => {
    expect(hasDistortion(asEdit(lens))).toBe(true);
    expect(hasDistortion(asEdit({ ...lens, lensDistortionApplied: true }))).toBe(false);
    const standsIn = { ...bent, always: { distortion: false, chromatic: true, vignetting: true } };
    const on = { lensBuiltin: true, lensDistortionApplied: true };
    expect(hasDistortion(asEdit({ ...on, lensBuiltinParams: standsIn }))).toBe(false);
    expect(hasDistortion(asEdit({ ...on, lensBuiltinParams: bent }))).toBe(true);
  });
});
