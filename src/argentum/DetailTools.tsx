/**
 * Detail's tool that opens a dialog instead of moving a slider: Denoise…
 * under Noise reduction. Ours; it sits beside Noise reduction because it
 * removes noise, whatever the method (modern-spec, Edit > Detail). It acts on
 * the open photo only, so in the grid's read-only view it is greyed.
 *
 * Reduce shake, Restore and Enlarge are the top bar's Enhance… button
 * (modern/EnhanceButton.tsx).
 */

import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { useAgTranslation } from './locales';

/** Their Denoise dialog for the open photo, as the right-click menu opens it. */
export function DenoiseButton() {
  const t = useAgTranslation();
  const photo = useEditorStore((s) => s.selectedImage);
  const open = () => {
    if (!photo) return;
    useUIStore.getState().setUI({
      denoiseModalState: {
        isOpen: true,
        isProcessing: false,
        previewBase64: null,
        error: null,
        targetPaths: [photo.path],
        progressMessage: null,
        isRaw: photo.isRaw || false,
      },
    });
  };
  return (
    <button className="agm-btn agm-btn-box w-full mt-1" disabled={!photo?.isReady} onClick={open}>
      {t('detailDenoise')}
    </button>
  );
}
