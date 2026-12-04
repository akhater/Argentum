import { describe, expect, it } from 'vitest';
import {
  CAMERA_LOOK,
  CAMERA_LOOK_OFF,
  cameraLookOf,
  cameraLookOnto,
  fujiGroups,
  fujiNameOf,
  fujiRendering,
  isCameraLook,
  lutSwap,
} from './cameraLooks';
import { lutKeys } from './filmLookInput';
import { lookKeys, lookOnto, PROVIDER_LOOK_PATH, providerLookOff } from './providerLook';

const CHROME = 'fujiLook:Classic Chrome-ish';
const filmLut = { ...lutKeys('C:/app/film_luts/Portra 400.cube', true), lutSize: 33, lutIntensity: 80 };
const ownLut = { ...lutKeys('C:/luts/teal.cube', false), lutSize: 33, lutIntensity: 100 };

describe('camera looks are renderings, stored as before', () => {
  it('knows Camera Look and every Fuji-ish look, and nothing technical', () => {
    expect(isCameraLook(CAMERA_LOOK)).toBe(true);
    expect(isCameraLook(CHROME)).toBe(true);
    for (const technical of ['default', 'baseCurve', 'autoMatched', 'dngStandard', 'linear']) {
      expect(isCameraLook(technical)).toBe(false);
    }
  });

  it('writes the same rendering value the Rendering menu wrote', () => {
    expect(fujiRendering('Classic Chrome-ish')).toBe(CHROME);
    expect(cameraLookOnto({}, CHROME)).toEqual({
      rawToneRendering: CHROME,
      rawToneCurve: null,
      rawToneCurveMode: null,
    });
    expect(fujiNameOf(CHROME)).toBe('Classic Chrome-ish');
    expect(fujiNameOf(CAMERA_LOOK)).toBeNull();
  });

  it('reads the look on an edit; an edit that says nothing has none', () => {
    expect(cameraLookOf({ rawToneRendering: CAMERA_LOOK })).toBe(CAMERA_LOOK);
    expect(cameraLookOf({ rawToneRendering: 'linear' })).toBeNull();
    expect(cameraLookOf({})).toBeNull();
    expect(cameraLookOf(null)).toBeNull();
  });

  it('comes off to DNG Standard', () => {
    expect(CAMERA_LOOK_OFF).toEqual({ rawToneRendering: 'dngStandard', rawToneCurve: null, rawToneCurveMode: null });
  });

  it('splits the Fuji-ish looks into colour and black and white, in their order', () => {
    const names = ['Provia-ish', 'Monochrome-ish', 'Acros +R-ish', 'Classic Neg-ish', 'Sepia-ish'];
    expect(fujiGroups(names)).toEqual({
      colour: ['Provia-ish', 'Classic Neg-ish'],
      blackAndWhite: ['Monochrome-ish', 'Acros +R-ish', 'Sepia-ish'],
    });
  });
});

describe('a camera look and a film LUT replace each other', () => {
  it('a camera look takes a film LUT off', () => {
    const photo = { rawToneRendering: 'dngStandard', ...filmLut };
    expect(cameraLookOnto(photo, CAMERA_LOOK)).toMatchObject({
      rawToneRendering: CAMERA_LOOK,
      lutPath: null,
      lutIsSceneReferred: false,
    });
  });

  it('a camera look leaves the user’s own LUT on, which goes on top', () => {
    const photo = { rawToneRendering: 'dngStandard', ...ownLut };
    const change = cameraLookOnto(photo, CHROME);
    expect(change).not.toHaveProperty('lutPath');
    expect({ ...photo, ...change }).toMatchObject({ rawToneRendering: CHROME, lutPath: 'C:/luts/teal.cube' });
  });

  it('a film LUT takes a camera look off; the user’s own LUT does not', () => {
    expect(lutSwap({ rawToneRendering: CHROME }, true)).toEqual(CAMERA_LOOK_OFF);
    expect(lutSwap({ rawToneRendering: CHROME }, false)).toEqual({});
    expect(lutSwap({ rawToneRendering: 'autoMatched' }, true)).toEqual({});
  });

  it('a film LUT over a provider look keeps out the camera look that look gives back', () => {
    const photo = { rawToneRendering: CHROME };
    const withProvider = { ...photo, ...lookOnto(photo, lookKeys('X-T5', 'velvia', 'Velvia')) };
    expect(withProvider.rawToneRendering).toBe('linear');
    const change = { ...providerLookOff(withProvider), ...lutSwap(withProvider, true), ...filmLut };
    expect({ ...withProvider, ...change }.rawToneRendering).toBe('dngStandard');
  });

  it('a camera look takes a provider look off and gives back no Linear of its own', () => {
    const photo = { rawToneRendering: 'dngStandard' };
    const withProvider = { ...photo, ...lookOnto(photo, lookKeys('X-T5', 'velvia', 'Velvia')) };
    expect(withProvider.lutPath).toBe(PROVIDER_LOOK_PATH);
    const after = { ...withProvider, ...cameraLookOnto(withProvider, CAMERA_LOOK) };
    expect(after).toMatchObject({ rawToneRendering: CAMERA_LOOK, lutPath: null, agProviderLook: null });
  });
});
