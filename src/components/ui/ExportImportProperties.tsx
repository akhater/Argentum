import { Progress } from './AppProperties';
import type { SharpenSetting } from '../../argentum/outputSharpening';
import type { ResizeRequest } from '../../argentum/exportResize';

export enum FileFormats {
  Jpeg = 'jpeg',
  Png = 'png',
  Tiff = 'tiff',
  Webp = 'webp',
  Jxl = 'jxl',
  Avif = 'avif',
  Cube = 'cube',
}

export const FILE_FORMATS: Array<FileFormat> = [
  { id: FileFormats.Jpeg, name: 'JPEG', extensions: ['jpg', 'jpeg'] },
  { id: FileFormats.Png, name: 'PNG', extensions: ['png'] },
  { id: FileFormats.Tiff, name: 'TIFF', extensions: ['tiff'] },
  { id: FileFormats.Webp, name: 'WebP', extensions: ['webp'] },
  { id: FileFormats.Jxl, name: 'JPEG XL', extensions: ['jxl'] },
  { id: FileFormats.Avif, name: 'AVIF', extensions: ['avif'] },
  { id: FileFormats.Cube, name: 'CUBE LUT', extensions: ['cube'] },
];

export const FILENAME_VARIABLES: Array<string> = [
  '{original_filename}',
  '{original_filename_number}',
  '{sequence}',
  '{YYYY}',
  '{MM}',
  '{DD}',
  '{hh}',
  '{mm}',
  // RapidRAW 642c8f21: src/components/ui/ExportImportProperties.tsx
  '{ss}',
];

const UNIQUE_FILENAME_VARIABLES: Array<string> = ['{original_filename}', '{original_filename_number}', '{sequence}'];

export const isUniqueFilenameTemplate = (template: string): boolean =>
  UNIQUE_FILENAME_VARIABLES.some((variable) => template.includes(variable));

export const DEFAULT_EXPORT_DPI = 300;
export const MAX_EXPORT_DPI = 65535;

export interface ExportSettings {
  filenameTemplate: string | null;
  jpegQuality: number;
  keepMetadata: boolean;
  preserveTimestamps: boolean;
  resize: ResizeRequest | null;
  border: {
    basis: BorderBasis;
    horizontalPercent: number;
    verticalPercent: number;
    color: string;
  } | null;
  pad: {
    ratioWidth: number;
    ratioHeight: number;
    color: string;
  } | null;
  stripGps: boolean;
  watermark: WatermarkSettings | null;
  exportMasks?: boolean;
  preserveFolders?: boolean;
  destinationType?: string;
  subfolder?: string;
  dpi?: number;
  /** Sharpening after the resize; absent is off. */
  outputSharpening?: SharpenSetting;
}

export enum BorderBasis {
  LongEdge = 'longEdge',
  ShortEdge = 'shortEdge',
  EachEdge = 'eachEdge',
}

export enum WatermarkAnchor {
  TopLeft = 'topLeft',
  TopCenter = 'topCenter',
  TopRight = 'topRight',
  CenterLeft = 'centerLeft',
  Center = 'center',
  CenterRight = 'centerRight',
  BottomLeft = 'bottomLeft',
  BottomCenter = 'bottomCenter',
  BottomRight = 'bottomRight',
}

interface WatermarkSettings {
  path: string;
  anchor: WatermarkAnchor;
  scale: number;
  spacing: number;
  opacity: number;
}

export interface ExportState {
  errorMessage: string;
  progress: Progress;
  status: Status;
  /** Where the running export writes: a folder, or the file of a one-photo export. */
  destination?: string | null;
  /** Each photo exports beside its original. */
  isOriginalFolder?: boolean;
}

export interface FileFormat {
  extensions: Array<string>;
  id: string;
  name: string;
}

export enum Status {
  Cancelled = 'cancelled',
  Cancelling = 'cancelling',
  Exporting = 'exporting',
  Error = 'error',
  Idle = 'idle',
  Success = 'success',
}

// Generated from the Rust type the settings file stores (src-tauri/src/app_settings.rs).
export type { ExportPreset } from '../../argentum/ag.generated';
