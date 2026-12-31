import { useCallback, useEffect, useRef } from 'react';
import { toast } from 'react-toastify';
import { ImageFile, ImageFlag, Panel, ExifOverlay } from '../components/ui/AppProperties';
import { comboCandidates, keyMap } from '../utils/keyboardUtils';
import { cancelCanvasTool, useEditorStore } from '../store/useEditorStore';
import { useLibraryStore } from '../store/useLibraryStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { useProcessStore } from '../store/useProcessStore';
import { useEditorActions } from './useEditorActions';
import { canUndo } from '../argentum/historyOnRelease';
import { deleteSelectedContainer } from '../argentum/deleteSelected';
import { useLibraryActions } from './useLibraryActions';
import { rowNeighbour } from '../argentum/modern/gridRows';
import { physicalPathOf } from '../argentum/paths';
import { selectInGrid } from '../argentum/photoStep';
import { useFocusPoints } from '../argentum/focusSwitch';
import { ignoreKeyRepeat } from '../argentum/keyRepeat';
import { deleteRemovesMask, enterAppliesCrop, keyFinishesCrop, keyIsTyped } from '../argentum/keyOwner';
import { applyCrop } from '../argentum/cropFinish';
import { cancelCrop } from '../argentum/cropCancel';
import { useMaskOverlay } from '../argentum/maskOverlay';
import {
  fitZoomPercent,
  screenDpr,
  zoomAfterShortcut,
  zoomPercentNow,
  type ZoomShortcut,
  type ZoomView,
} from '../argentum/zoomScale';
import { errorReason } from '../utils/errors';
import { dialogHasKeys } from '../argentum/modalGate';
import { editPageAction } from '../argentum/editPages';
import { openGroup } from '../argentum/modern/localGroups';

/** A shortcut that runs nothing of its own: its work is done before the list is read. */
const NO_COMMAND = { shouldFire: () => false, execute: () => {} };

interface KeyboardShortcutsProps {
  sortedImageList: Array<ImageFile>;
  handleBackToLibrary(): void;
  handleDeleteSelected(): void;
  handleDeleteRejected(): void;
  handleGoHome(): void;
  handleImageSelect(path: string, openInEditor?: boolean): void;
  handlePasteFiles(str: string): void;
  handleZoomChange(zoomValue: number, fitToWindow?: boolean): void;
  stepPhoto(step: 1 | -1): void;
}

