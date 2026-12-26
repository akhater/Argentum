import { describe, expect, it } from 'vitest';
import { INITIAL_ADJUSTMENTS, normalizeLoadedAdjustments, type Adjustments } from '../utils/adjustments';
import { AG_DEFAULT_ADJUSTMENTS, EDIT_SECTION_KEYS, initialValues, PROFILE_SECTION } from './editSections';
import { isSectionEdited, type PhotoStart } from './editedSections';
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
