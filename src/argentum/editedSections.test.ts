import { describe, expect, it } from 'vitest';
import { INITIAL_ADJUSTMENTS, normalizeLoadedAdjustments, type Adjustments } from '../utils/adjustments';
import { AG_DEFAULT_ADJUSTMENTS, EDIT_SECTION_KEYS, initialValues, PROFILE_SECTION } from './editSections';
import { isSectionEdited, isGeometryPageEdited, isTabEdited, type PhotoStart } from './editedSections';
import { DNG_STANDARD_SHARPEN, SHARPEN_DEFAULTS } from './sharpenSettings';

const SECTIONS = [...Object.keys(EDIT_SECTION_KEYS), PROFILE_SECTION];
const RAW: PhotoStart = { isRaw: true, asShot: { temperature: 5200, tint: 4 }, cameraProfile: 'camera.dcp' };

const fresh = (changes: Record<string, unknown> = {}) =>
  ({
    ...normalizeLoadedAdjustments({ ...INITIAL_ADJUSTMENTS, ...AG_DEFAULT_ADJUSTMENTS } as unknown as Adjustments),
    ...changes,
  }) as Adjustments;

const editedIn = (changes: Record<string, unknown>, photo = RAW) =>
  SECTIONS.filter((section) => isSectionEdited(fresh(changes), section, photo));

describe('which sections are edited', () => {
  it('none on a new photo, RAW or not', () => {
    expect(editedIn({})).toEqual([]);
    expect(editedIn({}, { isRaw: false })).toEqual([]);
  });

  it('the section that holds the slider, and only it', () => {
    expect(editedIn({ exposure: 0.35 })).toEqual(['basic']);
    expect(editedIn({ curveMode: 'parametric' })).toEqual(['curves']);
    expect(editedIn({ hue: 5 })).toEqual(['color']);
    expect(editedIn({ lumaNoiseReduction: 10 })).toEqual(['details']);
    expect(editedIn({ vignetteAmount: -18 })).toEqual(['effects']);
    expect(editedIn({ rawToneRendering: 'linear' })).toEqual([PROFILE_SECTION]);
  });

  it('not after the slider is put back, nor after a reset', () => {
    expect(editedIn({ exposure: 0 })).toEqual([]);
    const all = Object.values(EDIT_SECTION_KEYS).flat();
    expect(editedIn({ exposure: 1, hue: 3, ...initialValues(all) })).toEqual([]);
  });

  it('a section switched off', () => {
    expect(editedIn({ sectionVisibility: { effects: false } })).toEqual(['effects']);
  });

  it("not the camera's own white balance, however it is stored", () => {
    expect(editedIn({ whiteBalance: { temperature: 5200.2, tint: 4 } })).toEqual([]);
    expect(editedIn({ whiteBalance: { temperature: 6500, tint: 10 } })).toEqual(['basic']);
    expect(editedIn({ temperature: 8 })).toEqual(['basic']);
    // A note of what Auto measured changes nothing by itself.
    expect(editedIn({ whiteBalanceAuto: { temperature: 6000, tint: 2 } })).toEqual([]);
  });

  it("not the profile new photos from this camera open with, nor the app's own fitted curve", () => {
    expect(editedIn({ cameraProfile: 'camera.dcp' })).toEqual([]);
    expect(editedIn({ cameraProfile: null })).toEqual([]);
    expect(editedIn({ cameraProfile: 'other.dcp' })).toEqual([PROFILE_SECTION]);
    expect(editedIn({ rawToneCurve: [{ x: 0, y: 0 }], rawToneCurveMode: 'cameraLook' })).toEqual([]);
  });

  it('not the sharpening a RAW starts with, stored or not', () => {
    expect(editedIn({ agSharpen: { ...SHARPEN_DEFAULTS, ...DNG_STANDARD_SHARPEN } })).toEqual([]);
    expect(editedIn({ agSharpen: { captureAmount: SHARPEN_DEFAULTS.captureAmount } })).toEqual([]);
    expect(editedIn({ agSharpen: { amount: 60 } })).toEqual(['details']);
  });
});