export const useKeyboardShortcuts = ({
  sortedImageList,
  handleBackToLibrary,
  handleDeleteSelected,
  handleDeleteRejected,
  handleGoHome,
  handleImageSelect,
  handlePasteFiles,
  handleZoomChange,
  stepPhoto,
}: KeyboardShortcutsProps) => {
  const {
    handleRotate,
    handleAutoStraighten,
    handleCopyAdjustments,
    handlePasteAdjustments,
    toggleShowOriginal,
    setAdjustments,
  } = useEditorActions();
  const { handleRate, handleSetFlag, handleToggleFlag, handleSetColorLabel } = useLibraryActions();

  const sortedListRef = useRef(sortedImageList);
  useEffect(() => {
    sortedListRef.current = sortedImageList;
  }, [sortedImageList]);

  const handleCopyImagePaths = useCallback(async (paths: Array<string>) => {
    const physicalPaths = [...new Set(paths.map((path) => physicalPathOf(path)))];
    if (physicalPaths.length === 0) {
      return;
    }
    try {
      await navigator.clipboard.writeText(physicalPaths.join('\n'));
    } catch (err) {
      console.error('Failed to copy image path to clipboard', err);
      toast.error(`Failed to copy path: ${errorReason(err)}`);
    }
  }, []);

  useEffect(() => {
    const getStoreState = () => ({
      editor: useEditorStore.getState(),
      library: useLibraryStore.getState(),
      ui: useUIStore.getState(),
      settings: useSettingsStore.getState(),
      process: useProcessStore.getState(),
    });
    type ShortcutState = ReturnType<typeof getStoreState>;

    const { appSettings, osPlatform } = useSettingsStore.getState();
    // Without Slider Keys' letters, which are read first of all, and only while the mode is on (argentum/sliderKeysInput.ts):
    // in this map they would take E, D, B... from the commands that have them.
    const comboMap = keyMap(appSettings?.keybinds, osPlatform);

    const getImagePathsForCopy = (s: any): Array<string> => {
      if (s.editor.selectedImage) {
        return [s.editor.selectedImage.path];
      }
      const { libraryActivePath, multiSelectedPaths } = s.library;
      if (multiSelectedPaths.length > 0) {
        const listOrder = new Map(sortedListRef.current.map((image: ImageFile, index: number) => [image.path, index]));
        return [...multiSelectedPaths].sort(
          (a: string, b: string) =>
            (listOrder.get(a) ?? Number.MAX_SAFE_INTEGER) - (listOrder.get(b) ?? Number.MAX_SAFE_INTEGER),
        );
      }
      return libraryActivePath ? [libraryActivePath] : [];
    };

    const stepInEditor = (e: KeyboardEvent, step: 1 | -1) => {
      e.preventDefault();
      stepPhoto(step);
    };

    // Argentum: percents of the photo as shown (the crop), argentum/zoomScale.ts.
    const zoomByShortcut = (e: KeyboardEvent, s: { editor: ZoomView }, shortcut: ZoomShortcut) => {
      e.preventDefault();
      const dpr = screenDpr();
      const target = zoomAfterShortcut(shortcut, zoomPercentNow(s.editor, dpr), fitZoomPercent(s.editor, dpr));
      if (target === 'fit') handleZoomChange(0, true);
      else handleZoomChange(target);
    };

    const actions: Record<string, any> = {
      open_image: {
        shouldFire: (s: any) => s.ui.activeView === 'library' && s.library.libraryActivePath !== null,
        execute: (e: any, s: any) => {
          e.preventDefault();
          handleImageSelect(s.library.libraryActivePath!, true);
        },
      },
      copy_adjustments: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleCopyAdjustments();
        },
      },
      paste_adjustments: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handlePasteAdjustments();
        },
      },
      copy_image_path: {
        shouldFire: (s: any) => getImagePathsForCopy(s).length > 0,
        execute: (e: any, s: any) => {
          e.preventDefault();
          handleCopyImagePaths(getImagePathsForCopy(s));
        },
      },
      copy_files: {
        shouldFire: (s: any) => s.library.multiSelectedPaths.length > 0,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.process.setProcess({ copiedFilePaths: s.library.multiSelectedPaths });
        },
      },
      paste_files: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handlePasteFiles('copy');
        },
      },
      select_all: {
        shouldFire: () => sortedListRef.current.length > 0,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.library.setLibrary({ multiSelectedPaths: sortedListRef.current.map((f: ImageFile) => f.path) });
          if (s.ui.activeView === 'library') {
            const lastPath = sortedListRef.current[sortedListRef.current.length - 1].path;
            s.library.setLibrary({ libraryActivePath: lastPath });
            handleImageSelect(lastPath, false);
          }
        },
      },
      delete_selected: {
        // RapidRAW 8e84c0aa3: src/hooks/useKeyboardShortcuts.ts. In the Library, Delete is the selected files',
        // even when the last photo opened still has a mask selected.
        shouldFire: (s: any) => !deleteRemovesMask(s.ui.activeView, s.editor),
        execute: (e: any) => {
          e.preventDefault();
          handleDeleteSelected();
        },
      },
      delete_rejected: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          handleDeleteRejected();
        },
      },
      preview_prev: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => stepInEditor(e, -1),
      },
      preview_next: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => stepInEditor(e, 1),
      },
      zoom_in_step: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any, s: any) => zoomByShortcut(e, s, 'zoom_in_step'),
      },
      zoom_out_step: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any, s: any) => zoomByShortcut(e, s, 'zoom_out_step'),
      },
      cycle_zoom: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any, s: any) => zoomByShortcut(e, s, 'cycle_zoom'),
      },
      zoom_in: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any, s: any) => zoomByShortcut(e, s, 'zoom_in'),
      },
      zoom_out: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any, s: any) => zoomByShortcut(e, s, 'zoom_out'),
      },
      zoom_fit: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          handleZoomChange(0, true);
        },
      },
      zoom_100: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          handleZoomChange(1.0);
        },
      },
      rotate_left: {
        shouldFire: (s: any) => !!s.editor.selectedImage || !!s.library.libraryActivePath,
        execute: (e: any) => {
          e.preventDefault();
          handleRotate(-90);
        },
      },
      rotate_right: {
        shouldFire: (s: any) => !!s.editor.selectedImage || !!s.library.libraryActivePath,
        execute: (e: any) => {
          e.preventDefault();
          handleRotate(90);
        },
      },
      undo: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage && canUndo(s.editor),
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.editor.undo();
        },
      },
      redo: {
        shouldFire: (s: any) =>
          s.ui.activeView === 'editor' &&
          !!s.editor.selectedImage &&
          s.editor.historyIndex < s.editor.history.length - 1,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.editor.redo();
        },
      },
      toggle_fullscreen: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.toggleFullScreen();
        },
      },
      show_original: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any) => {
          e.preventDefault();
          toggleShowOriginal();
        },
      },
      toggle_focus_points: {
        shouldFire: (s: ShortcutState) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          useFocusPoints.getState().toggle();
        },
      },
      // Only with Masks open: with Crop open, CropPanel's O cycles the guides, as in Lightroom.
      toggle_mask_overlay: {
        shouldFire: (s: ShortcutState) =>
          s.ui.activeView === 'editor' && !!s.editor.selectedImage && s.ui.activePanel === Panel.Masks,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          useMaskOverlay.getState().toggle();
        },
      },
      toggle_adjustments: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setPanel(Panel.Adjustments);
        },
      },
      edit_page_basic: {
        ...editPageAction('basic'),
      },
      edit_page_color: {
        ...editPageAction('color'),
      },
      edit_page_detail: {
        ...editPageAction('detail'),
      },
      edit_page_effects: {
        ...editPageAction('effects'),
      },
      toggle_crop_panel: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setPanel(Panel.Crop);
        },
      },
      toggle_masks: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          openGroup('masks'); // Argentum: the Selective tab's Masks group
        },
      },
      toggle_ai: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          openGroup('retouch'); // Argentum: the Selective tab's Retouch group
        },
      },
      toggle_presets: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setPanel(Panel.Presets);
        },
      },
      toggle_metadata: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setPanel(Panel.Metadata);
        },
      },
      toggle_folder_tree: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setPanel(Panel.FolderTree);
        },
      },
      toggle_analytics: {
        shouldFire: (s: any) => !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          const nextVisibility = !s.editor.isWaveformVisible;
          s.editor.setEditor({ isWaveformVisible: nextVisibility });
          s.settings.handleSettingsChange({
            ...s.settings.appSettings,
            isWaveformVisible: nextVisibility,
          });
        },
      },
      toggle_export: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setPanel(Panel.Export);
        },
      },
      toggle_left_panel: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.toggleColumn('left');
        },
      },
      toggle_right_panel: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.toggleColumn('right');
        },
      },
      toggle_bottom_panel: {
        shouldFire: (s: any) => s.ui.activeView !== 'library',
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setUI((state: any) => ({
            uiVisibility: { ...state.uiVisibility, filmstrip: !state.uiVisibility.filmstrip },
          }));
        },
      },
      toggle_library_exif: {
        shouldFire: (s: any) => s.ui.activeView === 'library',
        execute: (e: any, s: any) => {
          e.preventDefault();
          const current = s.settings.appSettings?.exifOverlay || ExifOverlay.Off;
          const nextState = {
            [ExifOverlay.Off]: ExifOverlay.Hover,
            [ExifOverlay.Hover]: ExifOverlay.Always,
            [ExifOverlay.Always]: ExifOverlay.Off,
          }[current as ExifOverlay];
          s.settings.handleSettingsChange({ ...s.settings.appSettings, exifOverlay: nextState });
        },
      },
      open_settings: {
        shouldFire: () => true,
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.setUI({ isSettingsOpen: true });
        },
      },
      focus_search: {
        shouldFire: (s: any) => s.ui.activeView === 'library',
        execute: (e: any, s: any) => {
          e.preventDefault();
          s.ui.requestSearchFocus();
        },
      },
      toggle_crop: {
        shouldFire: (s: any) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: any, s: any) => {
          e.preventDefault();
          if (s.ui.activePanel === Panel.Crop) {
            s.editor.setEditor({ isStraightenActive: !s.editor.isStraightenActive });
          } else {
            s.ui.setPanel(Panel.Crop);
            s.editor.setEditor({ isStraightenActive: true });
          }
        },
      },
      auto_straighten: {
        shouldFire: (s: ShortcutState) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: KeyboardEvent, s: ShortcutState) => {
          e.preventDefault();
          if (s.ui.activePanel !== Panel.Crop) {
            s.ui.setPanel(Panel.Crop);
          }
          handleAutoStraighten();
        },
      },
      rate_0: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleRate(0);
        },
      },
      rate_1: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleRate(1);
        },
      },
      rate_2: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleRate(2);
        },
      },
      rate_3: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleRate(3);
        },
      },
      rate_4: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleRate(4);
        },
      },
      rate_5: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleRate(5);
        },
      },
      toggle_pick: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          handleToggleFlag(ImageFlag.Pick);
        },
      },
      toggle_reject: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          handleToggleFlag(ImageFlag.Reject);
        },
      },
      unflag: {
        shouldFire: () => true,
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          handleSetFlag(null);
        },
      },
      color_label_none: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleSetColorLabel(null);
        },
      },
      color_label_red: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleSetColorLabel('red');
        },
      },
      color_label_yellow: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleSetColorLabel('yellow');
        },
      },
      color_label_green: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleSetColorLabel('green');
        },
      },
      color_label_blue: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleSetColorLabel('blue');
        },
      },
      color_label_purple: {
        shouldFire: () => true,
        execute: (e: any) => {
          e.preventDefault();
          handleSetColorLabel('purple');
        },
      },
      brush_size_up: {
        shouldFire: (s: any) =>
          s.ui.activeView === 'editor' &&
          !!s.editor.selectedImage &&
          (s.ui.activePanel === Panel.Masks || s.ui.activePanel === Panel.Ai),
        execute: (e: any, s: any) => {
          e.preventDefault();
          const currentSettings = s.editor.brushSettings || { size: 50 };
          const newSize = Math.min((currentSettings.size || 50) + 10, 200);
          s.editor.setEditor({
            brushSettings: { ...currentSettings, size: newSize },
          });
        },
      },
      // Slider Keys: Shift+K turns the mode on or off (argentum/sliderKeys.ts).
      toggle_slider_keys: {
        shouldFire: (s: ShortcutState) => s.ui.activeView === 'editor' && !!s.editor.selectedImage,
        execute: (e: KeyboardEvent, s: ShortcutState) => {
          e.preventDefault();
          const current = s.settings.appSettings;
          if (current) s.settings.handleSettingsChange({ ...current, sliderKeysOn: !current.sliderKeysOn });
        },
      },
      // Slider Keys' letters are read before this list (argentum/sliderKeysInput.ts), not from it: they are
      // left out of the key map above. They are named here so the wiring check finds each shortcut of the
      // Settings list handled.
      slider_key_exposure: { ...NO_COMMAND },
      slider_key_contrast: { ...NO_COMMAND },
      slider_key_highlights: { ...NO_COMMAND },
      slider_key_shadows: { ...NO_COMMAND },
      slider_key_whites: { ...NO_COMMAND },
      slider_key_blacks: { ...NO_COMMAND },
      slider_key_temp: { ...NO_COMMAND },
      slider_key_tint: { ...NO_COMMAND },
      slider_key_structure: { ...NO_COMMAND },
      slider_key_clarity: { ...NO_COMMAND },
      slider_key_dehaze: { ...NO_COMMAND },
      slider_key_vibrance: { ...NO_COMMAND },
      slider_key_saturation: { ...NO_COMMAND },
      slider_key_muted_colours: { ...NO_COMMAND },
      slider_key_vivid_colours: { ...NO_COMMAND },
      brush_size_down: {
        shouldFire: (s: any) =>
          s.ui.activeView === 'editor' &&
          !!s.editor.selectedImage &&
          (s.ui.activePanel === Panel.Masks || s.ui.activePanel === Panel.Ai),
        execute: (e: any, s: any) => {
          e.preventDefault();
          const currentSettings = s.editor.brushSettings || { size: 50 };
          const newSize = Math.max((currentSettings.size || 50) - 10, 1);
          s.editor.setEditor({
            brushSettings: { ...currentSettings, size: newSize },
          });
        },
      },
    };

    const builtinShortcuts = [
      {
        id: 'escape',
        match: (e: KeyboardEvent) => e.code === 'Escape',
        execute: (e: KeyboardEvent, s: any) => {
          e.preventDefault();
          // RapidRAW 4d52ecd4: a picker on the photo is cancelled, the editor stays.
          if (cancelCanvasTool()) return;
          if (s.ui.customEscapeHandler) s.ui.customEscapeHandler();
          else if (s.editor.activeAiSubMaskId) s.editor.setEditor({ activeAiSubMaskId: null });
          else if (s.editor.activeAiPatchContainerId) s.editor.setEditor({ activeAiPatchContainerId: null });
          else if (s.editor.activeMaskId) s.editor.setEditor({ activeMaskId: null });
          else if (s.editor.activeMaskContainerId) s.editor.setEditor({ activeMaskContainerId: null });
          // RapidRAW 8e84c0aa3: src/hooks/useKeyboardShortcuts.ts. Crop stays the right panel in the Library;
          // Escape there is the Library's, not a panel switch. In the editor it cancels the crop (argentum/cropCancel.ts).
          else if (keyFinishesCrop(s.ui.activeView, s.ui.activePanel)) cancelCrop(setAdjustments);
          else if (s.ui.isFullScreen) s.ui.toggleFullScreen();
          else if (s.ui.activeView === 'editor') handleBackToLibrary();
          else if (s.ui.activeView === 'library' && s.library.rootPaths?.length > 0) handleGoHome();
        },
      },
      {
        // As in Lightroom and RAWmakase, Enter applies the crop and leaves the tool. A text box keeps its
        // Enter (keyIsTyped below, claimKey in CropPanel), and so does a dropdown (ownDropdownKey); in the
        // Library Enter opens the photo.
        id: 'apply_crop',
        match: (e: KeyboardEvent, s: ShortcutState) => enterAppliesCrop(e, s.ui),
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          applyCrop();
        },
      },
      {
        id: 'delete_mask',
        match: (e: KeyboardEvent, s: any) => {
          const isDeleteKey = s.settings.osPlatform === 'macos' ? e.code === 'Backspace' : e.code === 'Delete';
          // RapidRAW 8e84c0aa3: src/hooks/useKeyboardShortcuts.ts (the mask Delete is the editor's only)
          return isDeleteKey && deleteRemovesMask(s.ui.activeView, s.editor);
        },
        execute: (e: KeyboardEvent) => {
          e.preventDefault();
          deleteSelectedContainer(setAdjustments);
        },
      },
      {
        id: 'library_arrows',
        match: (e: KeyboardEvent, s: any) =>
          s.ui.activeView === 'library' && ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.code),
        execute: (e: KeyboardEvent, s: any) => {
          e.preventDefault();
          const activePath = s.library.libraryActivePath;
          if (sortedListRef.current.length === 0) return;
          // RapidRAW ecf7730f: src/hooks/useKeyboardShortcuts.ts. Up and Down move a row in the grid,
          // and stay put on its top and bottom rows; previous and next only where no grid shows the photo.
          if (e.code === 'ArrowUp' || e.code === 'ArrowDown') {
            if (!activePath) return;
            const target = rowNeighbour(s.library.libraryGridRows, activePath, e.code === 'ArrowDown' ? 1 : -1);
            if (target !== null) {
              if (target !== activePath) selectInGrid(target, handleImageSelect);
              return;
            }
          }
          stepPhoto(e.code === 'ArrowRight' || e.code === 'ArrowDown' ? 1 : -1);
        },
      },
    ];

    const handleKeyDown = (event: KeyboardEvent) => {
      const state = getStoreState();

      // RapidRAW 8e84c0aa3: src/hooks/useKeyboardShortcuts.ts. Every open dialog counts itself
      // (argentum/modalGate.ts), HDR, Focus Stack and Configure Preset included.
      if (dialogHasKeys(state.ui.openModals)) return;

      if (state.ui.isSettingsOpen) {
        if (event.code === 'Escape') {
          event.preventDefault();
          state.ui.setUI({ isSettingsOpen: false });
        }
        return;
      }

      // RapidRAW 44790ff32: src/hooks/useKeyboardShortcuts.ts. Asks the key's own target (keyOwner.ts).
      if (keyIsTyped(event)) return;

      for (const builtin of builtinShortcuts) {
        if (builtin.match(event, state)) {
          // Argentum: the OS repeat of a held key runs only what is meant to repeat (argentum/keyRepeat.ts).
          if (ignoreKeyRepeat(event, builtin.id)) return;
          builtin.execute(event, state);
          return;
        }
      }

      // RapidRAW 8e84c0aa3: src/hooks/useKeyboardShortcuts.ts. "+" is tried on every layout's own key.
      const action = comboCandidates(event, state.settings.osPlatform)
        .map((combo) => comboMap.get(combo.join('+')))
        .find((found) => found !== undefined);

      if (action) {
        if (ignoreKeyRepeat(event, action)) return;
        const handler = actions[action];
        if (handler && (!handler.shouldFire || handler.shouldFire(state))) {
          handler.execute(event, state);
          return;
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [
    handleBackToLibrary,
    handleDeleteSelected,
    handleDeleteRejected,
    handleGoHome,
    handleImageSelect,
    handlePasteFiles,
    handleZoomChange,
    stepPhoto,
    handleRotate,
    handleAutoStraighten,
    handleCopyAdjustments,
    handleCopyImagePaths,
    handlePasteAdjustments,
    handleRate,
    handleSetFlag,
    handleToggleFlag,
    handleSetColorLabel,
    toggleShowOriginal,
    setAdjustments,
  ]);
};
