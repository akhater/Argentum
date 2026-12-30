/** What the selected mask does, under the list: Adjust its area or Remove what is in it. Ours. */

import { useState } from 'react';
import { useAiMasking } from '../hooks/useAiMasking';
import { useEditorActions } from '../hooks/useEditorActions';
import { useEditorStore } from '../store/useEditorStore';
import { useSettingsStore } from '../store/useSettingsStore';
import { useAgTranslation } from './locales';
import { chooseForMask } from './chooseForMask';
import { canRemove, type AreaItem } from './removals';
import RemoveControls from './RemoveControls';

export default function MaskChoice({ row }: { row: AreaItem }) {
  const ag = useAgTranslation();
  const { setAdjustments } = useEditorActions();
  const { handleGenerativeReplace } = useAiMasking();
  const aiFree = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-free');
  const connected = useEditorStore((s) => s.isAIConnectorConnected);
  const connector = useSettingsStore((s) => s.appSettings?.aiProvider === 'ai-connector');
  const [copied, setCopied] = useState<string | null>(null);
  const removal = !!row.agRemove;
  if (aiFree && !removal) return null;
  const offered = removal || canRemove(row.subMasks);

  const choose = (to: 'adjust' | 'remove') => {
    const made = chooseForMask(row.id, to, setAdjustments);
    if (!made) return;
    setCopied(made.id === row.id ? null : made.id);
    // The built-in fill runs when chosen; a connected AI service waits for the button.
    if (to === 'remove' && made.drawn && !(connector && connected)) handleGenerativeReplace(made.id, '', true, true);
  };

  const button = (to: 'adjust' | 'remove', label: string, on: boolean, available: boolean) => (
    <button
      className={`flex-1 rounded-md py-1.5 text-sm ${on ? 'bg-accent text-button-text' : 'bg-surface hover:bg-card-active'} ${
        available ? '' : 'opacity-40 cursor-default'
      }`}
      aria-pressed={on}
      aria-disabled={!available}
      data-tooltip={available ? undefined : ag('maskRemoveUnavailable')}
      onClick={() => available && !on && choose(to)}
    >
      {label}
    </button>
  );

  return (
    <div className="space-y-2 pb-3" onClick={(e) => e.stopPropagation()}>
      <div className="flex gap-2">
        {button('adjust', ag('maskAdjust'), !removal, true)}
        {button('remove', ag('maskRemove'), removal, offered)}
      </div>
      {copied === row.id && <p className="text-xs text-text-secondary">{ag('maskCopied')}</p>}
      {row.agRemove && <RemoveControls patch={row.agRemove} />}
    </div>
  );
}