describe('the dot on the Crop and Masks tabs', () => {
  const photo = {
    isRaw: true,
    size: { width: 6000, height: 4000 },
    cameraCrop: { unit: 'px' as const, x: 1000, y: 0, width: 4000, height: 4000 },
  };
  const tab = (name: 'crop' | 'masks' | 'retouch', changes: object) =>
    isTabEdited({ ...initialValues([]), ...changes } as never, name, photo);

  it('has none on an untouched photo, whatever the app filled in', () => {
    expect(tab('crop', {})).toBe(false);
    expect(tab('crop', { crop: photo.cameraCrop, aspectRatio: 1 })).toBe(false);
    expect(tab('crop', { crop: { unit: 'px', x: 0, y: 0, width: 6000, height: 4000 }, aspectRatio: 1.5 })).toBe(false);
    expect(tab('crop', { lensCorrectionMode: 'auto', lensMaker: 'Sigma', lensModel: '35mm' })).toBe(false);
    expect(tab('masks', { masks: [] })).toBe(false);
  });

  it('lights for a crop, a turn, a lens chosen by hand and a mask', () => {
    expect(tab('crop', { crop: { unit: 'px', x: 10, y: 0, width: 3000, height: 2000 } })).toBe(true);
    expect(tab('crop', { rotation: 1.5 })).toBe(true);
    expect(tab('crop', { lensCorrectionMode: 'manual', lensMaker: 'Sigma' })).toBe(true);
    expect(tab('masks', { masks: [{ id: 'a' }] })).toBe(true);
    expect(tab('retouch', { aiPatches: [] })).toBe(false);
    expect(tab('retouch', { aiPatches: [{ id: 'p', subMasks: [{ type: 'heal' }] }] })).toBe(true);
    expect(tab('masks', { aiPatches: [{ id: 'p', subMasks: [{ type: 'heal' }] }] })).toBe(false);
    expect(tab('retouch', { aiPatches: [{ id: 'r', subMasks: [{ type: 'radial' }] }] })).toBe(false);
    expect(tab('masks', { aiPatches: [{ id: 'r', subMasks: [{ type: 'radial' }] }] })).toBe(true);
  });

  it('puts the dot on the Geometry group that holds the change', () => {
    const groups = (changes: object) =>
      (['crop', 'optics'] as const).filter((page) =>
        isGeometryPageEdited({ ...initialValues([]), ...changes } as never, page, photo),
      );
    expect(groups({})).toEqual([]);
    expect(groups({ rotation: 1.5 })).toEqual(['crop']);
    expect(groups({ lensCorrectionMode: 'manual', lensMaker: 'Sigma' })).toEqual(['optics']);
    expect(groups({ sectionVisibility: { lens: false } })).toEqual(['optics']);
    expect(tab('crop', { sectionVisibility: { lens: false } })).toBe(true);
  });

  it('counts the fringe sliders, and the camera’s correction only off its default', () => {
    const dotted = (changes: object, cameraCorrectionOn?: boolean) => {
      const adjustments = { ...initialValues([]), ...changes } as never;
      const start = { ...photo, cameraCorrectionOn };
      const group = isGeometryPageEdited(adjustments, 'optics', start);
      expect(isTabEdited(adjustments, 'crop', start)).toBe(group);
      return group;
    };
    expect(dotted({ chromaticAberrationRedCyan: 0, chromaticAberrationBlueYellow: 0 })).toBe(false);
    expect(dotted({ chromaticAberrationRedCyan: 4 })).toBe(true);
    expect(dotted({ chromaticAberrationBlueYellow: -4 })).toBe(true);
    expect(dotted({ lensBuiltin: true }, true)).toBe(false);
    expect(dotted({ lensBuiltin: false }, true)).toBe(true);
    expect(dotted({ lensBuiltin: true }, false)).toBe(true);
    // No correction in the file, or not answered yet.
    expect(dotted({ lensBuiltin: false })).toBe(false);
  });
});
