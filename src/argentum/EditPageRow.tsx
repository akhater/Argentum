/**
 * The names of the Edit panel's groups, in the row under the tabs: a click
 * shows that group alone (editPages.ts). Ours.
 *
 * Plain buttons, so Tab reaches them and Enter presses them; Alt+1 to 4 are
 * their shortcuts (utils/keyboardUtils.ts).
 */

import clsx from 'clsx';
import EditedDot from './EditedDot';
import type { EditPage } from './editSections';

interface EditPageRowProps {
  label: string;
  pages: ReadonlyArray<{ id: EditPage; title: string; edited?: boolean }>;
  current: EditPage;
  onPick(id: EditPage): void;
}

export default function EditPageRow({ label, pages, current, onPick }: EditPageRowProps) {
  return (
    <nav className="ag-page-row" aria-label={label}>
      {pages.map(({ id, title, edited }) => (
        <button
          key={id}
          type="button"
          className={clsx('ag-page-name', id === current && 'agm-on')}
          aria-current={id === current ? 'page' : undefined}
          onClick={() => onPick(id)}
        >
          {title}
          {edited && <EditedDot />}
        </button>
      ))}
    </nav>
  );
}
