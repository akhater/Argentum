/** The dot on the Crop and Masks tabs (editedSections.ts says when). Ours. */

import { useEffect, useState } from 'react';
import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { cameraAspectCrop } from './cameraAspect';
import EditedDot from './EditedDot';
import { isTabEdited, type EditedTab } from './editedSections';
import { ask, type Found } from './lensBuiltin';

const TABS: Partial<Record<Panel, EditedTab>> = { [Panel.Crop]: 'crop', [Panel.Masks]: 'masks' };

/** The camera's chosen shape for the open photo, as the file notes it. */
function useCameraAspect(path: string | undefined, isRaw: boolean): Found['cameraAspect'] {
  const [answer, setAnswer] = useState<{ path: string; aspect: Found['cameraAspect'] }>();
  useEffect(() => {
    if (!path || !isRaw) return;
    ask(path).then(
      (found) => setAnswer({ path, aspect: found.cameraAspect }),
      (err) => console.warn('Could not ask for the camera aspect:', err),
    );
  }, [path, isRaw]);
  return answer && answer.path === path ? answer.aspect : null;
}

export default function EditedTabDot({ panel }: { panel: Panel }) {
  const tab = TABS[panel];
  const image = useEditorStore((s) => s.selectedImage);
  const adjustments = useEditorStore((s) => s.adjustments);
  const isRaw = image?.isRaw === true;
  const aspect = useCameraAspect(tab === 'crop' ? image?.path : undefined, isRaw);
  if (!tab || !image) return null;
  const size = { width: image.width, height: image.height };
  const cameraCrop = aspect ? cameraAspectCrop(size.width, size.height, aspect)?.crop : null;
  return isTabEdited(adjustments, tab, { isRaw, size, cameraCrop }) ? <EditedDot /> : null;
}
