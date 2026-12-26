/**
 * The profile new RAW photos from the open photo's camera open with (My
 * Cameras), so that opening with it does not count as an edit
 * (editedSections.ts). Ours.
 */

import { useEffect, useState } from 'react';
import { ag } from './ag';

export function useCameraDefaultProfile(model: string | undefined, isRaw: boolean): string | null {
  const [found, setFound] = useState<{ model: string; file: string | null }>({ model: '', file: null });
  const asked = isRaw ? (model?.trim() ?? '') : '';

  useEffect(() => {
    if (!asked) return;
    let current = true;
    ag('camera_default_profile', { model: asked })
      .then((file) => current && setFound({ model: asked, file: file ?? null }))
      .catch((err) => console.warn('The camera default profile could not be read:', err));
    return () => {
      current = false;
    };
  }, [asked]);

  return asked && found.model === asked ? found.file : null;
}
