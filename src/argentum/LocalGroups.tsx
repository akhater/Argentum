/** The Masks, Adjust and Retouch names in the Selective tab's head, in place of a title. Ours. */

import { useEditorStore } from '../store/useEditorStore';
import { isTabEdited } from './editedSections';
import { usePhotoStart } from './EditedTabDot';
import EditPageRow from './EditPageRow';
import { useAgTranslation } from './locales';
import { openGroup, useSelectiveGroup, type Group } from './modern/localGroups';
import { isBrushPatch, isUntouched } from './removals';

export default function LocalGroups() {
  const ag = useAgTranslation();
  const photo = usePhotoStart(false);
  const adjustments = useEditorStore((s) => s.adjustments);
  const group = useSelectiveGroup((s) => s.group);
  const removal = !!adjustments.aiPatches?.some((patch) => !isBrushPatch(patch));
  return (
    <EditPageRow<Group>
      label={ag('mwTabLocal')}
      pages={[
        { id: 'masks', title: ag('mwTabMasks'), edited: !!adjustments.masks?.length || removal },
        { id: 'adjust', title: ag('maskAdjust'), edited: !!adjustments.masks?.some((mask) => !isUntouched(mask)) },
        {
          id: 'retouch',
          title: ag('mwTabRetouch'),
          edited: removal || (!!photo && isTabEdited(adjustments, 'retouch', photo)),
        },
      ]}
      current={group}
      onPick={openGroup}
    />
  );
}
