/** The mark beside an edited section's name (editedSections.ts). Ours. */

import { useAgTranslation } from './locales';

export default function EditedDot() {
  const t = useAgTranslation();
  return <span className="ag-edited-dot" role="img" aria-label={t('sectionEdited')} />;
}
