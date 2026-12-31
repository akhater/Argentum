import { useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import debounce from 'lodash.debounce';
import { toast } from 'react-toastify';
import { useTranslation } from 'react-i18next';
import { useEditorStore } from '../store/useEditorStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useProcessStore } from '../store/useProcessStore';
import { useUIStore } from '../store/useUIStore';
import {
  Adjustments,
  INITIAL_ADJUSTMENTS,
  COPYABLE_ADJUSTMENT_KEYS,
  PasteMode,
  LensAdjustment,
  getActiveTools,
  mergeActiveTools,
  normalizeLoadedAdjustments,
  setToolActive,
} from '../utils/adjustments';
import { calculateAutoCropForRotation, calculateCenteredCrop } from '../utils/cropUtils';
import { Invokes, SelectedImage } from '../components/ui/AppProperties';
import { globalImageCache } from '../utils/ImageLRUCache';
import { asOwnStep, debouncedSetHistory } from '../argentum/historyOnRelease';
import { followSelections } from '../argentum/removals';
import { EDIT_SAVE_AFTER_MS } from '../argentum/editTimings';
import { inSaveOrder, savedFirst } from '../argentum/savesInFlight';
import { builtinKeys } from '../argentum/lensBuiltin';
import { lookOnto, providerLookOff } from '../argentum/looks/providerLook';
import { takeFromPaste } from '../argentum/looks/providerLooksStore';
import { asksOf, withoutOutlines } from '../argentum/selection/foundAgain';
import { findMasksAgain } from '../argentum/selection/findAgain';
import { fileNameOf } from '../argentum/paths';
import { stillOpen } from '../argentum/stillOpen';
import { applyAutoLensToOpenPhoto } from '../argentum/autoLens';
import { screenDpr, transformScaleForZoom } from '../argentum/zoomScale';
import { errorReason } from '../utils/errors';
import { withAnchors } from '../argentum/maskAnchor';

// Argentum: the history step lives with the History rules, where undo flushes it.
export { debouncedSetHistory };

export const debouncedSave = debounce((path: string, adjustmentsToSave: Adjustments) => {
  inSaveOrder([path], () =>
    invoke(Invokes.SaveMetadataAndUpdateThumbnail, { path, adjustments: adjustmentsToSave }),
  ).catch((err) => {
    console.error('Auto-save failed:', err);
    toast.error(`Failed to save changes: ${errorReason(err)}`);
  });
}, EDIT_SAVE_AFTER_MS);

const waitForImageReady = (path: string) =>
  new Promise<boolean>((resolve) => {
    const unsubscribe = useEditorStore.subscribe((state) => {
      if (state.selectedImage?.path !== path) {
        unsubscribe();
        resolve(false);
      } else if (state.selectedImage.isReady) {
        unsubscribe();
        resolve(true);
      }
    });
  });

export const withRotation = (adjustments: Adjustments, image: SelectedImage | null, rotation: number): Adjustments => ({
  ...adjustments,
  rotation,
  crop:
    image?.width && image?.height
      ? calculateAutoCropForRotation(
          image.width,
          image.height,
          adjustments.orientationSteps || 0,
          adjustments.aspectRatio,
          rotation,
          adjustments.crop,
          rotation - (adjustments.rotation || 0),
        )
      : adjustments.crop,
});

export const reloadAdjustmentsForPaths = async (paths: string[]) => {
  const { selectedImage, setEditor, resetHistory } = useEditorStore.getState();
  const { libraryActivePath, setLibrary } = useLibraryStore.getState();
  if (selectedImage && paths.includes(selectedImage.path)) {
    const meta: any = await invoke(Invokes.LoadMetadata, { path: selectedImage.path });
    if (stillOpen(selectedImage.path) && meta.adjustments && !meta.adjustments.is_null) {
      const normalized = normalizeLoadedAdjustments(meta.adjustments);
      setEditor({ adjustments: normalized });
      resetHistory(normalized);
    }
  }
  if (libraryActivePath && paths.includes(libraryActivePath)) {
    const meta: any = await invoke(Invokes.LoadMetadata, { path: libraryActivePath });
    if (meta.adjustments && !meta.adjustments.is_null) {
      setLibrary({ libraryActiveAdjustments: normalizeLoadedAdjustments(meta.adjustments) });
    }
  }
};

/**
 * The photo Copy takes settings from: the one named; else the photo open in the editor; else the
 * grid's active photo, whose settings the Edit tab shows; else the first selected; else the photo
 * last loaded. RapidRAW d14e19da: src/hooks/useEditorActions.ts.
 */
export function copySourcePath(from: {
  named?: string;
  editorOpen: boolean;
  loadedPath?: string;
  libraryActivePath: string | null;
  multiSelectedPaths: readonly string[];
}): string | undefined {
  const editingPath = from.editorOpen ? from.loadedPath : undefined;
  return from.named || editingPath || from.libraryActivePath || from.multiSelectedPaths[0] || from.loadedPath;
}

/** What Show Original renders: the photo before its edits, in the frame the edits gave it. */
const ORIGINAL_PRESERVED_KEYS: Array<keyof Adjustments> = [
  'baselineExposure',
  'crop',
  'rotation',
  'flipHorizontal',
  'flipVertical',
  'orientationSteps',
  'aspectRatio',
  'transformDistortion',
  'transformVertical',
  'transformHorizontal',
  'transformRotate',
  'transformAspect',
  'transformScale',
  'transformXOffset',
  'transformYOffset',
  // RapidRAW ad0b36370: src/hooks/useEditorActions.ts - guided perspective stays, so the frame holds.
  'guidedPerspective',
  'lensDistortionAmount',
  'lensVignetteAmount',
  'lensTcaAmount',
  'lensDistortionParams',
  'lensMaker',
  'lensModel',
  'lensDistortionEnabled',
  'lensTcaEnabled',
  'lensVignetteEnabled',
];

export const getOriginalAdjustments = (adjustments: Adjustments): Adjustments => {
  const original = { ...INITIAL_ADJUSTMENTS };
  ORIGINAL_PRESERVED_KEYS.forEach((key) => {
    (original as any)[key] = adjustments[key];
  });
  return Object.assign(original, builtinKeys(adjustments)); // Argentum: argentum/lensBuiltin.ts
};

export function useEditorActions() {
  const { t } = useTranslation();
  const setEditor = useEditorStore((s) => s.setEditor);

  const setAdjustments = useCallback(
    (value: Partial<Adjustments> | ((prev: Adjustments) => Adjustments), ownStep = false) => {
      const change = () =>
        setEditor((state) => {
          const prev = state.adjustments;
          const changed = typeof value === 'function' ? value(prev) : { ...prev, ...value };
          // Argentum: a mask drawn or changed keeps the geometry it was drawn under (argentum/maskAnchor.ts).
          const image = state.selectedImage;
          const anchored = withAnchors(prev, changed, image ? [image.width, image.height] : null);
          // Argentum: a removal's copy follows its selection in the same step (argentum/removals.ts).
          const newAdjustments = followSelections(prev, anchored);
          if (newAdjustments === prev) return state;
          debouncedSetHistory(newAdjustments);
          return {
            adjustments: newAdjustments,
            ...(state.showOriginal ? { showOriginal: false, previewOverride: null } : {}),
          };
        });
      // RapidRAW caeb9940: src/hooks/useEditorActions.ts - a preset, paste, Auto or Reset is its own step.
      if (ownStep) asOwnStep(change);
      else change();
    },
    [setEditor],
  );

  const handleRotate = useCallback(
    (degrees: number) => {
      const { selectedImage, adjustments } = useEditorStore.getState();
      const increment = degrees > 0 ? 1 : 3;
      const newAspectRatio = adjustments.aspectRatio ? 1 / adjustments.aspectRatio : adjustments.aspectRatio;
      const newOrientationSteps = ((adjustments.orientationSteps || 0) + increment) % 4;
      const newCrop =
        selectedImage?.width && selectedImage?.height
          ? calculateCenteredCrop(selectedImage.width, selectedImage.height, newOrientationSteps, newAspectRatio)
          : null;

      setAdjustments((prev) => ({
        ...prev,
        aspectRatio: newAspectRatio,
        orientationSteps: newOrientationSteps,
        rotation: 0,
        crop: newCrop,
      }));
    },
    [setAdjustments],
  );

  const handleAutoAdjustments = useCallback(async () => {
    const selectedImage = useEditorStore.getState().selectedImage;
    if (!selectedImage?.isReady) return;
    try {
      const autoAdjustments: Adjustments = await invoke(Invokes.CalculateAutoAdjustments);
      if (!stillOpen(selectedImage.path)) return;
      setAdjustments(
        (prev: Adjustments) => ({
          ...prev,
          ...autoAdjustments,
          activeTools: mergeActiveTools(prev, autoAdjustments),
        }),
        true,
      );
    } catch (err) {
      toast.error(`Failed to apply auto adjustments: ${errorReason(err)}`);
    }
  }, [setAdjustments]);

  const handleAutoStraighten = useCallback(async () => {
    const { selectedImage, isAutoStraightening } = useEditorStore.getState();
    if (!selectedImage || isAutoStraightening) return;
    setEditor({ isAutoStraightening: true });
    try {
      if (!selectedImage.isReady && !(await waitForImageReady(selectedImage.path))) return;
      const rotation: number | null = await invoke(Invokes.CalculateAutoStraighten, {
        jsAdjustments: useEditorStore.getState().adjustments,
      });
      const loadedImage = useEditorStore.getState().selectedImage;
      if (loadedImage?.path !== selectedImage.path) return;
      if (rotation === null) {
        toast.info(t('editor.crop.autoStraightenNoLines'));
        return;
      }
      setEditor({ liveRotation: null, isStraightenActive: false });
      setAdjustments((prev: Adjustments) => withRotation(prev, loadedImage, rotation));
    } catch (err) {
      toast.error(t('editor.crop.autoStraightenFailed', { error: errorReason(err) }));
    } finally {
      setEditor({ isAutoStraightening: false });
    }
  }, [setAdjustments, setEditor, t]);

  const toggleShowOriginal = useCallback(() => {
    setEditor((state) => {
      const isShowing = !state.showOriginal;

      if (isShowing) {
        return { showOriginal: true, previewOverride: getOriginalAdjustments(state.adjustments) };
      } else {
        return { showOriginal: false, previewOverride: null };
      }
    });
  }, [setEditor]);

  const handleLutSelect = useCallback(
    async (path: string, isBuiltIn: boolean = false) => {
      const openPath = useEditorStore.getState().selectedImage?.path;
      try {
        const result: { size: number } = await invoke('load_and_parse_lut', { path });
        if (!stillOpen(openPath)) return;
        const name = fileNameOf(path) || 'LUT';
        setAdjustments((prev: Adjustments) => ({
          ...prev,
          ...providerLookOff(prev),
          lutPath: path,
          lutName: name,
          lutSize: result.size,
          lutIntensity: 100,
          lutIsSceneReferred: isBuiltIn,
          activeTools: setToolActive(getActiveTools(prev), 'lut', true),
        }));
      } catch (err) {
        toast.error(`Failed to load LUT: ${errorReason(err)}`);
      }
    },
    [setAdjustments],
  );

  const setLutPreviewOverride = useCallback(
    (path: string | null, isBuiltIn: boolean = false) => {
      setEditor((state) => {
        if (!path) return { previewOverride: null };
        const name = fileNameOf(path) || 'LUT';
        return {
          previewOverride: {
            ...state.adjustments,
            ...providerLookOff(state.adjustments),
            lutPath: path,
            lutName: name,
            lutIntensity: state.adjustments.lutIntensity,
            lutIsSceneReferred: isBuiltIn,
          },
        };
      });
    },
    [setEditor],
  );

  const handleResetAdjustments = useCallback(
    (paths?: string[]) => {
      const { multiSelectedPaths, libraryActivePath, setLibrary } = useLibraryStore.getState();
      const { selectedImage, resetHistory } = useEditorStore.getState();
      const pathsToReset = paths || multiSelectedPaths;
      if (pathsToReset.length === 0) return;

      pathsToReset.forEach((p) => globalImageCache.delete(p));
      debouncedSetHistory.cancel();

      inSaveOrder(pathsToReset, () => invoke(Invokes.ResetAdjustmentsForPaths, { paths: pathsToReset }))
        .then(() => {
          if (libraryActivePath && pathsToReset.includes(libraryActivePath))
            setLibrary({ libraryActiveAdjustments: { ...INITIAL_ADJUSTMENTS } });
          if (selectedImage && pathsToReset.includes(selectedImage.path) && stillOpen(selectedImage.path)) {
            const resetData = { ...INITIAL_ADJUSTMENTS, aiPatches: [] };
            resetHistory(resetData);
            setEditor({ adjustments: resetData });
          }
        })
        .catch((err) => toast.error(`Failed to reset adjustments: ${errorReason(err)}`));
    },
    [setEditor],
  );

  const handleAutoLensCorrection = useCallback(
    (paths?: string[]) => {
      const { multiSelectedPaths } = useLibraryStore.getState();
      const { selectedImage } = useEditorStore.getState();

      const pathsToUpdate =
        paths && paths.length > 0
          ? paths
          : multiSelectedPaths.length > 0
            ? multiSelectedPaths
            : selectedImage
              ? [selectedImage.path]
              : [];

      // RapidRAW 0570602f: the photo open in the editor is corrected through the editor, as an undoable
      // step that keeps its last change; the others in the background, as before.
      const editing = useUIStore.getState().activeView === 'editor' ? selectedImage : null;
      const batchPaths = pathsToUpdate.filter((path) => path !== editing?.path);
      if (editing && batchPaths.length < pathsToUpdate.length) {
        void applyAutoLensToOpenPhoto(editing, (update) => setAdjustments(update, true));
      }
      if (batchPaths.length === 0) return;

      batchPaths.forEach((p) => globalImageCache.delete(p));

      savedFirst(batchPaths)
        .then(() => invoke('apply_auto_lens_correction_to_paths', { paths: batchPaths }))
        .then(() => reloadAdjustmentsForPaths(batchPaths))
        .catch((err) => toast.error(`Failed to apply auto lens correction: ${errorReason(err)}`));
    },
    [setAdjustments],
  );

  const handleAutoStraightenPaths = useCallback(
    (paths: string[]) => {
      const { selectedImage } = useEditorStore.getState();
      const editingPath = useUIStore.getState().activeView === 'editor' ? selectedImage?.path : undefined;
      const batchPaths = paths.filter((path) => path !== editingPath);
      if (batchPaths.length < paths.length) {
        handleAutoStraighten();
      }
      if (batchPaths.length === 0) return;
      batchPaths.forEach((p) => globalImageCache.delete(p));
      savedFirst(batchPaths)
        .then(() => invoke(Invokes.ApplyAutoStraightenToPaths, { paths: batchPaths }))
        .then(() => reloadAdjustmentsForPaths(batchPaths))
        .catch((err) => toast.error(t('editor.crop.autoStraightenFailed', { error: errorReason(err) })));
    },
    [handleAutoStraighten, t],
  );

  const handleCopyAdjustments = useCallback(async (pathOrEvent?: string | any) => {
    const pathOverride = typeof pathOrEvent === 'string' ? pathOrEvent : undefined;
    const { selectedImage, adjustments } = useEditorStore.getState();
    const { libraryActivePath, multiSelectedPaths } = useLibraryStore.getState();
    let sourceAdjustments: any = null;

    const pathToCopyFrom = copySourcePath({
      named: pathOverride,
      editorOpen: useUIStore.getState().activeView === 'editor',
      loadedPath: selectedImage?.path,
      libraryActivePath,
      multiSelectedPaths,
    });

    if (selectedImage && pathToCopyFrom === selectedImage.path) {
      sourceAdjustments = adjustments;
    } else if (pathToCopyFrom) {
      try {
        await savedFirst([pathToCopyFrom]);
        const meta: any = await invoke(Invokes.LoadMetadata, { path: pathToCopyFrom });
        if (meta?.adjustments && !meta.adjustments.is_null) {
          sourceAdjustments = normalizeLoadedAdjustments(meta.adjustments);
        } else {
          sourceAdjustments = INITIAL_ADJUSTMENTS;
        }
      } catch (err) {
        toast.error(`Failed to load metadata for copying: ${errorReason(err)}`);
        return;
      }
    }

    if (!sourceAdjustments) return;

    const adjustmentsToCopy: any = {};

    for (const key of COPYABLE_ADJUSTMENT_KEYS) {
      if (Object.prototype.hasOwnProperty.call(sourceAdjustments, key)) {
        adjustmentsToCopy[key] = structuredClone(sourceAdjustments[key]);
      }
    }
    useEditorStore.getState().setEditor({ copiedAdjustments: adjustmentsToCopy });
    useProcessStore.getState().setProcess({ isCopied: true });
  }, []);

  const handlePasteAdjustments = useCallback(
    (paths?: string[]) => {
      const { copiedAdjustments, selectedImage, adjustments } = useEditorStore.getState();
      const { multiSelectedPaths } = useLibraryStore.getState();
      const { appSettings } = useSettingsStore.getState();
      const { setProcess } = useProcessStore.getState();

      if (!copiedAdjustments || !appSettings) return;

      const { mode, includedAdjustments } = appSettings.copyPasteSettings;
      const adjustmentsToApply: Partial<Adjustments> = {};

      for (const key of includedAdjustments) {
        if (Object.prototype.hasOwnProperty.call(copiedAdjustments, key)) {
          const value = copiedAdjustments[key as keyof Adjustments];
          if (mode === PasteMode.Merge) {
            const defaultValue = INITIAL_ADJUSTMENTS[key as keyof Adjustments];
            if (JSON.stringify(value) !== JSON.stringify(defaultValue))
              adjustmentsToApply[key as keyof Adjustments] = value;
          } else {
            adjustmentsToApply[key as keyof Adjustments] = value;
          }
        }
      }

      if (includedAdjustments.includes(LensAdjustment.LensMaker)) {
        if (!adjustmentsToApply.lensMaker) {
          adjustmentsToApply.lensDistortionParams = null;
        }
      }

      if (Object.keys(adjustmentsToApply).length === 0) {
        setProcess({ isPasted: true });
        return;
      }

      const pathsToUpdate =
        paths || (multiSelectedPaths.length > 0 ? multiSelectedPaths : selectedImage ? [selectedImage.path] : []);
      if (pathsToUpdate.length === 0) return;

      pathsToUpdate.forEach((p) => globalImageCache.delete(p));

      // Argentum: AI masks are found again on each photo (argentum/selection/findAgain.ts).
      const asks = asksOf(adjustmentsToApply.masks);
      const pasted = withoutOutlines(takeFromPaste(pathsToUpdate, adjustmentsToApply), asks);

      if (selectedImage && pathsToUpdate.includes(selectedImage.path)) {
        setAdjustments({ ...adjustments, ...lookOnto(adjustments, pasted) }, true);
      }

      inSaveOrder(pathsToUpdate, () =>
        invoke(Invokes.ApplyAdjustmentsToPaths, { paths: pathsToUpdate, adjustments: pasted }),
      )
        .then(() => {
          void findMasksAgain(pathsToUpdate, asks, setAdjustments);
          if (selectedImage && pathsToUpdate.includes(selectedImage.path)) {
            invoke('load_metadata', { path: selectedImage.path })
              .then((meta: any) => {
                if (meta.adjustments && stillOpen(selectedImage.path)) {
                  setAdjustments((prev: any) => ({
                    ...prev,
                    lensMaker: meta.adjustments.lensMaker,
                    lensModel: meta.adjustments.lensModel,
                    lensDistortionParams: meta.adjustments.lensDistortionParams,
                  }));
                }
              })
              .catch((err) => console.error('Failed to reload the pasted lens fields:', err));
          }
        })
        .catch((err) => toast.error(`Failed to paste adjustments: ${errorReason(err)}`));

      setProcess({ isPasted: true });
    },
    [setAdjustments],
  );

  // Argentum: the percent is of the photo as shown (the crop), argentum/zoomScale.ts.
  const handleZoomChange = useCallback((zoomValue: number, fitToWindow: boolean = false) => {
    const editor = useEditorStore.getState();
    const zoom = transformScaleForZoom(fitToWindow ? 'fit' : zoomValue, editor, screenDpr());
    editor.setEditor({ zoom });
  }, []);

  return {
    setAdjustments,
    handleRotate,
    handleAutoAdjustments,
    handleAutoStraighten,
    handleAutoStraightenPaths,
    handleLutSelect,
    setLutPreviewOverride,
    handleResetAdjustments,
    handleAutoLensCorrection,
    handleCopyAdjustments,
    handlePasteAdjustments,
    handleZoomChange,
    toggleShowOriginal,
  };
}
