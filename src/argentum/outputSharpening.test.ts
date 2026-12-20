import { describe, expect, it } from 'vitest';
import {
  SHARPEN_OFF,
  chosenAmount,
  chosenMedia,
  isPaper,
  readSharpening,
  withAmount,
  withMedia,
} from './outputSharpening';

describe('the Sharpen for choice', () => {
  it('is Off by default and for a preset saved before it existed', () => {
    expect(chosenMedia(readSharpening(undefined))).toBeNull();
    expect(chosenMedia(readSharpening(null))).toBeNull();
    expect(readSharpening(undefined).enabled).toBe(false);
  });

  it('writes what the Rust side reads: enabled, media and amount', () => {
    const screen = withMedia(SHARPEN_OFF, 'Screen');
    expect(screen).toMatchObject({ enabled: true, media: 'Screen' });
    const matteHigh = withAmount(withMedia(screen, 'MattePaper'), 'High');
    expect(matteHigh).toMatchObject({ enabled: true, media: 'MattePaper', amount: 'High' });
    expect(JSON.parse(JSON.stringify(matteHigh))).toEqual(matteHigh);
  });

  it('keeps the amount when the medium changes, and Off turns it off', () => {
    const high = withAmount(withMedia(SHARPEN_OFF, 'Screen'), 'High');
    const glossy = withMedia(high, 'GlossyPaper');
    expect(chosenAmount(glossy)).toBe('High');
    const off = withMedia(glossy, null);
    expect(off.enabled).toBe(false);
    expect(chosenMedia(off)).toBeNull();
    expect(chosenMedia(withMedia(off, 'Screen'))).toBe('Screen');
  });

  it('shows no medium for Custom, which the panel does not offer', () => {
    expect(chosenMedia({ enabled: true, media: 'Custom' })).toBeNull();
  });

  it('says which choices follow the Resolution row', () => {
    expect(isPaper('MattePaper')).toBe(true);
    expect(isPaper('GlossyPaper')).toBe(true);
    expect(isPaper('Screen')).toBe(false);
    expect(isPaper(null)).toBe(false);
  });

  it('round-trips through a preset', () => {
    const saved = JSON.parse(JSON.stringify({ outputSharpening: withMedia(SHARPEN_OFF, 'Screen') }));
    expect(chosenMedia(readSharpening(saved.outputSharpening))).toBe('Screen');
  });
});
