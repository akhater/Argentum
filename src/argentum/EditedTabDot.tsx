/** The dot on the Geometry and Local tabs (editedSections.ts says when). Ours. */

import { useEffect, useState } from 'react';
import { Panel } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { cameraAspectCrop } from './cameraAspect';
import EditedDot from './EditedDot';
import { isTabEdited, type EditedTab, type PhotoStart } from './editedSections';
import { ask, type Found } from './lensBuiltin';

const TABS: Partial<Record<Panel, EditedTab[]>> = { [Panel.Crop]: ['crop'], [Panel.Masks]: ['masks', 'retouch'] };

/** What the open RAW's file says of its shape and lens correction, once it has answered. */
function useFileNotes(path: string | undefined, isRaw: boolean): Found | null {
  const [answer, setAnswer] = useState<{ path: string; found: Found }>();
  useEffect(() => {
    if (!path || !isRaw) return;
    ask(path).then(
      (found) => setAnswer({ path, found }),
      (err) => console.warn('Could not ask what the file says of its shape and lens:', err),
    );
  }, [path, isRaw]);
  return answer && answer.path === path ? answer.found : null;
}

/** What the open photo starts as, for the dots; `framed` asks the file too. */
export function usePhotoStart(framed: boolean): PhotoStart | null {
  const image = useEditorStore((s) => s.selectedImage);
  const isRaw = image?.isRaw === true;
  const found = useFileNotes(framed ? image?.path : undefined, isRaw);
  if (!image) return null;
  const size = { width: image.width, height: image.height };
  const aspect = found?.cameraAspect;
  const cameraCrop = aspect ? cameraAspectCrop(size.width, size.height, aspect)?.crop : null;
  const cameraCorrectionOn = found?.correction ? found.defaultOn : undefined;
  return { isRaw, size, cameraCrop, cameraCorrectionOn };
}

export default function EditedTabDot({ panel }: { panel: Panel }) {
  const tabs = TABS[panel];
  const adjustments = useEditorStore((s) => s.adjustments);
  const photo = usePhotoStart(panel === Panel.Crop);
  if (!tabs || !photo) return null;
  return tabs.some((tab) => isTabEdited(adjustments, tab, photo)) ? <EditedDot /> : null;
}
