/**
 * Moves the masks and spots the editor shows onto the photo's geometry after it
 * changes, so their handles stay on their subject and later strokes add to
 * them where they are. Ours, on RapidRAW 067526501 (`src/hooks/useMaskAnchoring.ts`).
 *
 * Only anchored sub-masks of the kinds the Rust side moves are sent, never a
 * painted bitmap, and only once the geometry has stopped changing for a
 * moment: a slider drag sends nothing per tick. Renders do not wait for this:
 * they move stale masks as they read them (`mods/mask_anchor.rs`).
 */

import { useEffect } from 'react';
import type { SubMask } from '../components/panel/right/Masks';
import { useEditorStore } from '../store/useEditorStore';
import type { Adjustments } from '../utils/adjustments';
import { ag } from './ag';
import { showInItsStep } from './historyOnRelease';
import { BITMAP, CONTAINERS, geometryOf, isStale, sentGeometry } from './maskAnchor';

/** How long the geometry stays still before the shown masks follow it. */
// RapidRAW 067526501: src/hooks/useMaskAnchoring.ts `REANCHOR_DELAY_MS`
const SETTLE_MS = 80;

type Container = { subMasks: Array<SubMask> };

const staleOf = (adjustments: Adjustments): Array<SubMask> =>
  CONTAINERS.flatMap((list) =>
    ((adjustments[list] ?? []) as Array<Container>).flatMap((container) =>
      container.subMasks.filter((subMask) => isStale(subMask, adjustments)),
    ),
  );

/**
 * A key that changes when the geometry or the stale masks' anchors do, and
 * not on other edits; empty when no mask is stale. The geometry is in it so
 * each tick of a drag starts the wait again.
 */
const staleKey = (adjustments: Adjustments): string => {
  const stale = staleOf(adjustments).map((subMask) => [subMask.id, subMask.parameters?.anchor]);
  return stale.length ? JSON.stringify([geometryOf(adjustments), stale]) : '';
};

export function useMaskAnchoring(): void {
  const path = useEditorStore((state) => (state.selectedImage?.isReady ? state.selectedImage.path : null));
  const key = useEditorStore((state) => staleKey(state.adjustments));

  useEffect(() => {
    if (!path || !key) return;
    let current = true;
    const timer = setTimeout(async () => {
      const { adjustments } = useEditorStore.getState();
      const sent = staleOf(adjustments);
      if (!sent.length) return;
      // An AI mask goes without its bitmap, which nothing here moves, and gets it back.
      const answer = await ag('reanchor_sub_masks', {
        path,
        subMasks: sent.map(({ parameters: { [BITMAP]: _bitmap, ...parameters } = {}, ...subMask }) => ({
          ...subMask,
          parameters,
        })),
        geometry: sentGeometry(adjustments),
      }).catch((err) => {
        console.warn('Masks could not follow the geometry:', err);
        return null;
      });
      const moved = answer?.subMasks as Array<SubMask> | null | undefined;
      if (!moved || !current) return;
      // Each moved sub-mask replaces the one sent, if that is still the one shown.
      const updates = new Map(
        moved.map((subMask, i) => {
          const before = sent[i].parameters;
          const bitmap = before?.[BITMAP] === undefined ? {} : { [BITMAP]: before[BITMAP] };
          return [subMask.id, [before, { ...subMask.parameters, ...bitmap }]];
        }),
      );
      const state = useEditorStore.getState();
      if (state.selectedImage?.path !== path) return;
      const moves = (subMask: SubMask) => {
        const [before] = updates.get(subMask.id) ?? [];
        return before !== undefined && subMask.parameters === before;
      };
      // Lists and containers with nothing moved stay the same objects.
      const follow = <C extends Container>(containers: Array<C> | undefined) =>
        containers?.some((container) => container.subMasks.some(moves))
          ? containers.map((container) =>
              container.subMasks.some(moves)
                ? {
                    ...container,
                    subMasks: container.subMasks.map((subMask) =>
                      moves(subMask) ? { ...subMask, parameters: updates.get(subMask.id)![1] } : subMask,
                    ),
                  }
                : container,
            )
          : containers;
      // Part of the step that changed the geometry, not a change after it (historyOnRelease.ts).
      showInItsStep({
        ...state.adjustments,
        masks: follow(state.adjustments.masks) ?? [],
        aiPatches: follow(state.adjustments.aiPatches) ?? [],
      });
    }, SETTLE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [path, key]);
}
