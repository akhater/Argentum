import { describe, expect, it } from 'vitest';
import { FileFormats } from '../components/ui/ExportImportProperties';
import { keepExportSettings, keptExportSettings, type SessionSettings } from './exportSession';

// The hook and the panel, as Vite reads them.
const sources = import.meta.glob(['../hooks/useExportSettings.ts', '../components/panel/right/ExportPanel.tsx'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;
const hook = sources['../hooks/useExportSettings.ts'];
const panel = sources['../components/panel/right/ExportPanel.tsx'];

const settings = (over: Partial<SessionSettings> = {}) =>
  ({ fileFormat: FileFormats.Tiff, jpegQuality: 77, resizeValue: 1600, ...over }) as SessionSettings;

describe('export settings for the session', () => {
  it('survive a tab switch: what the panel kept as it went is what it opens on next', () => {
    const changed = settings();
    keepExportSettings(changed, null);
    expect(keptExportSettings()).toEqual(changed);
  });

  it('do not keep the CUBE that Looks > Save > As LUT file asked for', () => {
    // Abandoned, the next visit to Export opens on the format from before the request.
    keepExportSettings(settings({ fileFormat: FileFormats.Cube }), FileFormats.Tiff);
    expect(keptExportSettings()?.fileFormat).toBe(FileFormats.Tiff);
    expect(keptExportSettings()?.jpegQuality).toBe(77);
  });

  it('keep a CUBE chosen by hand, and a format chosen after the request', () => {
    keepExportSettings(settings({ fileFormat: FileFormats.Cube }), null);
    expect(keptExportSettings()?.fileFormat).toBe(FileFormats.Cube);
    keepExportSettings(settings({ fileFormat: FileFormats.Png }), FileFormats.Tiff);
    expect(keptExportSettings()?.fileFormat).toBe(FileFormats.Png);
  });

  it('are what the hook restores and keeps, and the panel asks for CUBE through the hook', () => {
    expect(hook).toContain('useState(() => keptExportSettings())');
    expect(hook).toContain('keepExportSettings(currentSettingsObject, lutRequestFrom.current)');
    expect(panel).toContain('requestLutFormat()');
    expect(panel).not.toContain('setFileFormat(FileFormats.Cube)');
  });
});
