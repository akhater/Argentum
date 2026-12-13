// The Denoise dialog is retired; its strings must not come back in any language file.
import { describe, expect, it } from 'vitest';

const files = import.meta.glob<{ modals?: { denoise?: unknown } }>('./locales/*.json', {
  eager: true,
  import: 'default',
});

describe('retired Denoise dialog strings', () => {
  it('are in no language file', () => {
    expect(Object.keys(files).length).toBe(15);
    for (const [file, json] of Object.entries(files)) {
      expect(json.modals?.denoise, file).toBeUndefined();
    }
  });
});
