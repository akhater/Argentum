/** The selections as Adjust and Retouch pick them: whole ones, edited only in Masks. Ours. */

import { Folder as FolderIcon, Wand2 } from 'lucide-react';
import { useEditorStore } from '../store/useEditorStore';
import { openGroup } from './modern/localGroups';
import { useAgTranslation } from './locales';
import { linkedRemoval, type AreaItem } from './removals';

interface SelectionListProps {
  rows: ReadonlyArray<AreaItem>;
  pickedId: string | null;
  onPick(id: string): void;
  /** Why a row cannot be picked here; it is greyed and says so on hover. */
  whyNot?(row: AreaItem): string | undefined;
}

export default function SelectionList({ rows, pickedId, onPick, whyNot }: SelectionListProps) {
  const ag = useAgTranslation();
  const patches = useEditorStore((s) => s.adjustments.aiPatches);
  if (rows.length === 0) {
    return (
      <div className="space-y-1">
        <p className="text-xs text-text-secondary">{ag('selectiveNone')}</p>
        <button type="button" className="text-sm text-accent underline" onClick={() => openGroup('masks')}>
          {ag('selectiveNew')}
        </button>
      </div>
    );
  }
  return (
    <div>
      {rows.map((row) => {
        const why = whyNot?.(row);
        return (
          <button
            key={row.id}
            type="button"
            className={`w-full flex items-center gap-2 p-2 rounded-md text-left ${
              row.id === pickedId ? 'bg-surface' : 'hover:bg-card-active'
            } ${why ? 'opacity-40 cursor-default' : ''}`}
            aria-pressed={row.id === pickedId}
            aria-disabled={!!why}
            data-tooltip={why}
            onClick={() => !why && onPick(row.id!)}
          >
            <FolderIcon size={18} className="shrink-0 text-text-secondary" />
            <span className="flex-1 truncate text-sm font-medium">{row.name}</span>
            {(row.agRemove || linkedRemoval(patches ?? [], row.id)) && <Wand2 size={12} className="opacity-60" />}
          </button>
        );
      })}
    </div>
  );
}
