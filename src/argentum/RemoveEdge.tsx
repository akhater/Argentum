/**
 * Grow and Feather of a removal's edge, for the removal only: the selection that
 * Adjust works on keeps its own. Ours.
 */

import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import Slider, { type SliderChangeEvent } from '../components/ui/Slider';
import { useEditorStore } from '../store/useEditorStore';
import { MISSING_EDGES } from './greyed';
import { useAgTranslation } from './locales';
import { hasEdge, REMOVAL_EDGE, type Edge } from './removalEdge';
import type { SubMask } from '../components/panel/right/Masks';

/** The old Inpainting's ranges for a Subject part (AIPanel.tsx at release 26.52.3). */
const SLIDERS = [
  { key: 'grow', min: -100, max: 100, fill: 'default' },
  { key: 'feather', min: 0, max: 100, fill: 'min' },
] as const;

export default function RemoveEdge({
  parts,
  invert,
  edge,
  onChange,
}: {
  parts: ReadonlyArray<SubMask>;
  invert: boolean;
  edge: Edge;
  onChange(edge: Edge): void;
}) {
  const { t } = useTranslation();
  const ag = useAgTranslation();
  const setEditor = useEditorStore((s) => s.setEditor);
  // One History step for one drag, and the fill waits for the release (useRefill.ts).
  const onDragStateChange = useCallback((isSliderDragging: boolean) => setEditor({ isSliderDragging }), [setEditor]);
  const found = hasEdge(parts, invert);

  return (
    <div className="space-y-1">
      {SLIDERS.map(({ key, min, max, fill }) => {
        const why = found ? undefined : (MISSING_EDGES[parts[0]?.type]?.[key] ?? 'selectiveNoEdge');
        return (
          <div key={key} data-tooltip={why && ag(why)}>
            <Slider
              disabled={!found}
              label={t(`editor.masks.params.${key}`)}
              min={min}
              max={max}
              step={1}
              defaultValue={REMOVAL_EDGE[key]}
              value={found ? edge[key] : 0}
              fillOrigin={fill}
              onChange={(event: SliderChangeEvent) => onChange({ ...edge, [key]: Number(event.target.value) })}
              onDragStateChange={onDragStateChange}
            />
          </div>
        );
      })}
    </div>
  );
}
