import { describe, expect, it, vi } from 'vitest';
import { isLightPalette, resolveTheme, systemIsLight, useEditorLayout } from './editorLayout';

// The two files' text, as Vite reads it.
const sources = import.meta.glob(['../../App.tsx', '../../components/adjustments/Curves.tsx'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;
const source = (path: string) => sources[`../../${path}`];

describe('the System palette', () => {
  it('is Light when the system is light and Grey when it is dark', () => {
    expect(resolveTheme('system', true)).toBe('light');
    expect(resolveTheme('system', false)).toBe('grey');
  });

  it('leaves the chosen palettes as they are, whatever the system says', () => {
    for (const light of [true, false]) {
      expect(resolveTheme('grey', light)).toBe('grey');
      expect(resolveTheme('deep', light)).toBe('deep');
      expect(resolveTheme('light', light)).toBe('light');
    }
  });

  it('reads the system setting now, and re-reads it when it changes', () => {
    let matches = false;
    const listeners = new Set<() => void>();
    vi.stubGlobal('window', {
      matchMedia: () => ({
        get matches() {
          return matches;
        },
        addEventListener: (_: string, l: () => void) => listeners.add(l),
        removeEventListener: (_: string, l: () => void) => listeners.delete(l),
      }),
    });
    try {
      expect(systemIsLight()).toBe(false);
      matches = true;
      listeners.forEach((l) => l());
      expect(systemIsLight()).toBe(true);
      expect(resolveTheme('system', systemIsLight())).toBe('light');
    } finally {
      vi.unstubAllGlobals();
    }
  });
});

describe('the light palette', () => {
  it('is Light only', () => {
    expect(isLightPalette('light')).toBe(true);
    expect(isLightPalette('grey')).toBe(false);
    expect(isLightPalette('deep')).toBe(false);
  });

  it('follows the palette chosen in Settings', () => {
    useEditorLayout.setState({ theme: 'light' });
    expect(isLightPalette(resolveTheme(useEditorLayout.getState().theme, false))).toBe(true);
    useEditorLayout.setState({ theme: 'grey' });
    expect(isLightPalette(resolveTheme(useEditorLayout.getState().theme, false))).toBe(false);
  });

  // The Classic theme can no longer be set from Settings, so anything still
  // reading it stays dark on the Light palette: toasts and the curve
  // histogram did.
  it.each(['App.tsx', 'components/adjustments/Curves.tsx'])('is what %s follows', (file) => {
    const text = source(file);
    expect(text).toContain('useLightPalette()');
    expect(text).not.toMatch(/Theme\.(Light|Snow|Arctic)/);
  });
});
