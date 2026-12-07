/**
 * The Export panel's settings for the session. Switching tab unmounts the
 * panel; its settings are kept here as it goes and come back when it opens.
 *
 * A CUBE that Looks > Save > As LUT file asked for belongs to that one visit:
 * the session keeps the format from before the request, so a later visit to
 * Export, the request abandoned, does not open on CUBE.
 */

import { type ExportPreset, FileFormats } from '../components/ui/ExportImportProperties';

/** The settings an export preset holds, without its id and name. */
export type SessionSettings = Omit<ExportPreset, 'id' | 'name'>;

// RapidRAW 8e84c0aa3: src/hooks/useExportSettings.ts (`sessionSettings`)
let kept: SessionSettings | null = null;

/** The settings the panel had when it last went, or null before it first opened. */
export const keptExportSettings = (): SessionSettings | null => kept;

/**
 * Keeps `current` for the session. `formatBeforeLutRequest`: the format the
 * panel had before a LUT save asked for CUBE, or null when none is standing.
 */
export function keepExportSettings(current: SessionSettings, formatBeforeLutRequest: string | null): void {
  kept =
    formatBeforeLutRequest !== null && current.fileFormat === FileFormats.Cube
      ? { ...current, fileFormat: formatBeforeLutRequest }
      : current;
}
