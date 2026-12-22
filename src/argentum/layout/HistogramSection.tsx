/**
 * The Histogram, at the top of the Modern arrangement's right column. Ours.
 *
 * Today's own analytics panel (Waveform: luma, RGB, parade, vectorscope,
 * histogram, and the clipping warning), fed from the same store values and
 * through the same controls as the Adjustments and Masks panels feed it. Open
 * or folded is today's isWaveformVisible: the same switch as their chart
 * button and its keyboard shortcut, saved where it always was, and what tells
 * the renderer to compute the waveform at all. Those panels no longer carry
 * a copy of their own, so there is one.
 */

import { useShallow } from 'zustand/react/shallow';
import CollapsibleSection from '../../components/ui/CollapsibleSection';
import Resizer from '../../components/ui/Resizer';
import Waveform from '../../components/panel/editor/Waveform';
import { Orientation } from '../../components/ui/AppProperties';
import { useEditorStore } from '../../store/useEditorStore';
import { useResolvedTheme } from './editorLayout';
import { useEditorActions } from '../../hooks/useEditorActions';
import { useWaveformControls } from '../../hooks/useWaveformControls';
import type { Adjustments } from '../../utils/adjustments';
import { useAgTranslation } from '../locales';

/** `height`: a fixed graph height, without the resize handle (the Modern window's right panel). */
export default function HistogramSection({ height }: { height?: number } = {}) {
  const agT = useAgTranslation();
  // The palette in force, not RapidRAW's own theme setting, which nothing in Settings changes now.
  const theme = useResolvedTheme();
  const { setAdjustments } = useEditorActions();
  const { onToggleWaveform, setActiveWaveformChannel, handleWaveformResize } = useWaveformControls();
  const { isWaveformVisible, waveform, histogram, activeWaveformChannel, waveformHeight, showClipping } =
    useEditorStore(
      useShallow((s) => ({
        isWaveformVisible: s.isWaveformVisible,
        waveform: s.waveform,
        histogram: s.histogram,
        activeWaveformChannel: s.activeWaveformChannel,
        waveformHeight: s.waveformHeight,
        showClipping: s.adjustments.showClipping,
      })),
    );

  return (
    <CollapsibleSection
      canToggleVisibility={false}
      isContentVisible
      isOpen={isWaveformVisible}
      onToggle={onToggleWaveform}
      title={agT('layoutHistogram')}
    >
      <div style={{ height: height ?? (waveformHeight || 200) }}>
        <Waveform
          waveformData={waveform || null}
          histogram={histogram}
          displayMode={activeWaveformChannel || 'luma'}
          setDisplayMode={setActiveWaveformChannel}
          showClipping={showClipping || false}
          onToggleClipping={() =>
            // As the Adjustments panel cycles it: off / all / R / G / B.
            setAdjustments((prev: Adjustments) => ({
              ...prev,
              showClipping: ((Number(prev.showClipping) || 0) + 1) % 5,
            }))
          }
          theme={theme}
        />
      </div>
      {height === undefined && <Resizer direction={Orientation.Horizontal} onMouseDown={handleWaveformResize} />}
    </CollapsibleSection>
  );
}
