import { describe, expect, it } from 'vitest';
import { normalizeHexColor } from './ColorField';

describe('normalizeHexColor', () => {
  it('takes a whole colour, with or without its #', () => {
    expect(normalizeHexColor('#FFAA00')).toBe('#ffaa00');
    expect(normalizeHexColor(' 1a2b3c ')).toBe('#1a2b3c');
  });

  // RapidRAW 94cb4f5b6: the collage background took text like this and saved black.
  it('refuses a colour still being typed or mistyped', () => {
    for (const text of ['', '#', '#12', '#12345', '#1234567', 'white', '#ggg000']) {
      expect(normalizeHexColor(text)).toBeNull();
    }
  });
});
