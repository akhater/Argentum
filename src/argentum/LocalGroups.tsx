/** The Masks and Retouch names in the Local tab's head, in place of a title. Ours. */

import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { isTabEdited } from './editedSections';
import { usePhotoStart } from './EditedTabDot';
import EditPageRow from './EditPageRow';
import { useAgTranslation } from './locales';

export default function LocalGroups() {
  const ag = useAgTranslation();
  const photo = usePhotoStart(false);
  const adjustments = useEditorStore((s) => s.adjustments);
  const panel = useUIStore((s) => s.activePanel);
  const setPanel = useUIStore((s) => s.setPanel);
  return (
    <EditPageRow<'masks' | 'retouch'>
      label={ag('mwTabLocal')}
      pages={[
        { id: 'masks', title: ag('mwTabMasks'), edited: !!photo && isTabEdited(adjustments, 'masks', photo) },
        { id: 'retouch', title: ag('mwTabRetouch'), edited: !!photo && isTabEdited(adjustments, 'retouch', photo) },
      ]}
      current={panel === Panel.Ai ? 'retouch' : 'masks'}
      onPick={(id) => setPanel(id === 'retouch' ? Panel.Ai : Panel.Masks)}
    />
  );
}
