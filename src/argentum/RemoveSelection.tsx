/** Retouch on a selection: Remove what is in the picked one, or put it back. Ours. */

import { useState } from 'react';
import { useAiMasking } from '../hooks/useAiMasking';
import { useEditorActions } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useAgTranslation } from './locales';
import { useChooseForMask } from './chooseForMask';
import { promptInStep } from './fillInStep';
import { linkedRemoval, setRemovalEdge, type AreaItem } from './removals';
import { edgeOf, REMOVAL_EDGE, type Edge } from './removalEdge';
import RemoveEdge from './RemoveEdge';
import { whyNoRemove } from './greyed';
import RemoveControls from './RemoveControls';

export default function RemoveSelection({ row }: { row: AreaItem }) {
  const ag = useAgTranslation();
  const choose = useChooseForMask();
  const { handleGenerativeReplace } = useAiMasking();
  const aiFree = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-free');
  const linked = useEditorStore((s) => linkedRemoval(s.adjustments.aiPatches ?? [], row.id));
  const patch = row.agRemove ?? linked;
  const { setAdjustments } = useEditorActions();
  // What Remove will use: kept here, as the fill choice is, until there is a removal to hold it.
  const [chosen, setChosen] = useState<Edge>(REMOVAL_EDGE);
  // A removal with no selection has only its parts to say what its edge is.
  const edge = !patch ? chosen : patch.agMask ? (patch.agEdge ?? REMOVAL_EDGE) : edgeOf(patch.subMasks);
  const setEdge = (next: Edge) =>
    patch ? setAdjustments((prev) => setRemovalEdge(prev, patch.id, next)) : setChosen(next);
  if (!patch && aiFree) return null;

  const remove = (prompt: string, useFastInpaint: boolean) => {
    const made = choose(row.id!, 'remove', chosen);
    if (!made?.removal) return;
    if (made.drawn) handleGenerativeReplace(made.removal, prompt, useFastInpaint, true);
    else if (prompt) promptInStep(made.removal, prompt);
  };

  return (
    <div className="space-y-2" onClick={(e) => e.stopPropagation()}>
      {/* One place for both states: the fills do not move when the removal is made. */}
      <RemoveControls key={row.id} patch={patch} remove={{ why: whyNoRemove(row.subMasks), run: remove }}>
        <RemoveEdge parts={row.subMasks} invert={!!row.invert} edge={edge} onChange={setEdge} />
      </RemoveControls>
      {patch && (
        <button type="button" className="text-sm text-accent underline" onClick={() => choose(patch.id, 'putBack')}>
          {ag('selectivePutBack')}
        </button>
      )}
    </div>
  );
}
