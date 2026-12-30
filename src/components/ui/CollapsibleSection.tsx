import { MouseEvent, ReactNode, useRef, useState } from 'react';
import { ChevronDown } from 'lucide-react';
import clsx from 'clsx';
import Text from './Text';
import VisibilityToggle, { HIDDEN_CONTENT_CLASS } from './VisibilityToggle';
import { TextVariants, TextWeights } from '../../types/typography';
import { useCollapsibleHeight } from '../../hooks/useCollapsibleHeight';

interface CollapsibleSectionProps {
  canToggleVisibility?: boolean;
  children: ReactNode;
  // Argentum: a section alone in its group has no header of its own (argentum/editPages.ts).
  headless?: boolean;
  isContentVisible: boolean;
  isOpen: boolean;
  // Argentum: beside the title (argentum/EditedDot.tsx).
  mark?: ReactNode;
  onContextMenu?(event: MouseEvent): void;
  onToggle(): void;
  onToggleVisibility?(): void;
  title: string;
  // Argentum: what the section is set to, in its header while folded (argentum/profileSummary.ts).
  value?: string;
}

export default function CollapsibleSection({
  canToggleVisibility = true,
  children,
  headless,
  isContentVisible,
  isOpen,
  mark,
  onContextMenu,
  onToggle,
  onToggleVisibility = () => {},
  title,
  value,
}: CollapsibleSectionProps) {
  const { contentRef, wrapperRef } = useCollapsibleHeight(isOpen);
  const [isHovering, setIsHovering] = useState(false);
  const hoverTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const handleMouseEnter = () => {
    if (!canToggleVisibility) {
      return;
    }
    hoverTimeoutRef.current = setTimeout(() => {
      setIsHovering(true);
    }, 250);
  };

  const handleMouseLeave = () => {
    if (hoverTimeoutRef.current) {
      clearTimeout(hoverTimeoutRef.current);
      hoverTimeoutRef.current = null;
    }
    setIsHovering(false);
  };

  return (
    <div
      className="bg-surface rounded-lg overflow-hidden shrink-0"
      data-ag-headless={headless || undefined}
      onContextMenu={onContextMenu}
    >
      {!headless && (
        <div
          className="w-full px-4 py-3 flex items-center justify-between text-left hover:bg-card-active transition-colors duration-200"
          onClick={onToggle}
          onMouseEnter={handleMouseEnter}
          onMouseLeave={handleMouseLeave}
        >
          {/* RapidRAW 8e84c0aa3: src/components/ui/CollapsibleSection.tsx. A long title ends in an ellipsis. */}
          <div className="flex items-center gap-2 min-w-0">
            <Text variant={TextVariants.title} weight={TextWeights.normal} className="truncate -m-5 p-5">
              {title}
            </Text>
            {mark}
            {canToggleVisibility && (
              <div className="w-6 h-6 flex items-center justify-center">
                <VisibilityToggle
                  className={clsx(
                    'z-10',
                    isHovering || !isContentVisible ? 'opacity-100' : 'opacity-0 pointer-events-none',
                  )}
                  isVisible={isContentVisible}
                  onToggle={onToggleVisibility}
                />
              </div>
            )}
          </div>
          {!isOpen && value && (
            // Clear of the reset button laid over the header's right end.
            <span className="ml-auto min-w-0 truncate pl-3 pr-8 text-xs text-text-secondary">{value}</span>
          )}
          <ChevronDown
            className={clsx('shrink-0 text-accent transition-transform duration-300', { 'rotate-180': isOpen })}
            size={20}
          />
        </div>
      )}
      <div ref={wrapperRef} className="overflow-hidden transition-all duration-300 ease-in-out">
        <div
          className={clsx('px-4 pb-4 transition-opacity duration-300', !isContentVisible && HIDDEN_CONTENT_CLASS)}
          ref={contentRef}
        >
          {children}
        </div>
      </div>
    </div>
  );
}
