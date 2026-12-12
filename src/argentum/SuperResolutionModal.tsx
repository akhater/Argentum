import { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { Invokes } from '../components/ui/AppProperties';
import { Eye, EyeOff, Loader2, Sparkles, X, ZoomIn, ZoomOut } from 'lucide-react';
import { ag } from './ag';
import { SUPER_RESOLUTION_OPEN_EVENT, type EnhanceRequest } from './superResolution';
import { useAgTranslation } from './locales';
import { useProcessStore } from '../store/useProcessStore';
import { useEditorStore } from '../store/useEditorStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { AG_EVENTS, type DenoiseMethod, type PreviewPayload } from './ag.generated';
import { useModalGate } from './modalGate';
import { savedFirst } from './savesInFlight';
import { fileNameOf } from './paths';
import {
  DENOISE_START,
  type EnhanceChoice,
  nothingChosen,
  recipeOf,
  resultOf,
  sameSizeChosen,
  startChoice,
} from './enhanceRecipe';

interface ProgressPayload {
  completed: number;
  total: number;
  message: string;
}

interface SuperResolutionModalProps {
  onLibraryRefresh: () => Promise<void>;
  onImageSelect: (path: string) => void;
  /** The request that loaded this window (its open event passed before it mounted). */
  initialRequest?: EnhanceRequest;
}

/** How many of the selected photos the window shows before Enhance. */
const BATCH_THUMBS = 6;

/** Restore's Mask slider: 60 is the tight end, the default (restore.rs). */
const DEFAULT_MASK = 60;

const isAiFree = () => useSettingsStore.getState().appSettings?.aiProvider === 'ai-free';

/** Whether the first photo is a RAW, for Denoise's method. */
function isRawPhoto(path: string | undefined) {
  if (!path) return false;
  const listed = useLibraryStore.getState().imageList.find((image) => image.path === path);
  if (listed) return listed.is_raw;
  const open = useEditorStore.getState().selectedImage;
  return open?.path === path ? open.isRaw : false;
}

/** How a request starts the window. */
const startOf = (request?: EnhanceRequest) =>
  startChoice(Boolean(request?.denoise), isAiFree(), isRawPhoto(request?.paths[0]));

/**
 * One window, four jobs, one file: Denoise removes noise (the AI, or BM3D),
 * Reduce shake sharpens camera-shake blur (RapidRAW's Shake Reduction),
 * Restore undoes lens softness at the photo's own size, Enlarge makes it 2x or
 * 4x bigger. Any of them, in that order. Scale 1 is "no enlargement". In
 * AI-Free mode only Denoise is offered, with BM3D (and Apple RAW 9 on macOS,
 * which is not AI).
 */
export default function SuperResolutionModal({
  onLibraryRefresh,
  onImageSelect,
  initialRequest,
}: SuperResolutionModalProps) {
  const agT = useAgTranslation();
  const modelStatus = useProcessStore((state) => state.aiModelDownloadStatus);
  const thumbnails = useProcessStore((state) => state.thumbnails);
  const aiFree = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-free');
  const [paths, setPaths] = useState<string[]>(initialRequest?.paths ?? []);
  // Shortcuts wait while it is open, or ratings, arrows, Delete and Escape act on the photos behind it.
  useModalGate(paths.length > 0);
  const [start] = useState(() => startOf(initialRequest));
  const [denoise, setDenoise] = useState(start.denoise);
  const [denoiseMethod, setDenoiseMethod] = useState<DenoiseMethod>(start.method);
  const [denoiseLevel, setDenoiseLevel] = useState(start.level);
  const { t } = useTranslation();
  // Apple RAW 9 is listed where the photos can take it (macOS, a supported
  // camera), by the check the Denoise dialog used.
  const [raw9Available, setRaw9Available] = useState(false);
  const [scale, setScale] = useState(start.scale);
  const [shake, setShake] = useState(false);
  const [restore, setRestore] = useState(false);
  const [mask, setMask] = useState(DEFAULT_MASK);
  const [preview, setPreview] = useState<PreviewPayload | null>(null);
  const [isProcessing, setIsProcessing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<string | null>(null);
  const [progressPercent, setProgressPercent] = useState<number | null>(null);
  const [split, setSplit] = useState(50);
  const [zoom, setZoom] = useState(1);
  // The mask view: white where Restore applies. It comes from the photo, not
  // the model, so it shows before Enhance and follows the slider.
  const [showMask, setShowMask] = useState(false);
  const [maskUrl, setMaskUrl] = useState<string | null>(null);
  const [maskBusy, setMaskBusy] = useState(false);
  // The Mask the shown result was blended with; moving the slider re-blends.
  const [previewMask, setPreviewMask] = useState<number | null>(null);

  const reset = (request?: EnhanceRequest) => {
    const next = startOf(request);
    setDenoise(next.denoise);
    setDenoiseMethod(next.method);
    setDenoiseLevel(next.level);
    setScale(next.scale);
    setShake(false);
    setRestore(false);
    setMask(DEFAULT_MASK);
    setShowMask(false);
    setMaskUrl(null);
    setPreviewMask(null);
  };

  const close = () => {
    if (isProcessing) return;
    // Restore keeps the model's output for a second Enhance; let it go.
    ag('discard_super_resolution').catch(() => {});
    setPaths([]);
    reset();
    setPreview(null);
    setError(null);
    setProgress(null);
    setProgressPercent(null);
    setSplit(50);
    setZoom(1);
  };

  useEffect(() => {
    const handleOpen = (event: Event) => {
      const request = (event as CustomEvent<EnhanceRequest>).detail;
      if (!request?.paths?.length) return;
      setPaths(request.paths);
      reset(request);
      setPreview(null);
      setError(null);
      setProgress(null);
      setProgressPercent(null);
      setSplit(50);
      setZoom(1);
    };
    window.addEventListener(SUPER_RESOLUTION_OPEN_EVENT, handleOpen);
    return () => window.removeEventListener(SUPER_RESOLUTION_OPEN_EVENT, handleOpen);
  }, []);

  const choice: EnhanceChoice = { denoise: denoise ? denoiseMethod : null, shake, restore, scale };
  const restoreArg = restore ? mask : null;
  const denoiseArg = denoise ? { method: denoiseMethod, intensity: denoiseLevel / 100 } : null;
  const restoreAlone = restore && !shake && !denoise && scale === 1;

  const runPreview = async () => {
    if (paths.length === 0 || isProcessing || nothingChosen(choice)) return;

    setIsProcessing(true);
    setPreview(null);
    setShowMask(false);
    setError(null);
    setProgress(agT('superResolutionPreparing'));
    setProgressPercent(null);
    try {
      const result = await ag('super_resolution_preview', {
        path: paths[0],
        scale,
        restore: restoreArg,
        shake,
        denoise: denoiseArg,
      });
      setPreview(result);
      setPreviewMask(restore ? mask : null);
      setShowMask(false);
      setProgress(null);
      setProgressPercent(100);
    } catch (reason) {
      setError(String(reason));
      setProgress(null);
      setProgressPercent(null);
    } finally {
      setIsProcessing(false);
    }
  };

  useEffect(() => {
    if (paths.length === 0) return;
    let active = true;
    const unlisten = listen<ProgressPayload | string>(AG_EVENTS.SUPER_RESOLUTION_PROGRESS, (event) => {
      if (!active) return;
      if (typeof event.payload === 'string') {
        setProgress(event.payload);
        setProgressPercent(null);
        return;
      }
      setProgress(event.payload.message);
      setProgressPercent(
        event.payload.total > 0 ? Math.min(100, (event.payload.completed / event.payload.total) * 100) : null,
      );
    });
    return () => {
      active = false;
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [paths.length]);

  // Redraw the mask as the slider moves; the backend keeps the photo decoded.
  useEffect(() => {
    if (paths.length === 0 || !restore || !showMask) return;
    let active = true;
    const timer = window.setTimeout(async () => {
      setMaskBusy(true);
      try {
        const url = await ag('restore_mask', { path: paths[0], mask });
        if (active) setMaskUrl(url);
      } catch (reason) {
        if (active) setError(String(reason));
      } finally {
        if (active) setMaskBusy(false);
      }
    }, 120);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [paths, restore, showMask, mask]);

  useEffect(() => {
    if (paths.length === 0) {
      setRaw9Available(false);
      return;
    }
    let active = true;
    invoke<boolean>(Invokes.IsRaw9Available, { paths })
      .then((ok) => active && setRaw9Available(ok))
      .catch(() => active && setRaw9Available(false));
    return () => {
      active = false;
    };
  }, [paths]);

  // Apple RAW 9 chosen for photos that cannot take it: back to the usual start.
  useEffect(() => {
    if (denoiseMethod !== 'raw9' || raw9Available) return;
    const fallback = startOf({ paths, denoise: true }).method;
    setDenoiseMethod(fallback);
    setDenoiseLevel(DENOISE_START[fallback]);
  }, [denoiseMethod, raw9Available, paths]);

  // Restore on its own: a new Mask re-blends the kept model output, no rerun.
  useEffect(() => {
    if (!preview || !restoreAlone || previewMask === null || mask === previewMask) return;
    let active = true;
    const timer = window.setTimeout(async () => {
      try {
        const url = await ag('restore_reblend', { mask });
        if (!active) return;
        setPreview((shown) => (shown ? { ...shown, result: url } : shown));
        setPreviewMask(mask);
      } catch (reason) {
        if (active) setError(String(reason));
      }
    }, 150);
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [mask, preview, restoreAlone, previewMask]);

  const saveOne = async () => {
    setIsProcessing(true);
    setError(null);
    setProgress(agT('superResolutionSaving'));
    setProgressPercent(null);
    try {
      const savedPath = await ag('save_super_resolution', { path: paths[0] });
      await onLibraryRefresh();
      close();
      onImageSelect(savedPath);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setIsProcessing(false);
      setProgress(null);
    }
  };

  const saveBatch = async () => {
    setIsProcessing(true);
    setError(null);
    setProgress(agT('superResolutionBatching'));
    setProgressPercent(null);
    try {
      await savedFirst(paths);
      await ag('batch_super_resolution', { paths, scale, restore: restoreArg, shake, denoise: denoiseArg });
      await onLibraryRefresh();
      close();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setIsProcessing(false);
      setProgress(null);
    }
  };

  if (paths.length === 0) return null;

  const isBusy = isProcessing || Boolean(modelStatus);
  const many = paths.length > 1;
  const count = String(paths.length);

  // Any change asks for a new Enhance. Restore's model output is kept by the
  // backend, so a new mask or scale does not run it again.
  const changed = () => {
    setPreview(null);
    setError(null);
    setProgress(null);
  };

  const chooseScale = (nextScale: number) => {
    if (isBusy) return;
    setScale(nextScale);
    changed();
  };

  // A same-size step ticked on its own saves at the photo's size; with none
  // left, enlarging is what the window did before.
  const sameSizeTicked = (on: boolean, others: boolean) => {
    if (on && !others) setScale(1);
    if (!on && !others && scale === 1) setScale(2);
  };

  // Restore on its own keeps its result and re-blends it (the effect above);
  // with Denoise or Reduce shake before it or an enlargement after it, a new
  // Mask needs a new Enhance.
  const chooseMask = (nextMask: number) => {
    setMask(nextMask);
    if (scale !== 1 || shake || denoise) changed();
  };

  const chooseMethod = (method: DenoiseMethod) => {
    setDenoiseMethod(method);
    setDenoiseLevel(DENOISE_START[method]);
    changed();
  };

  const recipe = recipeOf(choice, agT);
  const resultLabel = resultOf(choice, agT);
  const maskShown = restore && showMask && maskUrl !== null;
  // AI-Free mode: what uses AI is shown, greyed, with the reason below.
  const aiOff = aiFree ? ' cursor-not-allowed opacity-40' : '';

  return (
    <div className="fixed inset-0 z-[100] flex items-center justify-center bg-black/70 p-6 backdrop-blur-sm">
      <div className="flex max-h-[92vh] w-full max-w-6xl flex-col overflow-hidden rounded-xl border border-border-color bg-bg-primary shadow-2xl">
        <div className="flex items-center justify-between gap-3 border-b border-border-color px-5 py-3">
          <div className="flex items-center gap-2.5">
            <Sparkles size={18} className="text-accent" />
            <div>
              <h2 className="text-base font-semibold text-text-primary">
                {many ? agT('enhanceTitleMany').replace('{count}', count) : agT('enhanceTitle')}
              </h2>
              <p className="text-xs text-text-secondary">
                <span className="text-text-primary">{agT(many ? 'enhanceNewFiles' : 'enhanceNewFile')}</span>{' '}
                {agT('enhanceOrder')}
              </p>
            </div>
          </div>
          <button
            className="rounded-md p-1.5 text-text-secondary hover:bg-surface hover:text-text-primary"
            onClick={close}
          >
            <X size={18} />
          </button>
        </div>

        <div className="relative min-h-[320px] flex-1 overflow-hidden bg-[#111] p-4">
          {maskShown ? (
            <div className="relative flex h-[60vh] min-h-[320px] items-center justify-center overflow-hidden rounded-lg">
              <div className="absolute inset-0" style={{ transform: `scale(${zoom})` }}>
                <img
                  src={maskUrl ?? undefined}
                  alt={agT('restoreMaskView')}
                  className="absolute inset-0 h-full w-full object-contain"
                />
              </div>
              <div className="absolute left-3 top-3 flex items-center gap-2 rounded bg-black/70 px-2 py-1 text-xs text-white">
                {maskBusy && <Loader2 className="animate-spin" size={12} />}
                {agT('restoreMaskView')}
              </div>
            </div>
          ) : preview ? (
            <div className="relative flex h-[60vh] min-h-[320px] items-center justify-center overflow-hidden rounded-lg">
              {/* Absolutely filled, not h-full: a percentage of a parent with only a
                  min-height resolves to auto, and with both images absolute the box
                  collapsed to nothing - the labels and slider showed, the photos did not. */}
              <div className="absolute inset-0" style={{ transform: `scale(${zoom})` }}>
                <img src={preview.result} alt={resultLabel} className="absolute inset-0 h-full w-full object-contain" />
                <img
                  src={preview.original}
                  alt={agT('superResolutionOriginal')}
                  className="absolute inset-0 h-full w-full object-contain"
                  style={{ clipPath: `inset(0 ${100 - split}% 0 0)` }}
                />
                <div className="absolute inset-y-0 w-0.5 bg-white shadow-lg" style={{ left: `${split}%` }} />
              </div>
              <div className="absolute left-3 top-3 rounded bg-black/60 px-2 py-1 text-xs text-white">
                {agT('superResolutionOriginal')}
              </div>
              <div className="absolute right-3 top-3 rounded bg-accent/90 px-2 py-1 text-xs text-button-text">
                {resultLabel}
              </div>
              <input
                aria-label={agT('superResolutionCompare')}
                className="absolute inset-x-4 bottom-4 accent-accent"
                max={100}
                min={0}
                onChange={(event) => setSplit(Number(event.target.value))}
                type="range"
                value={split}
              />
            </div>
          ) : (
            <div className="flex min-h-[320px] flex-col items-center justify-center gap-3 text-center text-text-secondary">
              {isBusy ? (
                <Loader2 className="animate-spin text-accent" size={28} />
              ) : many ? (
                // The photos it will work on, the first few.
                <div className="flex gap-2.5">
                  {paths.slice(0, BATCH_THUMBS).map((path) => (
                    <figure key={path} className="flex flex-col gap-1 text-[11px]">
                      {thumbnails[path] && <img src={thumbnails[path]} alt="" className="h-[90px] rounded" />}
                      <span>{fileNameOf(path)}</span>
                    </figure>
                  ))}
                </div>
              ) : (
                <Sparkles size={28} />
              )}
              <span>
                {progress ||
                  (nothingChosen(choice) ? agT('restoreChoose') : agT('enhanceReady').replace('{recipe}', recipe))}
              </span>
              {many && !isBusy && (
                <span className="text-xs">{agT('enhanceBatchPreview').replace('{count}', count)}</span>
              )}
              {modelStatus && <span className="text-xs">{modelStatus}</span>}
              {isBusy && (
                <div
                  className="h-1.5 w-64 overflow-hidden rounded-full bg-surface"
                  aria-label="Super resolution progress"
                >
                  <div
                    className={`h-full rounded-full bg-accent ${progressPercent === null ? 'animate-pulse' : ''}`}
                    style={{ width: `${progressPercent ?? 35}%` }}
                  />
                </div>
              )}
            </div>
          )}
        </div>

        {error && (
          <div className="border-t border-red-500/30 bg-red-500/10 px-5 py-3 text-sm text-red-300">{error}</div>
        )}

        <div className="flex flex-wrap items-center gap-x-6 gap-y-2 border-t border-border-color px-5 py-3">
          <div className="flex items-center gap-2">
            <label
              className="flex items-center gap-2 text-sm text-text-primary"
              title={raw9Available ? `${agT('denoiseHelp')} ${agT('denoiseHelpRaw9')}` : agT('denoiseHelp')}
            >
              <input
                checked={denoise}
                className="accent-accent"
                disabled={isBusy}
                onChange={(event) => {
                  setDenoise(event.target.checked);
                  sameSizeTicked(event.target.checked, shake || restore);
                  changed();
                }}
                type="checkbox"
              />
              {agT('denoiseLabel')}
            </label>
            {denoise && (
              <span className="flex items-center gap-2 text-xs text-text-secondary">
                <select
                  aria-label={agT('denoiseMethod')}
                  className="rounded border border-border-color bg-surface px-1 py-0.5 text-xs text-text-primary"
                  disabled={isBusy}
                  onChange={(event) => chooseMethod(event.target.value as DenoiseMethod)}
                  value={denoiseMethod}
                >
                  <option disabled={aiFree} value="ai">
                    {agT('denoiseMethodAi')}
                  </option>
                  <option value="bm3d">{agT('denoiseMethodClassic')}</option>
                  {/* Not AI: offered in AI-Free mode too. */}
                  {raw9Available && <option value="raw9">{t('modals.denoise.methodRaw9')}</option>}
                </select>
                {/* The AI's slider picks its quality (tile size), BM3D's its strength. */}
                <span title={denoiseMethod === 'ai' ? agT('denoiseQualityHelp') : undefined}>
                  {agT(denoiseMethod === 'ai' ? 'denoiseQuality' : 'denoiseStrength')}
                </span>
                <input
                  aria-label={agT(denoiseMethod === 'ai' ? 'denoiseQuality' : 'denoiseStrength')}
                  className="w-28 accent-accent"
                  disabled={isBusy}
                  max={100}
                  min={0}
                  onChange={(event) => {
                    setDenoiseLevel(Number(event.target.value));
                    changed();
                  }}
                  type="range"
                  value={denoiseLevel}
                />
              </span>
            )}
          </div>
          <label className={`flex items-center gap-2 text-sm text-text-primary${aiOff}`} title={agT('shakeHelp')}>
            <input
              checked={shake}
              className="accent-accent"
              disabled={isBusy || aiFree}
              onChange={(event) => {
                setShake(event.target.checked);
                sameSizeTicked(event.target.checked, denoise || restore);
                changed();
              }}
              type="checkbox"
            />
            {agT('shakeLabel')}
          </label>
          <label className={`flex items-center gap-2 text-sm text-text-primary${aiOff}`} title={agT('restoreHelp')}>
            <input
              checked={restore}
              className="accent-accent"
              disabled={isBusy || aiFree}
              onChange={(event) => {
                setRestore(event.target.checked);
                // Show what it will touch straight away: that is the decision.
                setShowMask(event.target.checked);
                // Restore is the usual job on its own, and keeps Capture
                // sharpening live on the file; a 2x got saved by accident when
                // Enlarge stayed at its default. 2x and 4x are a click away.
                if (event.target.checked) setScale(1);
                else sameSizeTicked(false, denoise || shake);
                changed();
              }}
              type="checkbox"
            />
            {agT('restoreLabel')}
          </label>
          {restore && (
            <div className="flex items-center gap-2 text-xs text-text-secondary" title={agT('restoreMaskHelp')}>
              <button
                aria-label={agT('restoreShowMask')}
                aria-pressed={showMask}
                className={`rounded p-1 hover:bg-surface ${showMask ? 'text-accent' : 'hover:text-text-primary'}`}
                data-tooltip={agT('restoreShowMask')}
                disabled={isBusy}
                onClick={() => setShowMask((on) => !on)}
                type="button"
              >
                {showMask ? <Eye size={15} /> : <EyeOff size={15} />}
              </button>
              <span>{agT('restoreMask')}</span>
              <input
                aria-label={agT('restoreMask')}
                className="w-40 accent-accent"
                disabled={isBusy}
                max={100}
                min={0}
                onChange={(event) => chooseMask(Number(event.target.value))}
                type="range"
                value={mask}
              />
              <span className="w-7 text-right tabular-nums">{mask}</span>
              {mask !== DEFAULT_MASK && (
                <button
                  className="rounded px-1.5 py-0.5 hover:bg-surface hover:text-text-primary"
                  disabled={isBusy}
                  onClick={() => chooseMask(DEFAULT_MASK)}
                  type="button"
                >
                  {agT('restoreMaskReset')}
                </button>
              )}
            </div>
          )}
          <div className="ml-auto flex items-center gap-1 rounded-md border border-border-color p-0.5">
            <span className="px-1.5 text-xs text-text-secondary">{agT('superResolutionScaleLabel')}</span>
            {[1, 2, 4].map((option) => (
              <button
                className={`rounded px-2 py-1 text-xs disabled:opacity-40 ${
                  scale === option ? 'bg-accent text-button-text' : 'text-text-secondary hover:bg-surface'
                }`}
                disabled={isBusy || (option === 1 && !sameSizeChosen(choice)) || (option > 1 && aiFree)}
                key={option}
                onClick={() => chooseScale(option)}
                title={option === 1 && !sameSizeChosen(choice) ? agT('enlargeOffNeedsRestore') : undefined}
                type="button"
              >
                {option === 1 ? agT('enlargeOff') : `${option}×`}
              </button>
            ))}
          </div>
          {aiFree && <div className="w-full text-xs text-text-secondary">{agT('enhanceAiFree')}</div>}
        </div>

        <div className="flex items-center justify-between border-t border-border-color px-5 py-3">
          <div className="flex items-center gap-2 text-text-secondary">
            <button
              aria-label={agT('superResolutionZoomOut')}
              className="rounded p-1.5 hover:bg-surface disabled:opacity-40"
              disabled={!preview}
              onClick={() => setZoom((value) => Math.max(0.5, value - 0.25))}
            >
              <ZoomOut size={16} />
            </button>
            <span className="min-w-12 text-center text-xs">{Math.round(zoom * 100)}%</span>
            <button
              aria-label={agT('superResolutionZoomIn')}
              className="rounded p-1.5 hover:bg-surface disabled:opacity-40"
              disabled={!preview}
              onClick={() => setZoom((value) => Math.min(2, value + 0.25))}
            >
              <ZoomIn size={16} />
            </button>
            <span className="ml-2 text-xs">
              {many ? agT('superResolutionBatchCount').replace('{count}', count) : fileNameOf(paths[0])}
              {recipe && ` · ${recipe}`}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <button
              className="rounded-md px-3 py-2 text-sm text-text-secondary hover:bg-surface"
              disabled={isBusy}
              onClick={close}
              type="button"
            >
              {agT('superResolutionCancel')}
            </button>
            {!preview ? (
              <button
                className="flex items-center gap-2 rounded-md bg-accent px-3 py-2 text-sm font-medium text-button-text disabled:opacity-50"
                disabled={isBusy || nothingChosen(choice)}
                onClick={runPreview}
                type="button"
              >
                {isBusy ? <Loader2 className="animate-spin" size={15} /> : <Sparkles size={15} />}
                {agT('superResolutionEnhance')}
              </button>
            ) : (
              <>
                {many && (
                  <button
                    className="flex items-center gap-2 rounded-md bg-accent px-3 py-2 text-sm font-medium text-button-text disabled:opacity-50"
                    disabled={!preview || isBusy}
                    onClick={saveBatch}
                    type="button"
                  >
                    {isBusy ? <Loader2 className="animate-spin" size={15} /> : <Sparkles size={15} />}
                    {agT('enhanceApplyAll').replace('{count}', count)}
                  </button>
                )}
                <button
                  className="flex items-center gap-2 rounded-md bg-accent px-3 py-2 text-sm font-medium text-button-text disabled:opacity-50"
                  disabled={!preview || isBusy}
                  onClick={saveOne}
                  type="button"
                >
                  {isBusy && <Loader2 className="animate-spin" size={15} />}
                  {agT('superResolutionSave')}
                </button>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
