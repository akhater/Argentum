import { useAutoDetectOnLoad } from '../../../argentum/useAutoDetectOnLoad';
import { putLensOn } from '../../../argentum/lensPick';
import { typingInto } from '../../../argentum/typingInto';
import { TYPED_VALUE_KEYS, claimKey } from '../../../argentum/keyOwner';
import LensBuiltinSwitch from '../../../argentum/LensBuiltinSwitch'; // Argentum: the camera's own lens correction
import {
  LENS_BUILTIN_RESET,
  LENSFUN_UNUSED,
  builtinCorrectsVignetting,
  builtinInUse,
  distortionApplied,
  hasDistortion as lensHasDistortion,
} from '../../../argentum/lensBuiltin';
import { isLensShown, withLensShown } from '../../../argentum/lensEye'; // Argentum: the Lens Correction eye
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  FlipHorizontal,
  FlipVertical,
  Grid3x3,
  RectangleHorizontal,
  RectangleVertical,
  RotateCcw,
  RotateCw,
  Ruler,
  X,
  Cuboid,
  Search,
  Check,
  Loader,
  SquareDashed,
  Activity,
  CircleDashed,
  Minus,
  Trash2,
  Info,
  Ban,
  Save,
  Wand2,
} from 'lucide-react';
import { useTranslation, Trans } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';
import { lensfunMakers } from '../../../argentum/lensfunMakers';
import { Adjustments, INITIAL_ADJUSTMENTS } from '../../../utils/adjustments';
import clsx from 'clsx';
import { CustomAspectRatio, Invokes, Orientation } from '../../ui/AppProperties';
import { motion, AnimatePresence } from 'framer-motion';
import Text from '../../ui/Text';
import FoldingPane from '../../../argentum/FoldingPane'; // Argentum: the panes fold by their headings
// Argentum: the Crop and Optics groups.
import EditPageRow from '../../../argentum/EditPageRow';
import { usePhotoStart } from '../../../argentum/EditedTabDot';
import { GEOMETRY_PAGES } from '../../../argentum/editSections';
import { isGeometryPageEdited } from '../../../argentum/editedSections';
import { useAgTranslation } from '../../../argentum/locales';
import Slider from '../../ui/Slider';
import Switch from '../../ui/Switch';
import VisibilityToggle, { HIDDEN_CONTENT_CLASS } from '../../ui/VisibilityToggle';
import Dropdown from '../../ui/Dropdown';
import Button from '../../ui/Button';
import { TEXT_COLOR_KEYS, TextColors, TextVariants, TextWeights } from '../../../types/typography';
import { useEditorStore } from '../../../store/useEditorStore';
import { useEditorActions, withRotation } from '../../../hooks/useEditorActions';
import {
  calculateAreaPreservingCrop,
  calculateCenteredCrop,
  getOrientedDimensions,
  ORIGINAL_RATIO,
  resolveAspectRatio,
} from '../../../utils/cropUtils';
import { Crop } from 'react-image-crop';
import { useShallow } from 'zustand/react/shallow';
import { useContextMenu } from '../../../context/ContextMenuContext';
import { useSettingsStore } from '../../../store/useSettingsStore';
import { useUIStore } from '../../../store/useUIStore';

const BASE_RATIO = 1.618;
const RATIO_TOLERANCE = 0.01;

export type OverlayMode =
  'none' | 'thirds' | 'goldenTriangle' | 'goldenSpiral' | 'phiGrid' | 'armature' | 'diagonal' | 'center';

interface CropPreset {
  name: string;
  value: number | null;
  tooltip: string;
}

interface OverlayOption {
  id: OverlayMode;
  name: string;
  tooltip: string;
}

const greatestCommonDivisor = (a: number, b: number): number => (b === 0 ? a : greatestCommonDivisor(b, a % b));

const formatRatioLabel = (width: number, height: number): string => {
  if (Number.isInteger(width) && Number.isInteger(height)) {
    const divisor = greatestCommonDivisor(width, height);
    const reducedWidth = width / divisor;
    const reducedHeight = height / divisor;
    if (reducedWidth <= 99 && reducedHeight <= 99) {
      return `${reducedWidth}:${reducedHeight}`;
    }
  }
  return `${Number((width / height).toFixed(2))}:1`;
};

