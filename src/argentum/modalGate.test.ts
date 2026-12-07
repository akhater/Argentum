import { beforeEach, describe, expect, it } from 'vitest';
import { countModal, dialogHasKeys } from './modalGate';
import { useUIStore } from '../store/useUIStore';

// Every component's text, as Vite reads it.
const sources = import.meta.glob(['../**/*.tsx', '!../**/*.test.tsx'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** Full-screen layers that are not dialogs, each with its reason. */
const NOT_DIALOGS: Record<string, string> = {
  // A transparent shield that keeps the drag cursor while a handle is dragged.
  '../components/ui/DepthRangePicker.tsx': 'drag cursor shield',
};

describe('modal gate', () => {
  beforeEach(() => useUIStore.setState({ openModals: 0 }));

  it('holds the shortcuts while any dialog is open', () => {
    countModal(1);
    countModal(1);
    countModal(-1);
    expect(dialogHasKeys(useUIStore.getState().openModals)).toBe(true);
    countModal(-1);
    expect(dialogHasKeys(useUIStore.getState().openModals)).toBe(false);
  });

  it('never counts below zero', () => {
    countModal(-1);
    expect(useUIStore.getState().openModals).toBe(0);
  });

  // A full-screen dialog that does not count itself lets ratings, arrows,
  // Delete and Escape act on the photos behind it.
  it('is called by every full-screen dialog', () => {
    const overlays = Object.keys(sources).filter((path) => sources[path].includes('fixed inset-0'));
    expect(overlays.length).toBeGreaterThan(10);
    const ungated = overlays.filter((path) => !(path in NOT_DIALOGS) && !sources[path].includes('useModalGate('));
    expect(ungated).toEqual([]);
  });

  it('lists only layers that still exist', () => {
    for (const path of Object.keys(NOT_DIALOGS)) expect(sources[path]).toContain('fixed inset-0');
  });
});
