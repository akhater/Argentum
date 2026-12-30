/** The dot on the Geometry and Local tabs (editedSections.ts says when). Ours. */

import { useEffect, useState } from 'react';
import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { cameraAspectCrop } from './cameraAspect';
import EditedDot from './EditedDot';
import { isTabEdited, type EditedTab, type PhotoStart } from './editedSections';
import { ask, type Found } from './lensBuiltin';

const TABS: Partial<Record<Panel, EditedTab[]>> = { [Panel.Crop]: ['crop'], [Panel.Masks]: ['masks', 'retouch'] };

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

/** What the open photo starts as, for the dots; `framed` asks for the camera's shape too. */
export function usePhotoStart(framed: boolean): PhotoStart | null {
  const image = useEditorStore((s) => s.selectedImage);
  const isRaw = image?.isRaw === true;
  const aspect = useCameraAspect(framed ? image?.path : undefined, isRaw);
  if (!image) return null;
  const size = { width: image.width, height: image.height };
  const cameraCrop = aspect ? cameraAspectCrop(size.width, size.height, aspect)?.crop : null;
  return { isRaw, size, cameraCrop };
}

export default function EditedTabDot({ panel }: { panel: Panel }) {
  const tabs = TABS[panel];
  const adjustments = useEditorStore((s) => s.adjustments);
  const photo = usePhotoStart(panel === Panel.Crop);
  if (!tabs || !photo) return null;
  return tabs.some((tab) => isTabEdited(adjustments, tab, photo)) ? <EditedDot /> : null;
}
