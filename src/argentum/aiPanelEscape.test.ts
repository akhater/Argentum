import { describe, expect, it } from 'vitest';
import { aiPanelEscapeStep, type AiPanelEscapeState } from './aiPanelEscape';

const base: AiPanelEscapeState = {
  renaming: false,
  containerTaskRunning: false,
  activeContainerId: 'p1',
  activeSubMaskId: 's1',
  activeContainerIsStandalone: false,
};

describe('aiPanelEscapeStep', () => {
  it('drops a one-spot patch in one press, container and spot together', () => {
    expect(aiPanelEscapeStep({ ...base, activeContainerIsStandalone: true })).toBe('deselectContainer');
  });

  it('still steps out of a spot first in a patch with several', () => {
    expect(aiPanelEscapeStep(base)).toBe('deselectSubMask');
    expect(aiPanelEscapeStep({ ...base, activeSubMaskId: null })).toBe('deselectContainer');
  });

  it('ends a rename or a running task before any deselection', () => {
    expect(aiPanelEscapeStep({ ...base, renaming: true })).toBe('stopRename');
    expect(aiPanelEscapeStep({ ...base, containerTaskRunning: true })).toBe('cancelTask');
  });

  it('does nothing with nothing selected', () => {
    expect(aiPanelEscapeStep({ ...base, activeContainerId: null, activeSubMaskId: null })).toBeNull();
  });
});
