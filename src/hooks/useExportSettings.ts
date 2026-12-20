import { useState, useMemo, useCallback, useEffect, useLayoutEffect, useRef } from 'react';
import { BorderBasis, DEFAULT_EXPORT_DPI, FileFormats, WatermarkAnchor } from '../components/ui/ExportImportProperties';
import type { SharpenSetting } from '../argentum/outputSharpening';
import { SHARPEN_OFF, readSharpening } from '../argentum/outputSharpening';
import { readFit, type FitNumbers } from '../argentum/exportResize';
import { keepExportSettings, keptExportSettings, type SessionSettings } from '../argentum/exportSession';

export function useExportSettings() {
  // RapidRAW 8e84c0aa3: src/hooks/useExportSettings.ts. The settings outlive the panel (argentum/exportSession.ts).
  const [restored] = useState(() => keptExportSettings());
  const [fileFormat, setFileFormat] = useState('jpeg');
  const [jpegQuality, setJpegQuality] = useState(90);
  const [dpi, setDpi] = useState(DEFAULT_EXPORT_DPI);
  const [outputSharpening, setOutputSharpening] = useState<SharpenSetting>(SHARPEN_OFF);
  const [enableResize, setEnableResize] = useState(false);
  const [resizeMode, setResizeMode] = useState('longEdge');
  const [resizeValue, setResizeValue] = useState(2048);
  const [resizeFit, setResizeFit] = useState<FitNumbers>(() => readFit(null));
  const [dontEnlarge, setDontEnlarge] = useState(true);
  const [enablePad, setEnablePad] = useState(false);
  const [padRatioWidth, setPadRatioWidth] = useState(1);
  const [padRatioHeight, setPadRatioHeight] = useState(1);
  const [padColor, setPadColor] = useState('#ffffff');
  const [enableBorder, setEnableBorder] = useState(false);
  const [borderBasis, setBorderBasis] = useState<BorderBasis>(BorderBasis.LongEdge);
  const [borderHorizontalPercent, setBorderHorizontalPercent] = useState(2);
  const [borderVerticalPercent, setBorderVerticalPercent] = useState(2);
  const [borderColor, setBorderColor] = useState('#ffffff');
  const [keepMetadata, setKeepMetadata] = useState(true);
  const [preserveTimestamps, setPreserveTimestamps] = useState(false);
  const [stripGps, setStripGps] = useState(true);
  const [exportMasks, setExportMasks] = useState(false);
  const [preserveFolders, setPreserveFolders] = useState(false);
  const [filenameTemplate, setFilenameTemplate] = useState('{original_filename}_edited');
  const [enableWatermark, setEnableWatermark] = useState(false);
  const [watermarkPath, setWatermarkPath] = useState<string | null>(null);
  const [watermarkAnchor, setWatermarkAnchor] = useState<WatermarkAnchor>(WatermarkAnchor.BottomRight);
  const [watermarkScale, setWatermarkScale] = useState(10);
  const [watermarkSpacing, setWatermarkSpacing] = useState(5);
  const [watermarkOpacity, setWatermarkOpacity] = useState(75);
  const [destinationType, setDestinationType] = useState<string>('customFolder');
  const [subfolder, setSubfolder] = useState<string>('');

  const handleApplyPreset = useCallback((preset: SessionSettings) => {
    setFileFormat(preset.fileFormat);
    setJpegQuality(preset.jpegQuality);
    setDpi(preset.dpi ?? DEFAULT_EXPORT_DPI);
    setOutputSharpening(readSharpening(preset.outputSharpening));
    setEnableResize(preset.enableResize);
    setResizeMode(preset.resizeMode);
    setResizeValue(preset.resizeValue);
    setResizeFit(readFit(preset.resizeFit));
    setDontEnlarge(preset.dontEnlarge);
    setEnablePad(preset.enablePad ?? false);
    setPadRatioWidth(preset.padRatioWidth ?? 1);
    setPadRatioHeight(preset.padRatioHeight ?? 1);
    setPadColor(preset.padColor ?? '#ffffff');
    setEnableBorder(preset.enableBorder ?? false);
    setBorderBasis((preset.borderBasis as BorderBasis) ?? BorderBasis.LongEdge);
    setBorderHorizontalPercent(preset.borderHorizontalPercent ?? 2);
    setBorderVerticalPercent(preset.borderVerticalPercent ?? 2);
    setBorderColor(preset.borderColor ?? '#ffffff');
    setKeepMetadata(preset.keepMetadata);
    setPreserveTimestamps(preset.preserveTimestamps ?? false);
    setStripGps(preset.stripGps);
    setExportMasks(preset.exportMasks ?? false);
    setPreserveFolders(preset.preserveFolders ?? false);
    setFilenameTemplate(preset.filenameTemplate);
    setEnableWatermark(preset.enableWatermark);
    setWatermarkPath(preset.watermarkPath ?? null);
    setWatermarkAnchor(preset.watermarkAnchor as WatermarkAnchor);
    setWatermarkScale(preset.watermarkScale);
    setWatermarkSpacing(preset.watermarkSpacing);
    setWatermarkOpacity(preset.watermarkOpacity);
    setDestinationType(preset.destinationType || 'customFolder');
    setSubfolder(preset.subfolder || '');
  }, []);

  const currentSettingsObject = useMemo(
    () => ({
      fileFormat,
      jpegQuality,
      dpi,
      outputSharpening,
      enableResize,
      resizeMode,
      resizeValue,
      resizeFit,
      dontEnlarge,
      enablePad,
      padRatioWidth,
      padRatioHeight,
      padColor,
      enableBorder,
      borderBasis,
      borderHorizontalPercent,
      borderVerticalPercent,
      borderColor,
      keepMetadata,
      preserveTimestamps,
      stripGps,
      exportMasks,
      preserveFolders,
      filenameTemplate,
      enableWatermark,
      watermarkPath,
      watermarkAnchor,
      watermarkScale,
      watermarkSpacing,
      watermarkOpacity,
      destinationType,
      subfolder,
    }),
    [
      fileFormat,
      jpegQuality,
      dpi,
      outputSharpening,
      enableResize,
      resizeMode,
      resizeValue,
      resizeFit,
      dontEnlarge,
      enablePad,
      padRatioWidth,
      padRatioHeight,
      padColor,
      enableBorder,
      borderBasis,
      borderHorizontalPercent,
      borderVerticalPercent,
      borderColor,
      keepMetadata,
      preserveTimestamps,
      stripGps,
      exportMasks,
      preserveFolders,
      filenameTemplate,
      enableWatermark,
      watermarkPath,
      watermarkAnchor,
      watermarkScale,
      watermarkSpacing,
      watermarkOpacity,
      destinationType,
      subfolder,
    ],
  );

  // RapidRAW 8e84c0aa3: src/hooks/useExportSettings.ts. Back as they were when the panel went.
  useLayoutEffect(() => {
    if (restored) handleApplyPreset(restored);
  }, [restored, handleApplyPreset]);

  // The format before a LUT save asked for CUBE, while that CUBE stands; the session keeps it, not CUBE.
  const lutRequestFrom = useRef<string | null>(null);
  const requestLutFormat = useCallback(
    () =>
      setFileFormat((was) => {
        if (was !== FileFormats.Cube) lutRequestFrom.current = was;
        return FileFormats.Cube;
      }),
    [],
  );

  useEffect(() => {
    if (fileFormat !== FileFormats.Cube) lutRequestFrom.current = null;
    keepExportSettings(currentSettingsObject, lutRequestFrom.current);
  }, [currentSettingsObject, fileFormat]);

  return {
    /** The settings came back from before the panel last closed: the last-used preset is not applied over them. */
    restored: restored !== null,
    fileFormat,
    setFileFormat,
    /** Looks > Save > As LUT file: CUBE for this visit, not kept for the session. */
    requestLutFormat,
    jpegQuality,
    setJpegQuality,
    dpi,
    setDpi,
    outputSharpening,
    setOutputSharpening,
    enableResize,
    setEnableResize,
    resizeMode,
    setResizeMode,
    resizeValue,
    setResizeValue,
    resizeFit,
    setResizeFit,
    dontEnlarge,
    setDontEnlarge,
    enablePad,
    setEnablePad,
    padRatioWidth,
    setPadRatioWidth,
    padRatioHeight,
    setPadRatioHeight,
    padColor,
    setPadColor,
    enableBorder,
    setEnableBorder,
    borderBasis,
    setBorderBasis,
    borderHorizontalPercent,
    setBorderHorizontalPercent,
    borderVerticalPercent,
    setBorderVerticalPercent,
    borderColor,
    setBorderColor,
    keepMetadata,
    setKeepMetadata,
    preserveTimestamps,
    setPreserveTimestamps,
    stripGps,
    setStripGps,
    exportMasks,
    setExportMasks,
    preserveFolders,
    setPreserveFolders,
    filenameTemplate,
    setFilenameTemplate,
    enableWatermark,
    setEnableWatermark,
    watermarkPath,
    setWatermarkPath,
    watermarkAnchor,
    setWatermarkAnchor,
    watermarkScale,
    setWatermarkScale,
    watermarkSpacing,
    setWatermarkSpacing,
    watermarkOpacity,
    setWatermarkOpacity,
    destinationType,
    setDestinationType,
    subfolder,
    setSubfolder,
    handleApplyPreset,
    currentSettingsObject,
  };
}
