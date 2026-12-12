import { lazy, useEffect, useState } from 'react';
import { LazyDialog } from '../components/modals/LazyDialog';
import { SUPER_RESOLUTION_OPEN_EVENT, type EnhanceRequest } from './superResolution';

const SuperResolutionModal = lazy(() => import('./SuperResolutionModal'));

/**
 * The Enhance window opens by an event, so something must be listening
 * before its code exists. This is that listener: it holds the first request,
 * loads the window on it, and hands it over (the window listens for later
 * requests itself, and the event that woke this one has already passed).
 */
export default function LazySuperResolutionModal({
  onLibraryRefresh,
  onImageSelect,
}: {
  onLibraryRefresh: () => Promise<void>;
  onImageSelect: (path: string) => void;
}) {
  const [first, setFirst] = useState<EnhanceRequest | null>(null);

  useEffect(() => {
    const handleOpen = (event: Event) => {
      const request = (event as CustomEvent<EnhanceRequest>).detail;
      if (request?.paths?.length) setFirst((current) => current ?? request);
    };
    window.addEventListener(SUPER_RESOLUTION_OPEN_EVENT, handleOpen);
    return () => window.removeEventListener(SUPER_RESOLUTION_OPEN_EVENT, handleOpen);
  }, []);

  return (
    <LazyDialog isOpen={first !== null} onClose={() => setFirst(null)}>
      <SuperResolutionModal
        initialRequest={first ?? undefined}
        onImageSelect={onImageSelect}
        onLibraryRefresh={onLibraryRefresh}
      />
    </LazyDialog>
  );
}
