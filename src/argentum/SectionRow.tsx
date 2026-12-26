/**
 * The Edit panel's section names, in the row under the tabs: a click opens that
 * section alone and scrolls it to the top (argentum/sectionFolds.ts). Ours.
 *
 * Plain buttons, so Tab reaches them and Enter presses them; Space stays the
 * app's zoom shortcut, as on its other buttons. The names
 * wrap onto further lines when a language needs the room; none is cut short.
 */

import clsx from 'clsx';
import EditedDot from './EditedDot';
import { isEditSectionOpen } from './sectionFolds';

export interface NamedSection {
  id: string;
  title: string;
  edited?: boolean;
}

interface SectionRowProps {
  label: string;
  sections: readonly NamedSection[];
  /** The panel's folds (useUIStore `collapsibleSectionsState`). */
  folds: object;
  onPick(id: string): void;
}

export default function SectionRow({ label, sections, folds, onPick }: SectionRowProps) {
  return (
    <nav className="ag-section-row" aria-label={label}>
      {sections.map(({ id, title, edited }) => {
        const open = isEditSectionOpen(folds, id);
        return (
          <button
            key={id}
            type="button"
            className={clsx('ag-section-name', open && 'agm-on')}
            aria-expanded={open}
            onClick={() => onPick(id)}
          >
            {title}
            {edited && <EditedDot />}
          </button>
        );
      })}
    </nav>
  );
}

/** How long a fold moves (CollapsibleSection's `duration-300`), and a frame or two over. */
const FOLD_MS = 340;

/**
 * Puts `section` at the top of `scroller`, and holds it there while the sections
 * above it fold.
 */
export function scrollToSection(scroller: HTMLElement, section: string) {
  const start = performance.now();
  const follow = (now: number) => {
    const target = scroller.querySelector(`[data-ag-section="${section}"]`);
    if (!target) return;
    scroller.scrollTop += target.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
    if (now - start < FOLD_MS) requestAnimationFrame(follow);
  };
  requestAnimationFrame(follow);
}
