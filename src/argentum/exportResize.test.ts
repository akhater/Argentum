import { describe, expect, it } from 'vitest';
import {
  FIT_DEFAULTS,
  FIT_MODES,
  checkResize,
  checkResizeRequest,
  mmToCm,
  mmToPx,
  pxToMm,
  readFit,
  resizeRequest,
  resizedSize,
  resizedSizePx,
} from './exportResize';

const LIMIT = 400_000_000;
const photo = { widthPx: 6000, heightPx: 4000 };

describe('resizedSizePx', () => {
  it('sets the chosen edge and keeps the aspect ratio', () => {
    expect(resizedSizePx(6000, 4000, 'longEdge', 3000, false)).toEqual({ widthPx: 3000, heightPx: 2000 });
    expect(resizedSizePx(6000, 4000, 'shortEdge', 2000, false)).toEqual({ widthPx: 3000, heightPx: 2000 });
    expect(resizedSizePx(6000, 4000, 'width', 1500, false)).toEqual({ widthPx: 1500, heightPx: 1000 });
    expect(resizedSizePx(6000, 4000, 'height', 1000, false)).toEqual({ widthPx: 1500, heightPx: 1000 });
  });

  it("keeps the photo as it is when Don't enlarge is on and it is smaller", () => {
    expect(resizedSizePx(6000, 4000, 'longEdge', 9000, true)).toEqual(photo);
  });
});

describe('checkResize', () => {
  it.each(['longEdge', 'shortEdge', 'width', 'height'])('accepts a normal value in %s mode', (mode) => {
    expect(checkResize(photo, mode, 2048, false, LIMIT)).toBe('ok');
  });

  it.each([0, -5, NaN, Infinity, 1.5])('refuses %s as invalid', (value) => {
    expect(checkResize(photo, 'longEdge', value, false, LIMIT)).toBe('invalid');
  });

  it('is at the boundary the way Rust is: 400 MP is allowed, one pixel more is not', () => {
    const square = { widthPx: 1000, heightPx: 1000 };
    expect(checkResize(square, 'longEdge', 20_000, false, LIMIT)).toBe('ok');
    expect(checkResize(square, 'longEdge', 20_001, false, LIMIT)).toBe('overLimit');
  });

  it('flags an extra zero in every mode', () => {
    for (const mode of ['longEdge', 'shortEdge', 'width', 'height']) {
      expect(checkResize(photo, mode, 1_000_000, false, LIMIT)).toBe('overLimit');
    }
  });

  it("does not flag a large value when Don't enlarge keeps the photo as it is", () => {
    expect(checkResize(photo, 'longEdge', 1_000_000, true, LIMIT)).toBe('ok');
  });

  it('only checks the value when the photo size or the limit is not known', () => {
    expect(checkResize(null, 'longEdge', 1_000_000, false, LIMIT)).toBe('ok');
    expect(checkResize(photo, 'longEdge', 1_000_000, false, null)).toBe('ok');
    expect(checkResize(null, 'longEdge', 0, false, LIMIT)).toBe('invalid');
  });
});

