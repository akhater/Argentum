/** Retouch on a selection: Remove what is in the picked one, or put it back. Ours. */

import { useAiMasking } from '../hooks/useAiMasking';
import { useEditorStore } from '../store/useEditorStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useAgTranslation } from './locales';
import { useChooseForMask } from './chooseForMask';
import { promptInStep } from './fillInStep';
import { linkedRemoval, type AreaItem } from './removals';
import { whyNoRemove } from './greyed';
import RemoveControls from './RemoveControls';

export default function RemoveSelection({ row }: { row: AreaItem }) {
  const ag = useAgTranslation();
  const choose = useChooseForMask();
  const { handleGenerativeReplace } = useAiMasking();
  const aiFree = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-free');
  const linked = useEditorStore((s) => linkedRemoval(s.adjustments.aiPatches ?? [], row.id));
  const patch = row.agRemove ?? linked;
  if (!patch && aiFree) return null;

  const remove = (prompt: string, useFastInpaint: boolean) => {
    const made = choose(row.id!, 'remove');
    if (!made?.removal) return;
    if (made.drawn) handleGenerativeReplace(made.removal, prompt, useFastInpaint, true);
    else if (prompt) promptInStep(made.removal, prompt);
  };

  return (
    <div className="space-y-2" onClick={(e) => e.stopPropagation()}>
      {/* One place for both states: the fills do not move when the removal is made. */}
      <RemoveControls key={row.id} patch={patch} remove={{ why: whyNoRemove(row.subMasks), run: remove }} />
      {patch && (
        <button type="button" className="text-sm text-accent underline" onClick={() => choose(patch.id, 'putBack')}>
          {ag('selectivePutBack')}
        </button>
      )}
    </div>
  );
}
