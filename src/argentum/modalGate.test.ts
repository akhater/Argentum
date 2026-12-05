import { beforeEach, describe, expect, it } from 'vitest';
import { countModal, dialogHasKeys } from './modalGate';
import { useUIStore } from '../store/useUIStore';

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
});