export default function CropPanel() {
  const { t } = useTranslation();
  const { showContextMenu } = useContextMenu();
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );
  const selectedImage = useEditorStore((s) => s.selectedImage);
  const adjustments = useEditorStore((s) => s.adjustments);
  const isStraightenActive = useEditorStore((s) => s.isStraightenActive);
  const isAutoStraightening = useEditorStore((s) => s.isAutoStraightening);
  const isGuidedPerspectiveActive = useEditorStore((s) => s.isGuidedPerspectiveActive);
  const activeOverlay = useEditorStore((s) => s.overlayMode);
  const setEditor = useEditorStore((s) => s.setEditor);
  const { setAdjustments, handleRotate } = useEditorActions();

  const [customW, setCustomW] = useState('');
  const [customH, setCustomH] = useState('');
  const [isRotationActive, setIsRotationActive] = useState(false);
  const [preferPortrait, setPreferPortrait] = useState(false);
  const [isEditingCustom, setIsEditingCustom] = useState(false);
  const [isCustomMode, setIsCustomMode] = useState(false);
  const [makers, setMakers] = useState<string[]>([]);
  const [lenses, setLenses] = useState<string[]>([]);
  const [myLenses, setMyLenses] = useState<any[]>([]);
  const [detectionStatus, setDetectionStatus] = useState<'idle' | 'detecting' | 'not_found' | 'success'>('idle');
  const [localRotation, setLocalRotation] = useState<number | null>(null);
  const localRotationRef = useRef<number | null>(null);
  // Argentum: why Auto straighten did nothing, for the photo and angle it ran on.
  const [autoStraightenNote, setAutoStraightenNote] = useState<{
    path: string;
    rotation: number;
    text: string;
  } | null>(null);

  const lensMode = adjustments.lensCorrectionMode || 'manual';

  const [modeBubbleStyle, setModeBubbleStyle] = useState({});
  const isModeInitialAnimation = useRef(true);

  // Argentum: these panes fold by their headings (FoldingPane), so the card
  // inside each no longer folds a second time.
  const agT = useAgTranslation();
  const page = useUIStore((state) => state.geometryPage);
  const photoStart = usePhotoStart(true);
  const isTransformExpanded = true;
  const isLensExpanded = true;

  const PRESETS = useMemo<Array<CropPreset>>(
    () => [
      { name: t('editor.crop.presets.free.name'), value: null, tooltip: t('editor.crop.presets.free.desc') },
      {
        name: t('editor.crop.presets.original.name'),
        value: ORIGINAL_RATIO,
        tooltip: t('editor.crop.presets.original.desc'),
      },
      { name: t('editor.crop.presets.sq.name'), value: 1, tooltip: t('editor.crop.presets.sq.desc') },
      { name: t('editor.crop.presets.r54.name'), value: 5 / 4, tooltip: t('editor.crop.presets.r54.desc') },
      { name: t('editor.crop.presets.r43.name'), value: 4 / 3, tooltip: t('editor.crop.presets.r43.desc') },
      { name: t('editor.crop.presets.r32.name'), value: 3 / 2, tooltip: t('editor.crop.presets.r32.desc') },
      { name: t('editor.crop.presets.r169.name'), value: 16 / 9, tooltip: t('editor.crop.presets.r169.desc') },
      { name: t('editor.crop.presets.r219.name'), value: 21 / 9, tooltip: t('editor.crop.presets.r219.desc') },
      { name: t('editor.crop.presets.r6524.name'), value: 65 / 24, tooltip: t('editor.crop.presets.r6524.desc') },
    ],
    [t],
  );

  const savedAspectRatios = useMemo<Array<CustomAspectRatio>>(
    () =>
      (appSettings?.customAspectRatios ?? []).filter((ratio: CustomAspectRatio) => ratio.width > 0 && ratio.height > 0),
    [appSettings?.customAspectRatios],
  );

  const SAVED_PRESETS = useMemo<Array<CropPreset>>(
    () =>
      savedAspectRatios.map((ratio: CustomAspectRatio) => ({
        name: formatRatioLabel(ratio.width, ratio.height),
        value: ratio.width / ratio.height,
        tooltip: t('editor.crop.custom.savedTooltip', { ratio: `${ratio.width}:${ratio.height}` }),
      })),
    [savedAspectRatios, t],
  );

  const ALL_PRESETS = useMemo<Array<CropPreset>>(() => [...PRESETS, ...SAVED_PRESETS], [PRESETS, SAVED_PRESETS]);

  const OVERLAYS = useMemo<Array<OverlayOption>>(
    () => [
      { id: 'none', name: t('editor.crop.overlays.none.name'), tooltip: t('editor.crop.overlays.none.desc') },
      { id: 'thirds', name: t('editor.crop.overlays.thirds.name'), tooltip: t('editor.crop.overlays.thirds.desc') },
      {
        id: 'diagonal',
        name: t('editor.crop.overlays.diagonal.name'),
        tooltip: t('editor.crop.overlays.diagonal.desc'),
      },
      {
        id: 'goldenTriangle',
        name: t('editor.crop.overlays.triangle.name'),
        tooltip: t('editor.crop.overlays.triangle.desc'),
      },
      {
        id: 'goldenSpiral',
        name: t('editor.crop.overlays.spiral.name'),
        tooltip: t('editor.crop.overlays.spiral.desc'),
      },
      { id: 'phiGrid', name: t('editor.crop.overlays.phiGrid.name'), tooltip: t('editor.crop.overlays.phiGrid.desc') },
      {
        id: 'armature',
        name: t('editor.crop.overlays.armature.name'),
        tooltip: t('editor.crop.overlays.armature.desc'),
      },
      { id: 'center', name: t('editor.crop.overlays.center.name'), tooltip: t('editor.crop.overlays.center.desc') },
    ],
    [t],
  );

  const updateLocalRotation = useCallback(
    (val: number | null) => {
      setLocalRotation(val);
      localRotationRef.current = val;
      setEditor({ liveRotation: val });
    },
    [setEditor],
  );

  const setOverlay = useCallback((mode: OverlayMode) => setEditor({ overlayMode: mode }), [setEditor]);

  const setOverlayRotation = useCallback(
    (updater: React.SetStateAction<number>) => {
      setEditor((state) => ({
        overlayRotation: typeof updater === 'function' ? updater(state.overlayRotation) : updater,
      }));
    },
    [setEditor],
  );

  const lastSyncedRatio = useRef<number | null>(null);

  const { rotation = 0, flipHorizontal = false, flipVertical = false, orientationSteps = 0 } = adjustments;
  const aspectRatio = resolveAspectRatio(adjustments.aspectRatio, selectedImage, orientationSteps);
  const originalRatio = resolveAspectRatio(ORIGINAL_RATIO, selectedImage, orientationSteps);
  const originalDimensions =
    selectedImage?.width && selectedImage?.height
      ? getOrientedDimensions(selectedImage.width, selectedImage.height, orientationSteps)
      : null;

  useEffect(() => {
    lensfunMakers().then(setMakers).catch(console.error);

    invoke('load_settings').then((settings: any) => {
      if (settings?.myLenses) setMyLenses(settings.myLenses);
    });
  }, []);

  useEffect(() => {
    if (adjustments.lensMaker) {
      invoke('get_lensfun_lenses_for_maker', { maker: adjustments.lensMaker })
        .then((l: any) => setLenses(l))
        .catch(console.error);
    } else {
      setLenses([]);
    }
  }, [adjustments.lensMaker]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (typingInto(document.activeElement)) return;

      if (e.ctrlKey || e.metaKey) return;

      if (e.key.toLowerCase() === 'o') {
        e.preventDefault();

        if (e.shiftKey) {
          setOverlayRotation((prev) => (prev + 1) % 4);
        } else {
          const currentIndex = OVERLAYS.findIndex((o) => o.id === activeOverlay);
          const nextIndex = (currentIndex + 1) % OVERLAYS.length;
          setOverlay(OVERLAYS[nextIndex].id);
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [activeOverlay, setOverlay, setOverlayRotation, OVERLAYS]);

  useEffect(() => {
    return () => {
      setEditor({ liveRotation: null });
    };
  }, [setEditor]);

  const activePreset = useMemo(() => {
    if (adjustments.aspectRatio === ORIGINAL_RATIO) {
      return PRESETS.find((p: CropPreset) => p.value === ORIGINAL_RATIO);
    }

    if (aspectRatio === null) {
      return PRESETS.find((p: CropPreset) => p.value === null);
    }

    const numericPresetMatch = ALL_PRESETS.find(
      (p: CropPreset) =>
        p.value &&
        p.value !== ORIGINAL_RATIO &&
        (Math.abs(aspectRatio - p.value) < RATIO_TOLERANCE || Math.abs(aspectRatio - 1 / p.value) < RATIO_TOLERANCE),
    );

    if (numericPresetMatch) {
      return numericPresetMatch;
    }

    if (originalRatio && Math.abs(aspectRatio - originalRatio) < RATIO_TOLERANCE) {
      return PRESETS.find((p: CropPreset) => p.value === ORIGINAL_RATIO);
    }

    return null;
  }, [adjustments.aspectRatio, aspectRatio, originalRatio, PRESETS, ALL_PRESETS]);

  let orientation = Orientation.Horizontal;
  if (activePreset && activePreset.value && activePreset.value !== 1) {
    let baseRatio: number | null = activePreset.value;
    if (activePreset.value === ORIGINAL_RATIO) {
      baseRatio = originalRatio;
    }
    if (baseRatio && aspectRatio && Math.abs(aspectRatio - baseRatio) > RATIO_TOLERANCE) {
      orientation = Orientation.Vertical;
    }
  }

  const isCustomActive = aspectRatio !== null && (isCustomMode || !activePreset);
  const selectedPreset = isCustomActive ? null : activePreset;

  useEffect(() => {
    setIsCustomMode(false);
  }, [selectedImage?.path]);

  useEffect(() => {
    if (aspectRatio && aspectRatio !== 1) {
      setPreferPortrait(aspectRatio < 1);
    }
  }, [aspectRatio]);

  useEffect(() => {
    if (isCustomActive && aspectRatio && !isEditingCustom) {
      if (lastSyncedRatio.current === null || Math.abs(lastSyncedRatio.current - aspectRatio) > RATIO_TOLERANCE) {
        const h = 100;
        const w = aspectRatio * h;
        setCustomW(w.toFixed(1).replace(/\.0$/, ''));
        setCustomH(h.toString());
        lastSyncedRatio.current = aspectRatio;
      }
    } else if (!isCustomActive) {
      setCustomW('');
      setCustomH('');
      lastSyncedRatio.current = null;
    }
  }, [isCustomActive, aspectRatio, isEditingCustom]);

  const applyAspectRatio = useCallback(
    (newAspectRatio: number | null) => {
      if (newAspectRatio === null) {
        setAdjustments((prev: Adjustments) => ({ ...prev, aspectRatio: null }));
        return;
      }
      let newCrop: Crop | null = null;
      if (selectedImage?.width && selectedImage?.height) {
        const ratio = resolveAspectRatio(newAspectRatio, selectedImage, orientationSteps);
        newCrop =
          calculateAreaPreservingCrop(
            selectedImage.width,
            selectedImage.height,
            orientationSteps,
            ratio,
            rotation,
            adjustments.crop,
          ) ?? calculateCenteredCrop(selectedImage.width, selectedImage.height, orientationSteps, ratio, rotation);
      }
      setAdjustments((prev: Adjustments) => ({ ...prev, aspectRatio: newAspectRatio, crop: newCrop }));
    },
    [selectedImage, orientationSteps, rotation, adjustments.crop, setAdjustments],
  );

  const handleCustomInputChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const { name, value } = e.target;
    if (name === 'customW') {
      setCustomW(value);
    } else if (name === 'customH') {
      setCustomH(value);
    }
  };

  const handleCustomInputFocus = () => {
    setIsEditingCustom(true);
  };

  const handleApplyCustomRatio = () => {
    setIsEditingCustom(false);
    const numW = parseFloat(customW);
    const numH = parseFloat(customH);

    if (numW > 0 && numH > 0) {
      const newAspectRatio = numW / numH;
      lastSyncedRatio.current = newAspectRatio;
      if (!adjustments?.aspectRatio || Math.abs(adjustments.aspectRatio - newAspectRatio) > RATIO_TOLERANCE) {
        applyAspectRatio(newAspectRatio);
      }
    }
  };

  const handleCustomInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    // RapidRAW 442a9227: src/components/panel/right/CropPanel.tsx. Enter applies and Escape reverts the
    // ratio here; past the blur the window's Enter or Escape would also apply or cancel the crop.
    claimKey(e, TYPED_VALUE_KEYS);
    if (e.key === 'Enter') {
      e.preventDefault();
      handleApplyCustomRatio();
      (e.target as HTMLInputElement).blur();
    } else if (e.key === 'Escape') {
      setIsEditingCustom(false);
      if (aspectRatio) {
        const h = 100;
        const w = aspectRatio * h;
        setCustomW(w.toFixed(1).replace(/\.0$/, ''));
        setCustomH(h.toString());
      }
      (e.target as HTMLInputElement).blur();
    }
  };

  const customRatioToSave = useMemo(() => {
    const numW = parseFloat(customW);
    const numH = parseFloat(customH);
    if (!(numW > 0) || !(numH > 0)) {
      return null;
    }

    const width = Math.max(numW, numH);
    const height = Math.min(numW, numH);
    const ratio = width / height;
    const isDuplicate = ALL_PRESETS.some(
      (p: CropPreset) => p.value && p.value !== ORIGINAL_RATIO && Math.abs(ratio - p.value) < RATIO_TOLERANCE,
    );

    return isDuplicate ? null : { width, height };
  }, [customW, customH, ALL_PRESETS]);

  const handleSaveCustomRatio = () => {
    if (!appSettings || !customRatioToSave) {
      return;
    }
    handleSettingsChange({ ...appSettings, customAspectRatios: [...savedAspectRatios, customRatioToSave] });
  };

  const handleRemoveSavedRatio = (index: number) => {
    if (!appSettings) {
      return;
    }
    handleSettingsChange({
      ...appSettings,
      customAspectRatios: savedAspectRatios.filter((_: CustomAspectRatio, i: number) => i !== index),
    });
  };

  const handlePresetClick = (preset: CropPreset) => {
    setIsCustomMode(false);

    if (preset.value === ORIGINAL_RATIO) {
      applyAspectRatio(ORIGINAL_RATIO);
      return;
    }

    const targetRatio = preset.value;
    if (selectedPreset === preset && targetRatio && targetRatio !== 1) {
      const newRatio = 1 / (adjustments.aspectRatio ? adjustments.aspectRatio : 1);
      setPreferPortrait(newRatio < 1);
      applyAspectRatio(newRatio);
      return;
    }

    let newAspectRatio = targetRatio;
    if (targetRatio && targetRatio !== 1) {
      if (preferPortrait) {
        newAspectRatio = targetRatio > 1 ? 1 / targetRatio : targetRatio;
      } else {
        newAspectRatio = targetRatio > 1 ? targetRatio : targetRatio;
      }
    }

    applyAspectRatio(newAspectRatio);
  };

  const handleOrientationToggle = useCallback(() => {
    if (aspectRatio && aspectRatio !== 1) {
      const newRatio = 1 / aspectRatio;
      setPreferPortrait(newRatio < 1);
      applyAspectRatio(newRatio);
    }
  }, [aspectRatio, applyAspectRatio]);

  const handleReset = () => {
    setPreferPortrait(false);
    setIsEditingCustom(false);
    setIsCustomMode(false);
    lastSyncedRatio.current = null;
    updateLocalRotation(null);

    setOverlay('thirds');

    setAdjustments((prev: Adjustments) => ({
      ...withLensShown(prev, true),
      aspectRatio: INITIAL_ADJUSTMENTS.aspectRatio,
      crop: INITIAL_ADJUSTMENTS.crop,
      flipHorizontal: INITIAL_ADJUSTMENTS.flipHorizontal ?? false,
      flipVertical: INITIAL_ADJUSTMENTS.flipVertical ?? false,
      orientationSteps: INITIAL_ADJUSTMENTS.orientationSteps ?? 0,
      rotation: INITIAL_ADJUSTMENTS.rotation ?? 0,
      transformDistortion: INITIAL_ADJUSTMENTS.transformDistortion ?? 0,
      transformVertical: INITIAL_ADJUSTMENTS.transformVertical ?? 0,
      transformHorizontal: INITIAL_ADJUSTMENTS.transformHorizontal ?? 0,
      transformRotate: INITIAL_ADJUSTMENTS.transformRotate ?? 0,
      transformAspect: INITIAL_ADJUSTMENTS.transformAspect ?? 0,
      transformScale: INITIAL_ADJUSTMENTS.transformScale ?? 100,
      transformXOffset: INITIAL_ADJUSTMENTS.transformXOffset ?? 0,
      transformYOffset: INITIAL_ADJUSTMENTS.transformYOffset ?? 0,
      guidedPerspective: INITIAL_ADJUSTMENTS.guidedPerspective,
      lensMaker: INITIAL_ADJUSTMENTS.lensMaker,
      lensModel: INITIAL_ADJUSTMENTS.lensModel,
      lensDistortionAmount: INITIAL_ADJUSTMENTS.lensDistortionAmount,
      lensVignetteAmount: INITIAL_ADJUSTMENTS.lensVignetteAmount,
      lensTcaAmount: INITIAL_ADJUSTMENTS.lensTcaAmount,
      lensDistortionEnabled: INITIAL_ADJUSTMENTS.lensDistortionEnabled,
      lensTcaEnabled: INITIAL_ADJUSTMENTS.lensTcaEnabled,
      lensVignetteEnabled: INITIAL_ADJUSTMENTS.lensVignetteEnabled,
      lensDistortionParams: INITIAL_ADJUSTMENTS.lensDistortionParams,
      lensCorrectionMode: INITIAL_ADJUSTMENTS.lensCorrectionMode,
      ...LENS_BUILTIN_RESET,
    }));
  };

  const isPresetActive = (preset: CropPreset) => preset === selectedPreset;
  const isOrientationToggleDisabled = !aspectRatio || aspectRatio === 1 || selectedPreset?.value === ORIGINAL_RATIO;

  const fineRotation = useMemo(() => {
    return rotation || 0;
  }, [rotation]);

  // Argentum: a turn-drag on the photo (useCropTurn.ts) moves the number too.
  const liveRotation = useEditorStore((s) => s.liveRotation);
  const displayRotation = localRotation ?? liveRotation ?? fineRotation;

  const handleFineRotationChange = (e: { target: { value: number | string } }) => {
    const newFineRotation = parseFloat(String(e.target.value));
    if (isRotationActive) {
      updateLocalRotation(newFineRotation);
    } else {
      setAdjustments((prev: Adjustments) => ({ ...prev, rotation: newFineRotation }));
    }
  };

  const resetFineRotation = () => {
    updateLocalRotation(null);
    setAdjustments((prev: Partial<Adjustments>) => ({ ...prev, rotation: 0 }));
  };

  // Argentum: the Auto button. Adapted from RapidRAW's handleAutoStraighten
  // (src/hooks/useEditorActions.ts, 30c86ccb / d73d291f): the same detection
  // command, crop refit (withRotation), undo step and busy flag, so Shift+S and
  // the menus share it. Theirs reports through toasts; here the outcome shows
  // under the button, which needs its result, and theirs returns none.
  const handleAutoStraightenButton = async () => {
    const { selectedImage: image, isAutoStraightening: busy, adjustments: before } = useEditorStore.getState();
    if (!image?.isReady || busy) return;
    const note = (text: string) => setAutoStraightenNote({ path: image.path, rotation: before.rotation || 0, text });
    setAutoStraightenNote(null);
    setEditor({ isAutoStraightening: true });
    try {
      const detected: number | null = await invoke(Invokes.CalculateAutoStraighten, { jsAdjustments: before });
      const current = useEditorStore.getState().selectedImage;
      if (current?.path !== image.path) return;
      if (detected === null) {
        note(agT('crop166NoLines'));
        return;
      }
      updateLocalRotation(null);
      setEditor({ isStraightenActive: false });
      setAdjustments((prev: Adjustments) => withRotation(prev, current, detected));
    } catch (err) {
      note(agT('crop166Failed').replace('{error}', String(err)));
    } finally {
      setEditor({ isAutoStraightening: false });
    }
  };
  // Gone once the photo or its angle changes (another photo, the slider, Shift+S).
  const autoStraightenMessage =
    autoStraightenNote &&
    autoStraightenNote.path === selectedImage?.path &&
    autoStraightenNote.rotation === fineRotation
      ? autoStraightenNote.text
      : null;

  const handleOverlayCycle = () => {
    const currentIndex = OVERLAYS.findIndex((o) => o.id === activeOverlay);
    const nextIndex = (currentIndex + 1) % OVERLAYS.length;
    setOverlay(OVERLAYS[nextIndex].id);
  };

  const getOverlayTooltip = () => {
    const current = OVERLAYS.find((o) => o.id === activeOverlay);
    if (!current) return t('editor.crop.tooltips.compositionOverlay');
    const isRotatable = ['goldenSpiral', 'goldenTriangle'].includes(activeOverlay);
    const rotateHint = isRotatable ? t('editor.crop.tooltips.rotateHint') : '';
    return t('editor.crop.tooltips.overlayDetails', { name: current.name, rotateHint });
  };

  const getOrientationTooltip = () => {
    if (isOrientationToggleDisabled) {
      return t('editor.crop.tooltips.switchOrientation');
    }
    return orientation === Orientation.Vertical
      ? t('editor.crop.tooltips.switchToLandscape')
      : t('editor.crop.tooltips.switchToPortrait');
  };

  const handleDragStateChange = useCallback(
    (isDragging: boolean) => {
      if (isDragging) {
        setIsRotationActive(true);
        setEditor({ isRotationActive: true });
      } else {
        setIsRotationActive(false);
        setEditor({ isRotationActive: false });
        if (localRotationRef.current !== null) {
          const finalRot = localRotationRef.current;
          updateLocalRotation(null);
          setAdjustments((prev: Adjustments) => ({ ...prev, rotation: finalRot }));
        }
      }
    },
    [setEditor, updateLocalRotation, setAdjustments],
  );

  const handleAutoDetectLens = useCallback(async () => {
    const path = selectedImage?.path;
    const exifMaker = selectedImage?.exif?.Make;
    const exifModel = selectedImage?.exif?.LensModel;
    const exifCameraModel = selectedImage?.exif?.Model;

    if (!exifMaker || (!exifModel && !exifCameraModel)) {
      setDetectionStatus('not_found');
      return;
    }

    setDetectionStatus('detecting');
    try {
      const result: [string, string] | null = await invoke('autodetect_lens', {
        maker: exifMaker,
        model: exifModel ?? '',
        cameraModel: exifCameraModel ?? '',
        exif: selectedImage?.exif ?? {},
      });

      if (result) {
        const [detectedMaker, detectedModel] = result;
        const applied = await putLensOn(path, selectedImage?.exif ?? {}, detectedMaker, detectedModel, setAdjustments, {
          lensCorrectionMode: 'auto',
        });
        if (!applied) {
          setDetectionStatus('idle'); // another photo was opened meanwhile
          return;
        }

        setDetectionStatus('success');
        setTimeout(() => setDetectionStatus('idle'), 2000);
      } else {
        setDetectionStatus('not_found');
      }
    } catch {
      setDetectionStatus('not_found');
    }
  }, [selectedImage?.path, selectedImage?.exif, setAdjustments]);

  // Argentum: auto-detect on load, not only when the Auto button is clicked.
  useAutoDetectOnLoad(selectedImage, adjustments, handleAutoDetectLens);

  const handleMakerChange = useCallback(
    (maker: string) => {
      setAdjustments((prev) => ({
        ...prev,
        lensMaker: maker,
        lensModel: null,
        lensDistortionParams: null,
      }));
      setLenses([]);
    },
    [setAdjustments],
  );

  const handleModelChange = useCallback(
    async (model: string) => {
      if (!adjustments.lensMaker) return;
      await putLensOn(selectedImage?.path, selectedImage?.exif ?? {}, adjustments.lensMaker, model, setAdjustments);
    },
    [adjustments.lensMaker, selectedImage?.path, selectedImage?.exif, setAdjustments],
  );

  const handleMyLensSelect = useCallback(
    async (val: string) => {
      if (!val || val === 'none') return;
      const index = parseInt(val);
      const selected = myLenses[index];
      if (!selected) return;

      invoke('get_lensfun_lenses_for_maker', { maker: selected.maker })
        .then((l: any) => setLenses(l))
        .catch(console.error);

      await putLensOn(selectedImage?.path, selectedImage?.exif ?? {}, selected.maker, selected.model, setAdjustments);
    },
    [myLenses, selectedImage?.path, selectedImage?.exif, setAdjustments],
  );

  // Argentum: while the camera's own correction is on, the rows act on it.
  const builtin = builtinInUse(adjustments);
  const hasDistortion = lensHasDistortion(adjustments); // Argentum: argentum/lensBuiltin.ts
  const hasTca = builtin
    ? builtin.chromatic != null
    : Math.abs((adjustments.lensDistortionParams?.tca_vr || 1) - 1) > 1e-5 ||
      Math.abs((adjustments.lensDistortionParams?.tca_vb || 1) - 1) > 1e-5;
  const hasVignetting = builtin
    ? builtinCorrectsVignetting(builtin)
    : Math.abs(adjustments.lensDistortionParams?.vig_k1 || 0) > 1e-6 ||
      Math.abs(adjustments.lensDistortionParams?.vig_k2 || 0) > 1e-6 ||
      Math.abs(adjustments.lensDistortionParams?.vig_k3 || 0) > 1e-6;

  const myLensOptions = useMemo(() => {
    if (myLenses.length === 0) {
      return [{ label: t('modals.lensCorrection.manageLensesPlaceholder'), value: 'none' }];
    }
    return myLenses.map((l, i) => ({
      label: `${l.maker} - ${l.model}`,
      value: i.toString(),
    }));
  }, [myLenses, t]);

  useEffect(() => {
    const selectedIndex = lensMode === 'auto' ? 0 : 1;
    const targetX = `${selectedIndex * 100}%`;
    const targetWidth = '50%';

    if (isModeInitialAnimation.current) {
      const initialX = lensMode === 'manual' ? '100%' : '-25%';
      setModeBubbleStyle({
        x: [initialX, targetX],
        width: targetWidth,
      });
      isModeInitialAnimation.current = false;
    } else {
      setModeBubbleStyle({
        x: targetX,
        width: targetWidth,
      });
    }
  }, [lensMode]);

  const handleModeChange = useCallback(
    (mode: 'auto' | 'manual') => {
      setAdjustments((prev) => ({ ...prev, lensCorrectionMode: mode }));
      if (mode === 'auto') {
        handleAutoDetectLens();
      }
    },
    [handleAutoDetectLens, setAdjustments],
  );

  const handleTransformContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();

    const handleResetTransform = () => {
      setEditor({ isGuidedPerspectiveActive: false });
      setAdjustments((prev: Adjustments) => ({
        ...prev,
        transformDistortion: INITIAL_ADJUSTMENTS.transformDistortion ?? 0,
        transformVertical: INITIAL_ADJUSTMENTS.transformVertical ?? 0,
        transformHorizontal: INITIAL_ADJUSTMENTS.transformHorizontal ?? 0,
        transformRotate: INITIAL_ADJUSTMENTS.transformRotate ?? 0,
        transformAspect: INITIAL_ADJUSTMENTS.transformAspect ?? 0,
        transformScale: INITIAL_ADJUSTMENTS.transformScale ?? 100,
        transformXOffset: INITIAL_ADJUSTMENTS.transformXOffset ?? 0,
        transformYOffset: INITIAL_ADJUSTMENTS.transformYOffset ?? 0,
        guidedPerspective: INITIAL_ADJUSTMENTS.guidedPerspective,
      }));
    };

    showContextMenu(e.clientX, e.clientY, [
      {
        label: t('editor.adjustments.actions.resetSectionSettings', {
          section: t('modals.transform.title'),
        }),
        icon: RotateCcw,
        onClick: handleResetTransform,
      },
    ]);
  };

  const handleLensContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();

    const handleResetLens = () => {
      setDetectionStatus('idle');
      setLenses([]);
      setAdjustments((prev: Adjustments) => ({
        ...withLensShown(prev, true),
        lensMaker: INITIAL_ADJUSTMENTS.lensMaker,
        lensModel: INITIAL_ADJUSTMENTS.lensModel,
        lensDistortionAmount: INITIAL_ADJUSTMENTS.lensDistortionAmount,
        lensVignetteAmount: INITIAL_ADJUSTMENTS.lensVignetteAmount,
        lensTcaAmount: INITIAL_ADJUSTMENTS.lensTcaAmount,
        lensDistortionEnabled: INITIAL_ADJUSTMENTS.lensDistortionEnabled,
        lensTcaEnabled: INITIAL_ADJUSTMENTS.lensTcaEnabled,
        lensVignetteEnabled: INITIAL_ADJUSTMENTS.lensVignetteEnabled,
        lensDistortionParams: INITIAL_ADJUSTMENTS.lensDistortionParams,
        lensCorrectionMode: INITIAL_ADJUSTMENTS.lensCorrectionMode,
        chromaticAberrationRedCyan: INITIAL_ADJUSTMENTS.chromaticAberrationRedCyan,
        chromaticAberrationBlueYellow: INITIAL_ADJUSTMENTS.chromaticAberrationBlueYellow,
        ...LENS_BUILTIN_RESET,
      }));
    };

    showContextMenu(e.clientX, e.clientY, [
      {
        label: t('editor.adjustments.actions.resetSectionSettings', {
          section: t('modals.lensCorrection.title'),
        }),
        icon: RotateCcw,
        onClick: handleResetLens,
      },
    ]);
  };

  return (
    <div className="flex flex-col h-full">
      {/* Argentum: the Crop and Optics names in place of a title, as on the Edit tab. */}
      <div className="p-3 flex justify-between items-center shrink-0 border-b border-surface" data-ag-page-head>
        {selectedImage ? (
          <EditPageRow
            label={t('editor.crop.title')}
            pages={GEOMETRY_PAGES.map(({ id }) => ({
              id,
              title: t(`editor.crop.groups.${id}`),
              edited: !!photoStart && isGeometryPageEdited(adjustments, id, photoStart),
            }))}
            current={page}
            onPick={(geometryPage) => useUIStore.setState({ geometryPage })}
          />
        ) : (
          <span />
        )}
        <div className="flex items-center gap-1">
          {selectedImage && page === 'optics' && (
            <VisibilityToggle
              isVisible={isLensShown(adjustments)}
              onToggle={() => setAdjustments((prev: Adjustments) => withLensShown(prev, !isLensShown(prev)))}
            />
          )}
          <button
            className="p-2 rounded-full hover:bg-surface transition-colors"
            onClick={handleReset}
            data-tooltip={t('editor.crop.resetTooltip')}
          >
            <RotateCcw size={18} />
          </button>
        </div>
      </div>

      <div className="grow overflow-y-auto p-3 space-y-6 custom-scrollbar" data-ag-sections>
        {selectedImage ? (
          <>
            <FoldingPane
              id="crop.aspect"
              title={t('editor.crop.aspectRatioHeading')}
              actions={
                <>
                  <button
                    className="p-1.5 rounded-md hover:bg-surface transition-colors"
                    onClick={handleOverlayCycle}
                    data-tooltip={getOverlayTooltip()}
                  >
                    <Grid3x3 size={16} />
                  </button>
                  <button
                    className="p-1.5 rounded-md hover:bg-surface disabled:opacity-50 disabled:cursor-not-allowed"
                    disabled={isOrientationToggleDisabled}
                    onClick={handleOrientationToggle}
                    data-tooltip={getOrientationTooltip()}
                  >
                    {orientation === Orientation.Vertical ? (
                      <RectangleVertical size={16} />
                    ) : (
                      <RectangleHorizontal size={16} />
                    )}
                  </button>
                </>
              }
            >
              <div className="grid grid-cols-3 gap-2">
                {ALL_PRESETS.map((preset: CropPreset, index: number) => {
                  const savedIndex = index - PRESETS.length;
                  return (
                    <motion.div
                      className={clsx(
                        'relative group px-2 py-1.5 rounded-md transition-colors text-center cursor-pointer',
                        isPresetActive(preset) ? 'bg-accent' : 'bg-surface hover:bg-card-active',
                      )}
                      key={savedIndex < 0 ? preset.name : `saved-${savedIndex}`}
                      onClick={() => handlePresetClick(preset)}
                      data-tooltip={
                        preset.value === ORIGINAL_RATIO && originalDimensions
                          ? `${preset.tooltip} (${formatRatioLabel(originalDimensions.width, originalDimensions.height)})`
                          : preset.tooltip
                      }
                      whileTap={{ scale: 0.98 }}
                      transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                    >
                      <Text color={isPresetActive(preset) ? TextColors.button : TextColors.secondary}>
                        {preset.name}
                      </Text>
                      {savedIndex >= 0 && (
                        <button
                          className="absolute -top-1 -right-1 z-10 p-0.5 rounded-full bg-card-active text-text-secondary opacity-0 group-hover:opacity-100 hover:bg-red-500/20 hover:text-red-500 transition-all"
                          onClick={(e: React.MouseEvent) => {
                            e.stopPropagation();
                            handleRemoveSavedRatio(savedIndex);
                          }}
                          data-tooltip={t('editor.crop.custom.removeTooltip')}
                        >
                          <X size={10} />
                        </button>
                      )}
                    </motion.div>
                  );
                })}
              </div>
              <div>
                <motion.div
                  className={clsx(
                    'w-full px-2 py-1.5 rounded-md transition-colors cursor-pointer text-center',
                    isCustomActive ? 'bg-accent' : 'bg-surface hover:bg-card-active',
                  )}
                  onClick={() => {
                    let newAspectRatio = BASE_RATIO;
                    if (preferPortrait || (originalRatio && originalRatio < 1)) {
                      newAspectRatio = 1 / BASE_RATIO;
                    }
                    setIsCustomMode(true);
                    applyAspectRatio(newAspectRatio);
                  }}
                  data-tooltip={t('editor.crop.presets.custom.tooltip')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <Text color={isCustomActive ? TextColors.button : TextColors.secondary}>
                    {t('editor.crop.presets.custom.name')}
                  </Text>
                </motion.div>
                <div
                  className={clsx(
                    'mt-2 bg-surface p-2 rounded-md transition-opacity',
                    isCustomActive ? 'opacity-100' : 'opacity-50 pointer-events-none',
                  )}
                >
                  <div className="flex items-center justify-center gap-2">
                    <input
                      className="w-full bg-bg-primary text-center rounded-md p-1 border border-surface focus:border-accent focus:ring-accent text-text-secondary focus:text-text-primary"
                      min="0"
                      name="customW"
                      onBlur={handleApplyCustomRatio}
                      onChange={handleCustomInputChange}
                      onFocus={handleCustomInputFocus}
                      onKeyDown={handleCustomInputKeyDown}
                      placeholder={t('editor.crop.custom.wPlaceholder')}
                      data-tooltip={t('editor.crop.custom.wTooltip')}
                      type="number"
                      value={customW}
                    />
                    <X size={16} className={`shrink-0 ${TEXT_COLOR_KEYS[TextColors.secondary]}`} />
                    <input
                      className="w-full bg-bg-primary text-center rounded-md p-1 border border-surface focus:border-accent focus:ring-accent text-text-secondary focus:text-text-primary"
                      min="0"
                      name="customH"
                      onBlur={handleApplyCustomRatio}
                      onChange={handleCustomInputChange}
                      onFocus={handleCustomInputFocus}
                      onKeyDown={handleCustomInputKeyDown}
                      placeholder={t('editor.crop.custom.hPlaceholder')}
                      data-tooltip={t('editor.crop.custom.hTooltip')}
                      type="number"
                      value={customH}
                    />
                    <button
                      className="shrink-0 p-1.5 rounded-md text-text-secondary hover:bg-card-active hover:text-text-primary disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
                      disabled={!appSettings || !customRatioToSave}
                      onClick={handleSaveCustomRatio}
                      data-tooltip={t('editor.crop.custom.saveTooltip')}
                    >
                      <Save size={16} />
                    </button>
                  </div>
                </div>
              </div>
            </FoldingPane>

            <FoldingPane id="crop.rotation" title={t('editor.crop.rotationHeading')}>
              <div className="bg-surface px-4 pt-3 pb-4 rounded-lg" data-ag-rotation>
                <Slider
                  label={
                    <div className="flex items-center gap-2">
                      <button
                        onClick={() => {
                          setEditor((state) => ({
                            isStraightenActive: !state.isStraightenActive,
                          }));
                        }}
                        className={clsx(
                          'p-1.5 rounded-md transition-colors',
                          isStraightenActive
                            ? 'bg-accent text-button-text'
                            : 'text-text-secondary hover:bg-card-active hover:text-text-primary',
                        )}
                        data-tooltip={t('editor.crop.tooltips.straighten')}
                      >
                        <Ruler size={14} />
                      </button>
                      <button
                        onClick={handleAutoStraightenButton}
                        className="flex items-center gap-1 p-1.5 rounded-md text-xs leading-none text-text-secondary transition-colors cursor-pointer hover:bg-card-active hover:text-text-primary disabled:cursor-wait"
                        data-tooltip={agT('crop166AutoTip')}
                        disabled={isAutoStraightening || !selectedImage?.isReady}
                      >
                        {isAutoStraightening ? (
                          <>
                            <Loader size={14} className="animate-spin" />
                            {agT('crop166Levelling')}
                          </>
                        ) : (
                          <>
                            <Wand2 size={14} />
                            {agT('crop166Auto')}
                          </>
                        )}
                      </button>
                      <button
                        className="p-1.5 rounded-md text-text-secondary transition-colors cursor-pointer hover:bg-card-active hover:text-text-primary"
                        onClick={resetFineRotation}
                        data-tooltip={t('editor.crop.tooltips.resetFineRotation')}
                        disabled={displayRotation === 0}
                      >
                        <RotateCcw size={14} />
                      </button>
                    </div>
                  }
                  min={-45}
                  max={45}
                  step={0.1}
                  value={displayRotation}
                  defaultValue={0}
                  suffix="°"
                  onChange={handleFineRotationChange}
                  onDragStateChange={handleDragStateChange}
                />
                {autoStraightenMessage && (
                  <Text as="div" variant={TextVariants.small} color={TextColors.secondary}>
                    {autoStraightenMessage}
                  </Text>
                )}
              </div>
            </FoldingPane>

            <FoldingPane id="crop.orientation" title={t('editor.crop.orientationHeading')}>
              <div className="grid grid-cols-2 gap-2">
                <motion.div
                  className="flex flex-col items-center justify-center p-3 cursor-pointer rounded-lg transition-colors bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary"
                  onClick={() => handleRotate(-90)}
                  data-tooltip={t('editor.crop.tooltips.rotateLeft')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <RotateCcw size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.rotateLeft')}</span>
                </motion.div>
                <motion.div
                  className="flex flex-col items-center justify-center p-3 cursor-pointer rounded-lg transition-colors bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary"
                  onClick={() => handleRotate(90)}
                  data-tooltip={t('editor.crop.tooltips.rotateRight')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <RotateCw size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.rotateRight')}</span>
                </motion.div>
                <motion.div
                  className={clsx(
                    'flex flex-col items-center justify-center p-3 cursor-pointer rounded-lg transition-colors',
                    flipHorizontal
                      ? 'bg-accent text-button-text'
                      : 'bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary',
                  )}
                  onClick={() =>
                    setAdjustments((prev: Adjustments) => ({
                      ...prev,
                      flipHorizontal: !prev.flipHorizontal,
                    }))
                  }
                  data-tooltip={t('editor.crop.tooltips.flipHoriz')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <FlipHorizontal size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.flipHoriz')}</span>
                </motion.div>
                <motion.div
                  className={clsx(
                    'flex flex-col items-center justify-center p-3 cursor-pointer rounded-lg transition-colors',
                    flipVertical
                      ? 'bg-accent text-button-text'
                      : 'bg-surface text-text-secondary hover:bg-card-active hover:text-text-primary',
                  )}
                  onClick={() => setAdjustments((prev: Adjustments) => ({ ...prev, flipVertical: !prev.flipVertical }))}
                  data-tooltip={t('editor.crop.tooltips.flipVert')}
                  whileTap={{ scale: 0.98 }}
                  transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                >
                  <FlipVertical size={20} className="transition-none" />
                  <span className="text-xs mt-2 transition-none">{t('editor.crop.labels.flipVert')}</span>
                </motion.div>
              </div>
            </FoldingPane>

            <FoldingPane id="crop.transform" title={t('modals.transform.title')}>
              <div className="bg-surface rounded-xl overflow-hidden" onContextMenu={handleTransformContextMenu}>
                <AnimatePresence initial={false}>
                  {isTransformExpanded && (
                    <motion.div
                      key="transform-accordion"
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: 'auto', opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={{
                        height: { duration: 0.35, ease: [0.25, 0.1, 0.25, 1] },
                        opacity: { duration: 0.25, ease: 'easeOut' },
                      }}
                      style={{ overflow: 'hidden' }}
                      className="overflow-hidden"
                    >
                      <div className="px-4 pb-4 pt-4 flex flex-col gap-6">
                        <div>
                          <Text variant={TextVariants.heading} className="mb-2">
                            {t('modals.transform.guided')}
                          </Text>
                          <div className="space-y-3">
                            <motion.button
                              type="button"
                              onClick={() => setEditor({ isGuidedPerspectiveActive: !isGuidedPerspectiveActive })}
                              whileTap={{ scale: 0.98 }}
                              transition={{ type: 'spring', stiffness: 400, damping: 17 }}
                              className={clsx(
                                'w-full flex items-center justify-center p-2.5 rounded-lg text-sm font-medium cursor-pointer transition-colors',
                                isGuidedPerspectiveActive
                                  ? 'bg-accent text-button-text group hover:bg-red-600 hover:text-white'
                                  : 'bg-bg-secondary text-text-secondary hover:bg-card-active hover:text-text-primary',
                              )}
                            >
                              {isGuidedPerspectiveActive ? (
                                <>
                                  <span className="flex items-center gap-2 group-hover:hidden">
                                    <Cuboid size={16} />
                                    {t('editor.guided.drawingActive')}
                                  </span>
                                  <span className="hidden items-center gap-2 group-hover:flex">
                                    <Ban size={16} />
                                    {t('editor.guided.cancel')}
                                  </span>
                                </>
                              ) : (
                                <span className="flex items-center gap-2">
                                  <Cuboid size={16} />
                                  {t('modals.transform.guided')}
                                </span>
                              )}
                            </motion.button>

                            {adjustments.guidedPerspective?.lines && adjustments.guidedPerspective.lines.length > 0 && (
                              <div className="p-3 bg-bg-primary rounded-md border border-surface flex flex-col gap-2">
                                <div className="flex justify-between items-center text-xs font-medium">
                                  <span>{t('editor.guided.linesStatus')}</span>
                                  <span
                                    className={clsx(
                                      adjustments.guidedPerspective.lines.length >= 2
                                        ? 'text-accent'
                                        : 'text-text-secondary',
                                    )}
                                  >
                                    {adjustments.guidedPerspective.lines.length} / 4
                                  </span>
                                </div>
                                <div className="flex flex-col gap-1 mt-1">
                                  {adjustments.guidedPerspective.lines.map((line: any, idx: number) => (
                                    <div
                                      key={line.id}
                                      className="flex items-center gap-2 p-2 rounded-md bg-surface transition-colors group"
                                    >
                                      <Text
                                        as="div"
                                        color={TextColors.secondary}
                                        className="p-0.5 rounded transition-colors shrink-0 flex items-center justify-center"
                                      >
                                        <Minus size={16} />
                                      </Text>
                                      <div className="flex-1 min-w-0">
                                        <Text
                                          color={TextColors.primary}
                                          weight={TextWeights.medium}
                                          className="truncate select-none text-xs capitalize"
                                        >
                                          {line.type} Guide #{idx + 1}
                                        </Text>
                                      </div>
                                      <button
                                        className="p-1 hover:text-red-500 text-text-secondary transition-colors"
                                        onClick={() => {
                                          const newLines = adjustments.guidedPerspective!.lines.filter(
                                            (l: any) => l.id !== line.id,
                                          );
                                          setAdjustments((prev) => ({
                                            ...prev,
                                            guidedPerspective: {
                                              ...prev.guidedPerspective,
                                              lines: newLines,
                                              enabled: newLines.length >= 2,
                                            },
                                          }));
                                        }}
                                      >
                                        <Trash2 size={16} />
                                      </button>
                                    </div>
                                  ))}
                                </div>
                              </div>
                            )}
                          </div>
                        </div>

                        <div>
                          <Text variant={TextVariants.heading} className="mb-2">
                            {t('modals.transform.distortion')}
                          </Text>
                          <div className="space-y-3">
                            <Slider
                              label={t('modals.transform.amount')}
                              step={1}
                              value={adjustments.transformDistortion || 0}
                              min={-100}
                              max={100}
                              defaultValue={0}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformDistortion: Number(e.target.value),
                                }))
                              }
                            />
                          </div>
                        </div>

                        <div>
                          <Text variant={TextVariants.heading} className="mb-2">
                            {t('modals.transform.perspective')}
                          </Text>
                          <div className="space-y-3">
                            <Slider
                              label={t('modals.transform.vertical')}
                              step={1}
                              value={adjustments.transformVertical || 0}
                              min={-100}
                              max={100}
                              defaultValue={0}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformVertical: Number(e.target.value),
                                }))
                              }
                            />
                            <Slider
                              label={t('modals.transform.horizontal')}
                              step={1}
                              value={adjustments.transformHorizontal || 0}
                              min={-100}
                              max={100}
                              defaultValue={0}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformHorizontal: Number(e.target.value),
                                }))
                              }
                            />
                          </div>
                        </div>

                        <div>
                          <Text variant={TextVariants.heading} className="mb-2">
                            {t('modals.transform.title')}
                          </Text>
                          <div className="space-y-3">
                            <Slider
                              label={t('modals.transform.rotate')}
                              step={0.1}
                              value={adjustments.transformRotate || 0}
                              min={-45}
                              max={45}
                              defaultValue={0}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformRotate: Number(e.target.value),
                                }))
                              }
                            />
                            <Slider
                              label={t('modals.transform.aspect')}
                              step={1}
                              value={adjustments.transformAspect || 0}
                              min={-100}
                              max={100}
                              defaultValue={0}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformAspect: Number(e.target.value),
                                }))
                              }
                            />
                            <Slider
                              label={t('modals.transform.scale')}
                              step={1}
                              value={adjustments.transformScale || 100}
                              min={50}
                              max={150}
                              defaultValue={100}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformScale: Number(e.target.value),
                                }))
                              }
                            />
                          </div>
                        </div>

                        <div>
                          <Text variant={TextVariants.heading} className="mb-2">
                            {t('modals.transform.offset')}
                          </Text>
                          <div className="space-y-3">
                            <Slider
                              label={t('modals.transform.xAxis')}
                              step={1}
                              value={adjustments.transformXOffset || 0}
                              min={-100}
                              max={100}
                              defaultValue={0}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformXOffset: Number(e.target.value),
                                }))
                              }
                            />
                            <Slider
                              label={t('modals.transform.yAxis')}
                              step={1}
                              value={adjustments.transformYOffset || 0}
                              min={-100}
                              max={100}
                              defaultValue={0}
                              onChange={(e) =>
                                setAdjustments((prev) => ({
                                  ...prev,
                                  transformYOffset: Number(e.target.value),
                                }))
                              }
                            />
                          </div>
                        </div>
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </FoldingPane>

            <FoldingPane id="crop.lens" title={t('modals.lensCorrection.title')}>
              <div className="bg-surface rounded-xl overflow-hidden mb-6" onContextMenu={handleLensContextMenu}>
                <AnimatePresence initial={false}>
                  {isLensExpanded && (
                    <motion.div
                      initial={{ height: 0, opacity: 0 }}
                      animate={{ height: 'auto', opacity: 1 }}
                      exit={{ height: 0, opacity: 0 }}
                      transition={{ duration: 0.25, ease: [0.4, 0, 0.2, 1] }}
                      className="overflow-hidden"
                    >
                      <div
                        className={clsx(
                          'px-4 pb-4 pt-4 flex flex-col gap-4',
                          !isLensShown(adjustments) && HIDDEN_CONTENT_CLASS,
                        )}
                      >
                        <LensBuiltinSwitch adjustments={adjustments} setAdjustments={setAdjustments} />
                        {distortionApplied(adjustments) && (
                          <p className="text-xs text-text-secondary">{agT('lensDistortionApplied')}</p>
                        )}
                        <div className={clsx('w-full p-1 bg-card-active rounded-md', builtin && LENSFUN_UNUSED)}>
                          <div className="relative flex w-full">
                            <motion.div
                              className="absolute top-0 bottom-0 z-0 bg-accent"
                              style={{ borderRadius: 6 }}
                              animate={modeBubbleStyle}
                              transition={{ type: 'spring', bounce: 0.2, duration: 0.6 }}
                            />
                            <button
                              onClick={() => handleModeChange('auto')}
                              className={clsx(
                                'relative flex-1 flex items-center justify-center gap-2 px-3 p-1.5 text-sm font-medium rounded-md transition-colors',
                                lensMode === 'auto' ? 'text-button-text' : 'text-text-primary hover:bg-surface/50',
                              )}
                              style={{ WebkitTapHighlightColor: 'transparent' }}
                            >
                              <span className="relative z-10 flex items-center">
                                {t('modals.lensCorrection.modeAuto')}
                              </span>
                            </button>
                            <button
                              onClick={() => handleModeChange('manual')}
                              className={clsx(
                                'relative flex-1 flex items-center justify-center gap-2 px-3 p-1.5 text-sm font-medium rounded-md transition-colors',
                                lensMode === 'manual' ? 'text-button-text' : 'text-text-primary hover:bg-surface/50',
                              )}
                              style={{ WebkitTapHighlightColor: 'transparent' }}
                            >
                              <span className="relative z-10 flex items-center">
                                {t('modals.lensCorrection.modeManual')}
                              </span>
                            </button>
                          </div>
                        </div>

                        {lensMode === 'auto' ? (
                          <div
                            className={clsx(
                              'w-full flex items-center justify-center gap-2 p-3 text-sm rounded-md border transition-colors',
                              builtin && LENSFUN_UNUSED,
                              detectionStatus === 'not_found'
                                ? 'bg-red-500/10 text-red-400 border-red-500/20'
                                : adjustments.lensMaker
                                  ? 'bg-green-500/10 text-green-400 border-green-500/20'
                                  : 'bg-bg-primary border-surface text-text-secondary',
                            )}
                          >
                            {detectionStatus === 'detecting' ? (
                              <>
                                <Loader size={16} className="animate-spin" /> {t('modals.lensCorrection.detectingExif')}
                              </>
                            ) : detectionStatus === 'not_found' ? (
                              t('modals.lensCorrection.lensProfileNotFound')
                            ) : adjustments.lensMaker && adjustments.lensModel ? (
                              <>
                                <Check size={16} /> {adjustments.lensMaker} - {adjustments.lensModel}
                              </>
                            ) : (
                              <>
                                <Search size={16} /> {t('modals.lensCorrection.waitingAutoDetect')}
                              </>
                            )}
                          </div>
                        ) : (
                          <div className={clsx('flex flex-col gap-4', builtin && LENSFUN_UNUSED)}>
                            <Dropdown
                              options={myLensOptions}
                              value=""
                              onChange={handleMyLensSelect}
                              placeholder={t('modals.lensCorrection.chooseSavedLens')}
                            />
                            <Dropdown
                              options={makers.map((m) => ({ label: m, value: m }))}
                              value={adjustments.lensMaker || ''}
                              onChange={handleMakerChange}
                              placeholder={t('modals.lensCorrection.selectManufacturer')}
                            />
                            {adjustments.lensMaker && (
                              <Dropdown
                                options={lenses.map((l) => ({ label: l, value: l }))}
                                value={adjustments.lensModel || ''}
                                onChange={handleModelChange}
                                placeholder={t('modals.lensCorrection.selectLensModel')}
                              />
                            )}
                          </div>
                        )}
                        {builtin && (
                          <p className="text-xs text-text-secondary text-center -mt-2">{agT('lensBuiltinUnused')}</p>
                        )}

                        <div className="flex flex-col gap-3 mt-2">
                          <div
                            className={clsx(
                              'bg-bg-primary p-3 rounded-md border border-surface transition-colors',
                              hasDistortion ? '' : 'opacity-50 grayscale',
                            )}
                          >
                            <div className="flex items-center gap-3">
                              <SquareDashed size={16} className="text-text-secondary shrink-0" />
                              <Switch
                                className="grow"
                                label={t('modals.lensCorrection.distortion')}
                                disabled={!hasDistortion}
                                checked={(adjustments.lensDistortionEnabled ?? true) && hasDistortion}
                                onChange={(v) => setAdjustments((prev) => ({ ...prev, lensDistortionEnabled: v }))}
                              />
                            </div>
                            <AnimatePresence initial={false}>
                              {hasDistortion && (adjustments.lensDistortionEnabled ?? true) && (
                                <motion.div
                                  initial={{ height: 0, opacity: 0, marginTop: 0 }}
                                  animate={{ height: 'auto', opacity: 1, marginTop: 16 }}
                                  exit={{ height: 0, opacity: 0, marginTop: 0 }}
                                  className="px-2 overflow-hidden"
                                >
                                  <Slider
                                    label={t('modals.lensCorrection.amount')}
                                    step={1}
                                    value={adjustments.lensDistortionAmount ?? 100}
                                    min={0}
                                    max={200}
                                    defaultValue={100}
                                    onChange={(e) =>
                                      setAdjustments((prev) => ({
                                        ...prev,
                                        lensDistortionAmount: Number(e.target.value),
                                      }))
                                    }
                                  />
                                </motion.div>
                              )}
                            </AnimatePresence>
                          </div>

                          <div
                            className={clsx(
                              'bg-bg-primary p-3 rounded-md border border-surface transition-colors',
                              hasTca ? '' : 'opacity-50 grayscale',
                            )}
                          >
                            <div className="flex items-center gap-3">
                              <Activity size={16} className="text-text-secondary shrink-0" />
                              <Switch
                                className="grow"
                                label={t('modals.lensCorrection.chromaticAberration')}
                                disabled={!hasTca}
                                checked={(adjustments.lensTcaEnabled ?? true) && hasTca}
                                onChange={(v) => setAdjustments((prev) => ({ ...prev, lensTcaEnabled: v }))}
                              />
                            </div>
                            <AnimatePresence initial={false}>
                              {hasTca && (adjustments.lensTcaEnabled ?? true) && (
                                <motion.div
                                  initial={{ height: 0, opacity: 0, marginTop: 0 }}
                                  animate={{ height: 'auto', opacity: 1, marginTop: 16 }}
                                  exit={{ height: 0, opacity: 0, marginTop: 0 }}
                                  className="px-2 overflow-hidden"
                                >
                                  <Slider
                                    label={t('modals.lensCorrection.amount')}
                                    step={1}
                                    value={adjustments.lensTcaAmount ?? 100}
                                    min={0}
                                    max={200}
                                    defaultValue={100}
                                    onChange={(e) =>
                                      setAdjustments((prev) => ({
                                        ...prev,
                                        lensTcaAmount: Number(e.target.value),
                                      }))
                                    }
                                  />
                                </motion.div>
                              )}
                            </AnimatePresence>
                          </div>

                          <div
                            className={clsx(
                              'bg-bg-primary p-3 rounded-md border border-surface transition-colors',
                              hasVignetting ? '' : 'opacity-50 grayscale',
                            )}
                          >
                            <div className="flex items-center gap-3">
                              <CircleDashed size={16} className="text-text-secondary shrink-0" />
                              <Switch
                                className="grow"
                                label={t('modals.lensCorrection.vignetting')}
                                disabled={!hasVignetting}
                                checked={(adjustments.lensVignetteEnabled ?? true) && hasVignetting}
                                onChange={(v) => setAdjustments((prev) => ({ ...prev, lensVignetteEnabled: v }))}
                              />
                            </div>
                            <AnimatePresence initial={false}>
                              {hasVignetting && (adjustments.lensVignetteEnabled ?? true) && (
                                <motion.div
                                  initial={{ height: 0, opacity: 0, marginTop: 0 }}
                                  animate={{ height: 'auto', opacity: 1, marginTop: 16 }}
                                  exit={{ height: 0, opacity: 0, marginTop: 0 }}
                                  className="px-2 overflow-hidden"
                                >
                                  <Slider
                                    label={t('modals.lensCorrection.amount')}
                                    step={1}
                                    value={adjustments.lensVignetteAmount ?? 100}
                                    min={0}
                                    max={200}
                                    defaultValue={100}
                                    onChange={(e) =>
                                      setAdjustments((prev) => ({
                                        ...prev,
                                        lensVignetteAmount: Number(e.target.value),
                                      }))
                                    }
                                  />
                                </motion.div>
                              )}
                            </AnimatePresence>
                          </div>

                          {/* Argentum: the manual fringe sliders, moved here from Detail. They
                              correct any lens, with or without a profile, so they are not greyed. */}
                          <div className="bg-bg-primary p-3 rounded-md border border-surface" data-ag-fringe>
                            <div className="flex items-center gap-3">
                              <Activity size={16} className="text-text-secondary shrink-0" />
                              <span className="grow text-sm select-none">{agT('cropManualFringe')}</span>
                            </div>
                            <div className="px-2 mt-4">
                              <Slider
                                label={t('adjustments.details.redCyan')}
                                max={100}
                                min={-100}
                                step={1}
                                value={adjustments.chromaticAberrationRedCyan}
                                onChange={(e) =>
                                  setAdjustments((prev) => ({
                                    ...prev,
                                    chromaticAberrationRedCyan: Number(e.target.value),
                                  }))
                                }
                              />
                              <Slider
                                label={t('adjustments.details.blueYellow')}
                                max={100}
                                min={-100}
                                step={1}
                                value={adjustments.chromaticAberrationBlueYellow}
                                onChange={(e) =>
                                  setAdjustments((prev) => ({
                                    ...prev,
                                    chromaticAberrationBlueYellow: Number(e.target.value),
                                  }))
                                }
                              />
                            </div>
                          </div>
                        </div>

                        <Text
                          as="div"
                          variant={TextVariants.small}
                          className="p-3 mt-2 bg-bg-primary rounded-md border border-surface flex items-start gap-3"
                        >
                          <Info size={16} className="shrink-0 mt-0.5" />
                          <div className="leading-tight space-y-1">
                            <Trans
                              i18nKey="modals.lensCorrection.databaseNotice"
                              components={[
                                <a
                                  key="0"
                                  href="https://lensfun.github.io/"
                                  target="_blank"
                                  rel="noreferrer"
                                  className="underline hover:text-primary transition-colors"
                                />,
                                <a
                                  key="1"
                                  href="https://creativecommons.org/licenses/by-sa/3.0/"
                                  target="_blank"
                                  rel="noreferrer"
                                  className="underline hover:text-primary transition-colors"
                                />,
                              ]}
                            />
                          </div>
                        </Text>
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </FoldingPane>
          </>
        ) : (
          <div className="flex items-center justify-center h-full">
            <Text
              variant={TextVariants.heading}
              color={TextColors.secondary}
              weight={TextWeights.normal}
              className="text-center"
            >
              {t('editor.ai.noImageSelected')}
            </Text>
          </div>
        )}
      </div>
    </div>
  );
}
