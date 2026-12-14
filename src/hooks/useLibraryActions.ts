import { useCallback } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { inSaveOrder } from '../argentum/savesInFlight';
import { toast } from 'react-toastify';
import { useLibraryStore } from '../store/useLibraryStore';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { Invokes, ImageFile, ImageFlag, LibraryViewMode } from '../components/ui/AppProperties';
import { globalImageCache } from '../utils/ImageLRUCache';
import { useSettingsStore } from '../store/useSettingsStore';
import { computeSortedLibrary } from './useSortedLibrary';
import { expandGroupedPaths } from '../utils/imageGrouping';
import { getImageFlag } from '../utils/imageFlags';
import { showFilterExitToast, snapshotMetadata } from '../argentum/filterExitUndo';
import { nearestThatStays } from '../argentum/nearestPhoto';
import { physicalPathOf } from '../argentum/paths';
import { errorReason } from '../utils/errors';
import type { BatchOutcome } from '../argentum/ag.generated';

const resolveTargetPaths = (paths?: string[]) => {
  const { multiSelectedPaths, imageList } = useLibraryStore.getState();
  const { selectedImage } = useEditorStore.getState();

  const selectedPaths =
    paths || (multiSelectedPaths.length > 0 ? multiSelectedPaths : selectedImage ? [selectedImage.path] : []);

  const groupingMode = useSettingsStore.getState().appSettings?.grouping ?? 'off';
  return { selectedPaths, expandedPaths: expandGroupedPaths(imageList, selectedPaths, groupingMode) };
};

const withFlag = (imageList: ImageFile[], paths: string[], flag: ImageFlag | null, onlyFrom?: ImageFlag) => {
  const pathSet = new Set(paths);
  return imageList.map((image) =>
    pathSet.has(image.path) && image.flag !== flag && (!onlyFrom || image.flag === onlyFrom)
      ? { ...image, flag }
      : image,
  );
};

export const clearLibrarySelection = () => {
  useLibraryStore.getState().setLibrary({
    multiSelectedPaths: [],
    libraryActivePath: null,
    selectionAnchorPath: null,
  });

  useEditorStore.getState().setEditor({
    selectedImage: null,
    finalPreviewUrl: null,
    uncroppedAdjustedPreviewUrl: null,
    histogram: null,
    waveform: null,
    activeMaskId: null,
    activeMaskContainerId: null,
    activeAiPatchContainerId: null,
    activeAiSubMaskId: null,
    isWbPickerActive: false,
    isRelightPickerActive: false,
    activeRelightLightId: null,
    activeCenterMarker: null,
  });
};

/** The photo on show: the one open in the editor, or the one active in the grid. */
export const activePhotoPath = (): string | null =>
  useUIStore.getState().activeView === 'editor'
    ? (useEditorStore.getState().selectedImage?.path ?? null)
    : useLibraryStore.getState().libraryActivePath;

// RapidRAW 4eb6b2da: src/hooks/useLibraryActions.ts (undoable: a pop-up offers Undo when the change hides photos)
const applyWithAutoAdvance = (changedPaths: string[], undoable: boolean, applyChange: () => void) => {
  const { activeView } = useUIStore.getState();
  const activePath = activePhotoPath();

  if (!activePath || !changedPaths.includes(activePath)) {
    applyChange();
    return;
  }

  // RapidRAW 4eb6b2da: src/hooks/useLibraryActions.ts
  const snapshot = undoable ? snapshotMetadata(changedPaths) : null;
  const { multiSelectedPaths } = useLibraryStore.getState();
  const before = computeSortedLibrary(useLibraryStore.getState(), useSettingsStore.getState());
  applyChange();
  const after = computeSortedLibrary(useLibraryStore.getState(), useSettingsStore.getState());

  const visible = new Set(after.map((img) => img.path));
  const activeIndex = before.findIndex((img) => img.path === activePath);
  if (activeIndex === -1 || visible.has(activePath)) return;

  // RapidRAW 4eb6b2da: src/hooks/useLibraryActions.ts
  if (snapshot) {
    const changed = new Set(changedPaths);
    const hiddenCount = before.filter((img) => changed.has(img.path) && !visible.has(img.path)).length;
    showFilterExitToast(activePath, hiddenCount, snapshot, multiSelectedPaths);
  }

  const next = nearestThatStays(
    before.map((img) => img.path),
    activePath,
    (path) => visible.has(path),
  );

  if (next) {
    useLibraryStore
      .getState()
      .setLibrary({ libraryActivePath: next, multiSelectedPaths: [next], selectionAnchorPath: next });
    useUIStore.getState().imageSelectHandler?.(next, activeView === 'editor');
  } else if (activeView === 'library') {
    clearLibrarySelection();
  }
};

