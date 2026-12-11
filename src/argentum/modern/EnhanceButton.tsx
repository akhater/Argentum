/**
 * The top bar's Enhance… button: Reduce shake, Restore and Enlarge, on the
 * open photo or on every photo selected in the grid. Ours; the sparkles and
 * the wiring are the Classic toolbar's button (SuperResolutionButton.tsx,
 * deleted in 1f1d16267). Enlarging is AI, so AI-Free mode hides it.
 *
 * Below 1200 px only the icon shows (modern.css, .agm-lbl); the name stays as
 * its aria-label.
 */

import { Sparkles } from 'lucide-react';
import { useEditorStore } from '../../store/useEditorStore';
import { useLibraryStore } from '../../store/useLibraryStore';
import { useSettingsStore } from '../../store/useSettingsStore';
import { useAgTranslation } from '../locales';
import { enhanceTargets, openSuperResolution } from '../superResolution';

export default function EnhanceButton({ editing }: { editing: boolean }) {
  const t = useAgTranslation();
  const photo = useEditorStore((s) => s.selectedImage);
  const gridSelection = useLibraryStore((s) => s.multiSelectedPaths);
  const aiFree = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-free');
  if (aiFree) return null;

  const paths = enhanceTargets(editing ? photo?.path : null, gridSelection);
  const ready = editing ? !!photo?.isReady : paths.length > 0;
  const tip =
    paths.length === 0
      ? t('mwEnhanceTipNone')
      : paths.length === 1
        ? t('mwEnhanceTipOne')
        : t('mwEnhanceTipMany').replace('{count}', String(paths.length));

  return (
    <>
      <button
        className="agm-btn"
        disabled={!ready}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => openSuperResolution(paths)}
        aria-label={t('mwEnhance')}
        data-tooltip={tip}
      >
        <Sparkles size={16} />
        <span className="agm-lbl">{t('mwEnhance')}</span>
      </button>
      <div className="agm-sep" />
    </>
  );
}
