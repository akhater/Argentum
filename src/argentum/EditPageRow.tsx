/**
 * The names of a tab's groups, in the row under the tabs: a click shows that
 * group alone (Edit: editPages.ts; Geometry: geometryPages.ts). Ours.
 *
 * Plain buttons, so Tab reaches them and Enter presses them; Alt+1 to 4 are
 * Edit's shortcuts (utils/keyboardUtils.ts).
 */

import clsx from 'clsx';
import EditedDot from './EditedDot';

interface EditPageRowProps<Id extends string> {
  label: string;
  pages: ReadonlyArray<{ id: Id; title: string; edited?: boolean }>;
  current: Id;
  onPick(id: Id): void;
}

export default function EditPageRow<Id extends string>({ label, pages, current, onPick }: EditPageRowProps<Id>) {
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
