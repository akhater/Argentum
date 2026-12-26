import { ReactNode } from 'react';
import { ChevronDown } from 'lucide-react';
import clsx from 'clsx';
import { useShallow } from 'zustand/react/shallow';
import Text from '../ui/Text';
import { TextVariants } from '../../types/typography';
import { useSettingsStore } from '../../store/useSettingsStore';
import { useCollapsibleHeight } from '../../hooks/useCollapsibleHeight';
import { ADJUSTMENT_SECTION_TOOLS, getAdjustmentSectionToolIds, withAdjustmentLayout } from '../../utils/adjustments';

interface AdjustmentSubSectionProps {
  actions?: ReactNode;
  children: ReactNode;
  id: string;
  order: number;
  title: string;
  // Argentum: a group that starts folded. `collapsedTools` holds the groups moved from where
  // they start, so for one of these being listed means open; nothing new is stored.
  startsCollapsed?: boolean;
}

/** Whether the group `id` is folded: listed, for one that starts open; not listed, for one that starts folded. */
export const isSubSectionCollapsed = (collapsedTools: string[], id: string, startsCollapsed = false): boolean =>
  collapsedTools.includes(id) !== startsCollapsed;

/**
 * The list after a click on the group's heading. Opening one folds `siblingTools` (the focus mode's);
 * the group itself is listed only when the click moved it from where it starts.
 */
export function toggledSubSection(
  collapsedTools: string[],
  id: string,
  startsCollapsed = false,
  siblingTools: string[] = [],
): string[] {
  const opening = isSubSectionCollapsed(collapsedTools, id, startsCollapsed);
  const rest = (opening ? [...new Set([...collapsedTools, ...siblingTools])] : collapsedTools).filter(
    (tool) => tool !== id,
  );
  return opening === startsCollapsed ? [...rest, id] : rest;
}

export default function AdjustmentSubSection({
  actions,
  children,
  id,
  order,
  title,
  startsCollapsed = false,
}: AdjustmentSubSectionProps) {
  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const collapsedTools = appSettings?.adjustmentLayout?.collapsedTools ?? [];
  const isCollapsed = isSubSectionCollapsed(collapsedTools, id, startsCollapsed);
  const { contentRef, wrapperRef } = useCollapsibleHeight(!isCollapsed);

  const handleToggle = () => {
    if (!appSettings) {
      return;
    }
    const siblingTools = appSettings.enableToolFocusMode
      ? (Object.keys(ADJUSTMENT_SECTION_TOOLS)
          .map(getAdjustmentSectionToolIds)
          .find((tools) => tools.includes(id)) ?? [])
      : [];
    handleSettingsChange(
      withAdjustmentLayout(appSettings, {
        collapsedTools: toggledSubSection(collapsedTools, id, startsCollapsed, siblingTools),
      }),
    );
  };

  return (
    <div className="p-1 bg-bg-tertiary rounded-md" style={{ order }}>
      <div className="group/visibility flex items-center gap-2 cursor-pointer select-none" onClick={handleToggle}>
        <Text variant={TextVariants.heading} className="grow">
          {title}
        </Text>
        {actions && <div onClick={(e) => e.stopPropagation()}>{actions}</div>}
        <ChevronDown
          className={clsx('text-text-secondary transition-transform duration-300', !isCollapsed && 'rotate-180')}
          size={16}
        />
      </div>
      <div ref={wrapperRef} className="overflow-hidden transition-all duration-300 ease-in-out">
        <div className="pt-2 transition-opacity duration-300" ref={contentRef}>
          {children}
        </div>
      </div>
    </div>
  );
}
