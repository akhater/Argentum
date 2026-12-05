/**
 * Each open dialog counts itself, so the app's shortcuts wait while any dialog is up.
 *
 * The shortcuts used to check a list of the dialogs' open flags. A dialog not
 * on the list (HDR, Focus Stack, Configure Preset, whose open state lives in
 * its own component) let every shortcut through: Delete, the arrows, ratings
 * and Escape acted on the photos behind it. A dialog now registers itself
 * while open, and nothing needs listing.
 */

import { useEffect } from 'react';
import { useUIStore } from '../store/useUIStore';

// RapidRAW 8e84c0aa3: src/store/useUIStore.ts `countModal`
export const countModal = (change: number) =>
  useUIStore.setState((state) => ({ openModals: Math.max(0, state.openModals + change) }));

/** Counts the calling dialog as open while `isOpen` is true. */
// RapidRAW 8e84c0aa3: src/store/useUIStore.ts `useModalGate`
export function useModalGate(isOpen: boolean): void {
  useEffect(() => {
    if (!isOpen) return;
    countModal(1);
    return () => countModal(-1);
  }, [isOpen]);
}

/** True while a dialog is open: the window's shortcuts leave keys to it. */
export const dialogHasKeys = (openModals: number): boolean => openModals > 0;
