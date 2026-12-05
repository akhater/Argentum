/**
 * Closing the Panorama, HDR and Focus Stack windows. Ours.
 *
 * Each merge keeps its full-size result in memory until it is saved. Closing
 * the window without saving now frees it (`discard_merge_results`,
 * src-tauri/src/mods/merge_results.rs) instead of keeping it until the next
 * photo or merge.
 */
import { invoke } from '@tauri-apps/api/core';
import { Invokes } from '../components/ui/AppProperties';
import { useUIStore } from '../store/useUIStore';

// RapidRAW 5e7882fe7: src/store/useUIStore.ts `closePanoramaModal`;
// RapidRAW 3bb441705: src/store/useUIStore.ts `closeMergeModal`
function discardMergeResults() {
  invoke(Invokes.DiscardMergeResults).catch((err) => console.error('Failed to discard the merge:', err));
}

export function closePanoramaModal() {
  useUIStore.getState().setUI({
    panoramaModalState: {
      isOpen: false,
      isProcessing: false,
      progressMessage: '',
      finalImageBase64: null,
      error: null,
      stitchingSourcePaths: [],
    },
  });
  discardMergeResults();
}

export function closeHdrModal() {
  useUIStore.getState().setUI({
    hdrModalState: {
      isOpen: false,
      isProcessing: false,
      progressMessage: '',
      finalImageBase64: null,
      error: null,
      stitchingSourcePaths: [],
    },
  });
  discardMergeResults();
}

export function closeFocusStackModal() {
  useUIStore.getState().setUI({
    focusStackModalState: {
      isOpen: false,
      isProcessing: false,
      progressMessage: '',
      finalImageBase64: null,
      depthMapBase64: null,
      error: null,
      sourcePaths: [],
    },
  });
  discardMergeResults();
}