export function useLibraryActions(handleImageSelect?: (path: string, openInEditor?: boolean) => void) {
  const handleRate = useCallback((newRating: number, paths?: string[]) => {
    const { imageRatings, imageList, setLibrary } = useLibraryStore.getState();

    const { selectedPaths, expandedPaths: pathsToRate } = resolveTargetPaths(paths);
    if (selectedPaths.length === 0) return;

    const isRejected = getImageFlag(imageList, selectedPaths[0]) === ImageFlag.Reject;
    const currentRating = imageRatings[selectedPaths[0]] || 0;
    const finalRating = newRating === currentRating && !isRejected ? 0 : newRating;

    applyWithAutoAdvance(pathsToRate, true, () =>
      setLibrary((state) => {
        const newRatings = { ...state.imageRatings };
        pathsToRate.forEach((p) => {
          newRatings[p] = finalRating;
        });
        if (finalRating > 0) {
          return {
            imageRatings: newRatings,
            imageList: withFlag(state.imageList, pathsToRate, null, ImageFlag.Reject),
          };
        }
        return { imageRatings: newRatings };
      }),
    );

    inSaveOrder(pathsToRate, () =>
      invoke(Invokes.SetRatingForPaths, { paths: pathsToRate, rating: finalRating }),
    ).catch((err) => {
      console.error(err);
      toast.error(`Failed to apply rating: ${errorReason(err)}`);
    });
  }, []);

  const handleSetFlag = useCallback((flag: ImageFlag | null, paths?: string[]) => {
    const { expandedPaths } = resolveTargetPaths(paths);
    if (expandedPaths.length === 0) return;

    applyWithAutoAdvance(expandedPaths, true, () =>
      useLibraryStore.getState().setLibrary((state) => ({
        imageList: withFlag(state.imageList, expandedPaths, flag),
      })),
    );

    inSaveOrder(expandedPaths, () => invoke(Invokes.SetFlagForPaths, { paths: expandedPaths, flag })).catch((err) => {
      console.error(err);
      toast.error(`Failed to update flag: ${errorReason(err)}`);
    });
  }, []);

  const handleToggleFlag = useCallback(
    (flag: ImageFlag, paths?: string[]) => {
      const { selectedPaths } = resolveTargetPaths(paths);
      if (selectedPaths.length === 0) return;

      const { imageList } = useLibraryStore.getState();
      const hasFlag = getImageFlag(imageList, selectedPaths[0]) === flag;
      handleSetFlag(hasFlag ? null : flag, selectedPaths);
    },
    [handleSetFlag],
  );

  const handleSetColorLabel = useCallback(async (color: string | null, paths?: string[]) => {
    const { libraryActivePath, imageList, setLibrary } = useLibraryStore.getState();
    const { selectedImage } = useEditorStore.getState();

    const { selectedPaths, expandedPaths: pathsToUpdate } = resolveTargetPaths(paths);
    if (selectedPaths.length === 0) return;

    const primaryPath = selectedImage?.path || libraryActivePath;
    const primaryImage = imageList.find((img: ImageFile) => img.path === primaryPath);
    let currentColor = null;
    if (primaryImage && primaryImage.tags) {
      const colorTag = primaryImage.tags.find((tag: string) => tag.startsWith('color:'));
      if (colorTag) currentColor = colorTag.substring(6);
    }
    const finalColor = color !== null && color === currentColor ? null : color;

    try {
      await inSaveOrder(pathsToUpdate, () =>
        invoke(Invokes.SetColorLabelForPaths, { paths: pathsToUpdate, color: finalColor }),
      );
      applyWithAutoAdvance(pathsToUpdate, true, () =>
        setLibrary((state) => ({
          imageList: state.imageList.map((image: ImageFile) => {
            if (pathsToUpdate.includes(image.path)) {
              const otherTags = (image.tags || []).filter((tag: string) => !tag.startsWith('color:'));
              const newTags = finalColor ? [...otherTags, `color:${finalColor}`] : otherTags;
              return { ...image, tags: newTags };
            }
            return image;
          }),
        })),
      );
    } catch (err) {
      toast.error(`Failed to set color label: ${errorReason(err)}`);
    }
  }, []);

  const handleTagsChanged = useCallback((changedPaths: string[], newTags: { tag: string; isUser: boolean }[]) => {
    const { imageList } = useLibraryStore.getState();
    const groupingMode = useSettingsStore.getState().appSettings?.grouping ?? 'off';
    const pathsToUpdate = expandGroupedPaths(imageList, changedPaths, groupingMode);

    applyWithAutoAdvance(pathsToUpdate, false, () =>
      useLibraryStore.getState().setLibrary((state) => ({
        imageList: state.imageList.map((image) => {
          if (pathsToUpdate.includes(image.path)) {
            const colorTags = (image.tags || []).filter((t) => t.startsWith('color:'));
            const prefixedNewTags = newTags.map((t) => (t.isUser ? `user:${t.tag}` : t.tag));
            const finalTags = [...colorTags, ...prefixedNewTags].sort();
            return { ...image, tags: finalTags.length > 0 ? finalTags : null };
          }
          return image;
        }),
      })),
    );
  }, []);

  const handleUpdateExif = useCallback(async (paths: Array<string> | undefined, updates: Record<string, string>) => {
    const { multiSelectedPaths, imageList, setLibrary } = useLibraryStore.getState();
    const { selectedImage, setEditor } = useEditorStore.getState();

    const pathsToUpdate =
      paths && paths.length > 0
        ? paths
        : multiSelectedPaths.length > 0
          ? multiSelectedPaths
          : selectedImage
            ? [selectedImage.path]
            : [];
    if (pathsToUpdate.length === 0) return;

    const physicalPathsSet = new Set(pathsToUpdate.map((p) => physicalPathOf(p)));
    const physicalPathsArray = Array.from(physicalPathsSet);

    try {
      const outcomes = await invoke<BatchOutcome[]>(Invokes.UpdateExifFields, { paths: physicalPathsArray, updates });
      const failed = outcomes.filter((o) => o.error !== null);
      if (failed.length > 0) {
        const name = (path: string) => path.split(/[\\/]/).pop() ?? path;
        toast.error(
          `Metadata was not saved for ${failed.length} of ${outcomes.length} photos: ${failed
            .map((o) => `${name(o.path)} (${o.error})`)
            .join('; ')}`,
        );
      }
      // What the screens show changes only for the photos that were saved.
      const savedPaths = new Set(outcomes.filter((o) => o.error === null).map((o) => o.path));

      setEditor((state) => {
        if (!state.selectedImage || !savedPaths.has(physicalPathOf(state.selectedImage.path))) return state;
        return { selectedImage: { ...state.selectedImage, exif: { ...(state.selectedImage.exif || {}), ...updates } } };
      });

      setLibrary((state) => ({
        imageList: state.imageList.map((img) => {
          if (savedPaths.has(physicalPathOf(img.path))) {
            return { ...img, exif: { ...(img.exif || {}), ...updates } };
          }
          return img;
        }),
      }));

      pathsToUpdate.forEach((p) => {
        const cached = globalImageCache.get(p);
        if (cached && cached.selectedImage && savedPaths.has(physicalPathOf(p))) {
          globalImageCache.set(p, {
            ...cached,
            selectedImage: { ...cached.selectedImage, exif: { ...(cached.selectedImage.exif || {}), ...updates } },
          });
        }
      });
    } catch (err) {
      toast.error(`Failed to update metadata: ${errorReason(err)}`);
    }
  }, []);

  const handleClearSelection = useCallback(() => {
    const activeView = useUIStore.getState().activeView;
    const { selectedImage } = useEditorStore.getState();

    if (activeView === 'editor' && selectedImage) {
      useLibraryStore.getState().setLibrary({
        multiSelectedPaths: [selectedImage.path],
        libraryActivePath: selectedImage.path,
        selectionAnchorPath: selectedImage.path,
      });
    } else {
      clearLibrarySelection();
    }
  }, []);

  const handleMultiSelectClick = useCallback(
    (
      path: string,
      event: any,
      options: {
        onSimpleClick(p: string, isAlreadySelected: boolean): void;
        updateLibraryActivePath: boolean;
        shiftAnchor: string | null;
        visibleImagePaths?: string[];
      },
    ) => {
      const libraryState = useLibraryStore.getState();
      const { multiSelectedPaths, setLibrary } = libraryState;
      const { ctrlKey, metaKey, shiftKey } = event;
      const isCtrlPressed = ctrlKey || metaKey;
      const { shiftAnchor, onSimpleClick, updateLibraryActivePath } = options;

      const isAlreadySelected = multiSelectedPaths.includes(path);

      if (shiftKey && shiftAnchor) {
        const settings = useSettingsStore.getState();
        // Recursive ranges follow the rendered folder order and omit collapsed sections.
        const visibleRangePaths =
          settings.appSettings?.libraryViewMode === LibraryViewMode.Recursive ? options.visibleImagePaths : undefined;
        const rangePaths = visibleRangePaths ?? computeSortedLibrary(libraryState, settings).map((image) => image.path);
        const anchorIndex = rangePaths.indexOf(shiftAnchor);
        const currentIndex = rangePaths.indexOf(path);

        if (currentIndex !== -1 && (anchorIndex !== -1 || visibleRangePaths !== undefined)) {
          // A hidden anchor becomes a one-item range, resetting the anchor to this click.
          const start = anchorIndex === -1 ? currentIndex : Math.min(anchorIndex, currentIndex);
          const end = anchorIndex === -1 ? currentIndex : Math.max(anchorIndex, currentIndex);
          const range = rangePaths.slice(start, end + 1);
          const baseSelection = isCtrlPressed ? multiSelectedPaths : [];
          const newSelection = Array.from(new Set([...baseSelection, ...range]));

          setLibrary({ multiSelectedPaths: newSelection, selectionAnchorPath: path });
          if (updateLibraryActivePath) setLibrary({ libraryActivePath: path });
        }
      } else if (isCtrlPressed) {
        const newSelection = new Set(multiSelectedPaths);
        if (newSelection.has(path)) newSelection.delete(path);
        else newSelection.add(path);

        const newSelectionArray = Array.from(newSelection);
        setLibrary({ multiSelectedPaths: newSelectionArray, selectionAnchorPath: path });

        if (updateLibraryActivePath) {
          if (newSelectionArray.includes(path)) setLibrary({ libraryActivePath: path });
          else if (newSelectionArray.length > 0)
            setLibrary({ libraryActivePath: newSelectionArray[newSelectionArray.length - 1] });
          else setLibrary({ libraryActivePath: null });
        }
      } else {
        onSimpleClick(path, isAlreadySelected);
      }
    },
    [],
  );

  const handleLibraryImageSingleClick = useCallback(
    (path: string, event: any, visibleImagePaths?: string[]) => {
      const { selectionAnchorPath, libraryActivePath, setLibrary } = useLibraryStore.getState();
      handleMultiSelectClick(path, event, {
        shiftAnchor: selectionAnchorPath ?? libraryActivePath,
        updateLibraryActivePath: true,
        visibleImagePaths,
        onSimpleClick: (p: string, isAlreadySelected: boolean) => {
          if (isAlreadySelected) {
            setLibrary({ libraryActivePath: p, selectionAnchorPath: p });
          } else {
            setLibrary({ multiSelectedPaths: [p], libraryActivePath: p, selectionAnchorPath: p });
          }
          if (handleImageSelect) {
            handleImageSelect(p, false);
          }
        },
      });
    },
    [handleMultiSelectClick, handleImageSelect],
  );

  const handleImageClick = useCallback(
    (path: string, event: any, visibleImagePaths?: string[]) => {
      const { selectionAnchorPath, libraryActivePath, setLibrary } = useLibraryStore.getState();
      const { selectedImage } = useEditorStore.getState();
      const inEditor = !!selectedImage;

      handleMultiSelectClick(path, event, {
        shiftAnchor: selectionAnchorPath ?? (inEditor ? selectedImage.path : libraryActivePath),
        updateLibraryActivePath: !inEditor,
        visibleImagePaths,
        onSimpleClick: (p: string, isAlreadySelected: boolean) => {
          if (!isAlreadySelected) {
            setLibrary({ multiSelectedPaths: [p] });
          }
          if (handleImageSelect) handleImageSelect(p);
          setLibrary({ selectionAnchorPath: p });
        },
      });
    },
    [handleMultiSelectClick, handleImageSelect],
  );

  const refreshAllFolderTrees = useCallback(async () => {
    const { rootPaths, expandedFolders, setLibrary } = useLibraryStore.getState();
    const { appSettings } = useSettingsStore.getState();

    const showImageCounts = appSettings?.enableFolderImageCounts ?? false;
    const pinnedFolders = appSettings?.pinnedFolders || [];
    const expandedArray = Array.from(expandedFolders);

    try {
      const updates: any = {};

      if (rootPaths && rootPaths.length > 0) {
        const treesData = await invoke(Invokes.GetPinnedFolderTrees, {
          paths: rootPaths,
          expandedFolders: expandedArray,
          showImageCounts,
        });
        updates.folderTrees = treesData;
      } else {
        updates.folderTrees = [];
      }

      if (pinnedFolders && pinnedFolders.length > 0) {
        const pinnedTreesData = await invoke(Invokes.GetPinnedFolderTrees, {
          paths: pinnedFolders,
          expandedFolders: expandedArray,
          showImageCounts,
        });
        updates.pinnedFolderTrees = pinnedTreesData;
      } else {
        updates.pinnedFolderTrees = [];
      }

      if (Object.keys(updates).length > 0) {
        setLibrary(updates);
      }
    } catch (err) {
      console.error('Failed to refresh folder trees:', err);
    }
  }, []);

  const handleTogglePinFolder = useCallback(async (path: string) => {
    const { appSettings, handleSettingsChange } = useSettingsStore.getState();
    const { expandedFolders, setLibrary } = useLibraryStore.getState();
    if (!appSettings) return;

    const currentPins = appSettings.pinnedFolders || [];
    const isPinned = currentPins.includes(path);
    const newPins = isPinned
      ? currentPins.filter((p: string) => p !== path)
      : [...currentPins, path].sort((a, b) => a.localeCompare(b));

    handleSettingsChange({ ...appSettings, pinnedFolders: newPins });

    try {
      const trees = await invoke(Invokes.GetPinnedFolderTrees, {
        paths: newPins,
        expandedFolders: Array.from(expandedFolders),
        showImageCounts: appSettings.enableFolderImageCounts ?? false,
      });
      setLibrary({ pinnedFolderTrees: trees });
    } catch (err) {
      toast.error(`Failed to refresh pinned folders: ${errorReason(err)}`);
    }
  }, []);

  return {
    handleRate,
    handleSetFlag,
    handleToggleFlag,
    handleSetColorLabel,
    handleTagsChanged,
    handleUpdateExif,
    handleClearSelection,
    handleLibraryImageSingleClick,
    handleImageClick,
    refreshAllFolderTrees,
    handleTogglePinFolder,
  };
}
