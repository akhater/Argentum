/**
 * Detail's tool that opens a dialog instead of moving a slider: Denoise…
 * under Noise reduction. Ours; it sits beside Noise reduction because it
 * removes noise, whatever the method (modern-spec, Edit > Detail). It opens
 * Enhance with Denoise ticked, on the open photo only, so in the grid's
 * read-only view it is greyed.
 *
 * Enhance itself is the top bar's Enhance… button (modern/EnhanceButton.tsx).
 */

import { Sparkles } from 'lucide-react';
import { useEditorStore } from '../store/useEditorStore';
import { useAgTranslation } from './locales';
import { openSuperResolution } from './superResolution';

/** Enhance with Denoise ticked, for the open photo. */
export function DenoiseButton() {
  const t = useAgTranslation();
  const photo = useEditorStore((s) => s.selectedImage);
  return (
    <button
      className="agm-btn agm-btn-box w-full mt-1"
      disabled={!photo?.isReady}
      onClick={() => photo && openSuperResolution([photo.path], { denoise: true })}
      data-tooltip={t('detailDenoiseTip')}
    >
      <Sparkles size={14} />
      <span>{t('detailDenoise')}</span>
    </button>
  );
}
