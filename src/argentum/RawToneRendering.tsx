/**
 * The RAW tone rendering choice. Ours.
 *
 * This is deliberately separate from RapidRAW's AgX/basic tone-mapper switch.
 * It answers a different question: which camera-style rendering should happen
 * at the RAW display-transform stage? Default is the existing Argentum path;
 * Base Curve is a camera-style curve; Auto-Matched is fitted from the JPEG
 * embedded in this RAW file; DNG Standard is a DNG renderer's default - the
 * camera's exposure offset and Adobe's default tone curve, applied as Adobe
 * applies it (mods/dng_standard.rs); Linear is DNG Standard without the tone
 * curve, the neutral base a film-simulation LUT is made for; Camera Look is
 * DNG Standard with a colour look fitted to the embedded JPEG
 * (mods/camera_look.rs), which falls back to Auto-Matched, and says so, when
 * the look does not beat DNG Standard on the photo. The Fuji-ish film looks
 * are RAWmakase's twenty looks measured from a Fujifilm X100F and X100VI, over DNG
 * Standard too (mods/fuji_ish.rs): `fujiLook:<name>`, listed by the app.
 *
 * Camera Look and the Fuji-ish looks are put on from the Looks tab, with every
 * other style (looks/cameraLooks.ts), so this menu lists only the five
 * technical renderings. With a camera look on it shows that look's name, and
 * picking a rendering here takes the look off.
 *
 * The curve is fitted to this photo, so Copy settings and presets carry the
 * rendering but never `rawToneCurve` (mods/copy_keys.rs). `rawToneCurveMode`
 * names the rendering a curve was fitted for: a photo that receives another
 * rendering fits its own here, and until then the renderer ignores the old
 * curve (mods/raw_tone.rs `points_of`).
 */

import { useCallback, useEffect, useState } from 'react';
import { useEditorStore } from '../store/useEditorStore';
import { useEditorActions } from '../hooks/useEditorActions';
import { ag } from './ag';
import { isReadByRenderer, rawToneRenderingOf } from './editSections';
import { CAMERA_LOOK, fujiNameOf, isCameraLook } from './looks/cameraLooks';
import { useAgTranslation } from './locales';
import type { CameraLookStatus, HeldBack } from './ag.generated';

type RawToneRenderingMode = 'default' | 'baseCurve' | 'autoMatched' | 'dngStandard' | 'linear';

const MODES: RawToneRenderingMode[] = ['default', 'baseCurve', 'autoMatched', 'dngStandard', 'linear'];

const HELD_BACK_NAMES = {
  fujifilmDr200: 'heldBackFujifilmDr200',
  fujifilmDr400: 'heldBackFujifilmDr400',
  canonHighlightTonePriority: 'heldBackCanonHighlightTonePriority',
  nikonHlg: 'heldBackNikonHlg',
  nikonActiveDLighting: 'heldBackNikonActiveDLighting',
  olympusGradation: 'heldBackOlympusGradation',
  pentaxDynamicRange: 'heldBackPentaxDynamicRange',
} as const;

/**
 * Under DNG Standard, the note that says a camera mode recorded this photo
 * darker and how much DNG Standard gives back, so a brighter start has a reason
 * where the rendering is chosen.
 */
function HeldBackNote({ path }: { path: string }) {
  const t = useAgTranslation();
  const [heldBack, setHeldBack] = useState<HeldBack | null>(null);
  useEffect(() => {
    let current = true;
    setHeldBack(null);
    ag('dng_standard_held_back', { path })
      .then((found) => current && setHeldBack(found))
      .catch((error) => console.warn('Could not read what the camera held back', error));
    return () => {
      current = false;
    };
  }, [path]);
  if (!heldBack) return null;
  const ev = heldBack.ev.toFixed(1);
  const fill = (text: string) => text.replace('{mode}', t(HELD_BACK_NAMES[heldBack.mode])).replaceAll('{ev}', ev);
  return (
    <p className="mt-1 text-xs text-text-secondary" data-tooltip={fill(t('heldBackTip'))}>
      ⓘ {fill(t('heldBackNote'))}
    </p>
  );
}

/**
 * Under Camera Look: while the photo is fitted (a few seconds, once), the
 * line Auto-Matched shows while it calculates; then, if the look did not beat DNG Standard and the photo
 * shows Auto-Matched instead, the note that says so, its reason in the tip.
 */
