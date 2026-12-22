/**
 * What Slider Keys shows over the photo. Ours, after RAWmakase's status bar and its overlay.
 *
 * While the mode is on, a small "Slider Keys On" sits at the photo's lower edge. While a slider's
 * letter is held and the slider moves, its name and value show at the photo's top, in the sizes
 * of the guides (sliderKeys.ts). Both are drawn over the photo's area on the page, not inside the
 * photo, so a zoomed-in photo does not carry them off screen, and neither takes the pointer.
 */

import { createPortal } from 'react-dom';
import { useEditorStore } from '../store/useEditorStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useUIStore } from '../store/useUIStore';
import { findPhotoSvg } from './photoBox';
import { useAgTranslation } from './locales';
import { useSliderKeysHud } from './sliderKeysInput';

/** The box the photo is shown in, on the page. */
function photoArea(): DOMRect | null {
  const photo = findPhotoSvg();
  const area = photo?.closest('.overflow-hidden') ?? photo?.parentElement?.parentElement;
  return area ? area.getBoundingClientRect() : null;
}

const pill = {
  position: 'fixed',
  transform: 'translateX(-50%)',
  pointerEvents: 'none',
  zIndex: 30,
  borderRadius: 999,
  background: 'rgba(0, 0, 0, 0.72)',
  color: '#fff',
  fontSize: 13,
  lineHeight: '18px',
  padding: '4px 12px',
  whiteSpace: 'nowrap',
} as const;

export default function SliderKeysOverlay() {
  const t = useAgTranslation();
  const on = useSettingsStore((s) => s.appSettings?.sliderKeysOn === true);
  const inEditor = useUIStore((s) => s.activeView === 'editor');
  const hasPhoto = useEditorStore((s) => !!s.selectedImage);
  const held = useSliderKeysHud((s) => s.held);
  const area = on && inEditor && hasPhoto ? photoArea() : null;
  if (!area) return null;
  const centre = area.left + area.width / 2;

  return createPortal(
    <>
      {held && (
        <div
          data-slider-keys-held
          style={{ ...pill, left: centre, top: area.top + 16, fontSize: 16, padding: '6px 16px' }}
        >
          <span>{held.label}</span> <strong style={{ marginLeft: 8 }}>{held.value}</strong>
        </div>
      )}
      <div data-slider-keys-on style={{ ...pill, left: centre, top: area.bottom - 34, opacity: 0.85 }}>
        {t('sliderKeysOn')}
      </div>
    </>,
    document.body,
  );
}
