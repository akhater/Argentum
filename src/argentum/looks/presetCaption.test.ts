import { describe, expect, it } from 'vitest';
import { captionOf, presetChanges } from './presetCaption';

const photo = { highlights: 0, shadows: 34, contrast: 0, exposure: 0, curves: { luma: [] } };

describe('the line under the list while a preset is pointed at', () => {
  it('names what the preset would change, with the new values, and counts the rest', () => {
    const preset = { highlights: -48, contrast: -22, exposure: 0.5, shadows: 34, curves: { luma: [1] } };
    const changes = presetChanges(photo, preset);
    expect(changes).toEqual(['Highlights -48', 'Contrast -22', 'Exposure +0.5', 'Curves']);
    expect(captionOf(changes, '+{count} more')).toBe('Highlights -48 · Contrast -22 · Exposure +0.5 · +1 more');
  });

  it('says nothing for what the photo has already, or what only comes along', () => {
    expect(presetChanges(photo, { shadows: 34, sectionVisibility: {}, lutPath: 'a.cube' })).toEqual([]);
    expect(captionOf([], '+{count} more')).toBe('');
  });

  it('names a setting the preset would put back to zero', () => {
    expect(presetChanges(photo, { shadows: 0 })).toEqual(['Shadows 0']);
  });
});