describe('Resize to Fit beyond a single edge', () => {
  const fit = readFit(null);
  const ask = (mode: string, over: Partial<typeof fit> = {}, value = 2048, dontEnlarge = true) =>
    resizeRequest(mode, value, dontEnlarge, { ...fit, ...over });

  it('sends exactly the three keys for today’s four modes, as a preset saved before did', () => {
    for (const mode of ['longEdge', 'shortEdge', 'width', 'height']) {
      expect(ask(mode)).toEqual({ mode, value: 2048, dontEnlarge: true });
    }
  });

  it('sends each new mode with its own numbers only', () => {
    expect(ask('dimensions', { heightPx: 1350 }, 1080)).toEqual({
      mode: 'dimensions',
      value: 1080,
      dontEnlarge: true,
      heightPx: 1350,
    });
    expect(ask('megapixels', { megapixels: 8 })).toEqual({
      mode: 'megapixels',
      value: 0,
      dontEnlarge: true,
      megapixels: 8,
    });
    expect(ask('percent', { percent: 25 })).toEqual({ mode: 'percent', value: 0, dontEnlarge: true, percent: 25 });
    expect(ask('printSize', { widthMm: 150, heightMm: 100 })).toEqual({
      mode: 'printSize',
      value: 0,
      dontEnlarge: true,
      widthMm: 150,
      heightMm: 100,
    });
  });

  it('offers the four new modes, which are names of the Rust type', () => {
    expect([...FIT_MODES]).toEqual(['dimensions', 'megapixels', 'percent', 'printSize']);
  });

  it('works out the same sizes as the export (the Rust tests’ numbers)', () => {
    const src = { widthPx: 6000, heightPx: 4000 };
    expect(resizedSize(src, ask('dimensions', { heightPx: 1350 }, 1080), 300)).toEqual({
      widthPx: 1350,
      heightPx: 900,
    });
    expect(resizedSize({ widthPx: 4000, heightPx: 6000 }, ask('dimensions', { heightPx: 1350 }, 1080), 300)).toEqual({
      widthPx: 900,
      heightPx: 1350,
    });
    expect(resizedSize(src, ask('megapixels', { megapixels: 6 }), 300)).toEqual({ widthPx: 3000, heightPx: 2000 });
    expect(resizedSize(src, ask('percent', { percent: 25 }), 300)).toEqual({ widthPx: 1500, heightPx: 1000 });
    expect(resizedSize({ widthPx: 6001, heightPx: 4001 }, ask('percent', { percent: 33 }), 300)).toEqual({
      widthPx: 1980,
      heightPx: 1320,
    });
    const print = ask('printSize', { widthMm: 150, heightMm: 100 });
    expect(resizedSize(src, print, 300)).toEqual({ widthPx: 1772, heightPx: 1181 });
    expect(resizedSize(src, print, 600)).toEqual({ widthPx: 3543, heightPx: 2362 });
  });

  it('keeps a smaller photo as it is, unless Don’t Enlarge is off', () => {
    const small = { widthPx: 1200, heightPx: 800 };
    expect(resizedSize(small, ask('percent', { percent: 200 }), 300)).toEqual(small);
    expect(resizedSize(small, ask('percent', { percent: 200 }, 0, false), 300)).toEqual({
      widthPx: 2400,
      heightPx: 1600,
    });
  });

  it('refuses numbers out of range and a size over the limit', () => {
    const src = { widthPx: 6000, heightPx: 4000 };
    expect(checkResizeRequest(src, ask('megapixels', { megapixels: 0 }), 300, LIMIT)).toBe('invalid');
    expect(checkResizeRequest(src, ask('megapixels', { megapixels: 901 }), 300, LIMIT)).toBe('invalid');
    expect(checkResizeRequest(src, ask('percent', { percent: 150 }), 300, LIMIT)).toBe('invalid');
    expect(checkResizeRequest(src, ask('percent', { percent: 150 }, 0, false), 300, LIMIT)).toBe('ok');
    expect(checkResizeRequest(src, ask('printSize', { widthMm: NaN }), 300, LIMIT)).toBe('invalid');
    expect(checkResizeRequest(src, ask('dimensions', { heightPx: 0 }, 1080), 300, LIMIT)).toBe('invalid');
    expect(checkResizeRequest(src, ask('dimensions', { heightPx: 30000 }, 30000, false), 300, LIMIT)).toBe('overLimit');
    expect(checkResizeRequest(src, ask('longEdge', {}, 0), 300, LIMIT)).toBe('invalid');
  });

  it('reads a preset saved before as the defaults, and keeps a saved one through JSON', () => {
    expect(readFit(undefined)).toEqual(FIT_DEFAULTS);
    expect(readFit({})).toEqual(FIT_DEFAULTS);
    const saved = JSON.parse(JSON.stringify({ resizeFit: { ...fit, percent: 25, widthMm: 210, heightMm: 297 } }));
    expect(readFit(saved.resizeFit)).toMatchObject({ percent: 25, widthMm: 210, heightMm: 297 });
  });
});

describe('the printed size of an edge', () => {
  // The panel used to say this with its own constant, 2.54 cm to the inch.
  const before = (px: number, dpi: number) => {
    const cm = (px / dpi) * 2.54;
    return cm < 10 ? cm.toFixed(1) : String(Math.round(cm));
  };
  const after = (px: number, dpi: number) => {
    const cm = mmToCm(pxToMm(px, dpi));
    return cm < 10 ? cm.toFixed(1) : String(Math.round(cm));
  };

  it('reads the same as it did, for every edge and DPI the panel can show', () => {
    for (const dpi of [72, 96, 150, 240, 300, 360, 600, 1200]) {
      for (let px = 1; px <= 30_000; px += 7) expect(after(px, dpi)).toBe(before(px, dpi));
    }
  });

  it('is the inverse of the pixels of a print size', () => {
    expect(pxToMm(300, 300)).toBeCloseTo(25.4, 10);
    expect(pxToMm(mmToPx(150, 300), 300)).toBeCloseTo(150, 9);
  });
});
