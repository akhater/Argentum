/** Retouch on a selection: Remove what is in the picked one, or put it back. Ours. */

import { Eraser } from 'lucide-react';
import { useAiMasking } from '../hooks/useAiMasking';
import { useEditorActions } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useAgTranslation } from './locales';
import { chooseForMask } from './chooseForMask';
import { canRemove, linkedRemoval, type AreaItem } from './removals';
import RemoveControls from './RemoveControls';

export default function RemoveSelection({ row }: { row: AreaItem }) {
  const ag = useAgTranslation();
  const { setAdjustments } = useEditorActions();
  const { handleGenerativeReplace } = useAiMasking();
  const aiFree = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-free');
  const connected = useEditorStore((s) => s.isAIConnectorConnected);
  const connector = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-connector');
  const linked = useEditorStore((s) => linkedRemoval(s.adjustments.aiPatches ?? [], row.id));
  const patch = row.agRemove ?? linked;

  if (patch) {
    return (
      <div className="space-y-2" onClick={(e) => e.stopPropagation()}>
        <RemoveControls patch={patch} />
        <button
          type="button"
          className="text-sm text-accent underline"
          onClick={() => chooseForMask(patch.id, 'putBack', setAdjustments)}
        >
          {ag('selectivePutBack')}
        </button>
      </div>
    );
  }
  if (aiFree) return null;
  const offered = canRemove(row.subMasks);

  const remove = () => {
    const made = chooseForMask(row.id!, 'remove', setAdjustments);
    if (!made?.removal) return;
    // The built-in fill runs when chosen; a connected AI service waits for the button.
    if (made.drawn && !(connector && connected)) handleGenerativeReplace(made.removal, '', true, true);
  };

  return (
    <div className="space-y-2 pt-2" onClick={(e) => e.stopPropagation()}>
      <button
        type="button"
        className={`w-full flex items-center justify-center gap-2 rounded-md py-1.5 text-sm ${
          offered ? 'bg-accent text-button-text' : 'bg-surface opacity-40 cursor-default'
        }`}
        aria-disabled={!offered}
        data-tooltip={offered ? undefined : ag('maskRemoveUnavailable')}
        onClick={() => offered && remove()}
      >
        <Eraser size={16} />
        {ag('maskRemove')}
      </button>
    </div>
  );
}