export function CameraLookNote({ path }: { path: string }) {
  const t = useAgTranslation();
  const [status, setStatus] = useState<CameraLookStatus | null>(null);
  useEffect(() => {
    let current = true;
    setStatus(null);
    ag('camera_look_fit', { path })
      .then((found) => current && setStatus(found))
      .catch((error) => console.warn('Could not fit the camera look', error));
    return () => {
      current = false;
    };
  }, [path]);
  if (!status) return <p className="mt-1 text-xs text-text-secondary">{t('rawToneCalculating')}</p>;
  if (status.fitted) return null;
  return (
    <p className="mt-1 text-xs text-text-secondary" data-tooltip={status.reason ?? ''}>
      {t('rawToneCameraLookFallback')}
    </p>
  );
}

export default function RawToneRendering() {
  const t = useAgTranslation();
  const selectedImage = useEditorStore((s: any) => s.selectedImage);
  const adjustments = useEditorStore((s: any) => s.adjustments);
  const { setAdjustments } = useEditorActions();
  const path: string | undefined = selectedImage?.path;
  const isRaw = selectedImage?.isRaw === true;
  const asked = rawToneRenderingOf(adjustments);
  const current: string = MODES.includes(asked as RawToneRenderingMode) || isCameraLook(asked) ? asked : 'default';
  const [busy, setBusy] = useState(false);

  const ensureCurve = useCallback(
    async (mode: Exclude<RawToneRenderingMode, 'default'>) => {
      if (!path) return;
      setBusy(true);
      try {
        const curve = await ag('raw_tone_curve', { path, mode });
        if (useEditorStore.getState().selectedImage?.path !== path) return;
        setAdjustments((prev: any) => ({
          ...prev,
          rawToneRendering: mode,
          rawToneCurve: curve,
          rawToneCurveMode: mode,
        }));
      } catch (error) {
        console.warn(`Could not calculate RAW tone curve (${mode})`, error);
      } finally {
        setBusy(false);
      }
    },
    [path, setAdjustments],
  );

  // DNG Standard and Linear need nothing fitted: the renderer reads the photo's
  // curve itself (raw_tone::fill_missing), so a RAW that merely opens in it is not
  // written to. A curve fitted for another rendering - left behind when a
  // rendering is pasted onto the photo - counts as none.
  const fitted = adjustments?.rawToneCurve?.length >= 2 && (adjustments?.rawToneCurveMode ?? current) === current;
  useEffect(() => {
    if (!isRaw || !path || current === 'default' || isReadByRenderer(current) || fitted || busy) {
      return;
    }
    ensureCurve(current as Exclude<RawToneRenderingMode, 'default'>);
  }, [fitted, busy, current, ensureCurve, isRaw, path]);

  if (!isRaw) return null;

  const choose = async (mode: string) => {
    if (busy || mode === current) return;
    if (mode === 'default') {
      setAdjustments((prev: any) => ({
        ...prev,
        rawToneRendering: mode,
        rawToneCurve: null,
        rawToneCurveMode: null,
      }));
      return;
    }
    await ensureCurve(mode as Exclude<RawToneRenderingMode, 'default'>);
  };
  const fujiName = fujiNameOf(current);
  const lookOn = isCameraLook(current);

  return (
    <div>
      <div className="flex items-center gap-3">
        <span className="shrink-0 text-sm font-medium text-text-secondary select-none">{t('rawToneLabel')}</span>
        <select
          value={current}
          disabled={busy}
          onChange={(e) => choose(e.target.value)}
          className="min-w-0 flex-1 text-xs bg-bg-primary text-text-primary rounded px-2 py-1.5 truncate disabled:opacity-50"
          data-tooltip={t('rawToneHelp')}
        >
          <option value="default">{t('rawToneDefault')}</option>
          <option value="baseCurve">{t('rawToneBaseCurve')}</option>
          <option value="autoMatched">{t('rawToneAutoMatched')}</option>
          <option value="dngStandard">{t('rawToneDngStandard')}</option>
          <option value="linear">{t('rawToneLinear')}</option>
          {lookOn && <option value={current}>{fujiName ?? t('rawToneCameraLook')}</option>}
        </select>
      </div>
      {busy && <p className="mt-1 text-xs text-text-secondary">{t('rawToneCalculating')}</p>}
      {lookOn && <p className="mt-1 text-xs text-text-secondary">{t('rawToneLookOn')}</p>}
      {current === CAMERA_LOOK && path && <CameraLookNote path={path} />}
      {fujiName !== null && (
        <p className="mt-1 text-xs text-text-secondary" data-tooltip={t('rawToneFujiTip')}>
          {t('rawToneFujiNote')}
        </p>
      )}
      {isReadByRenderer(current) && path && <HeldBackNote path={path} />}
    </div>
  );
}
