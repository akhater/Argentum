// Esc and right-click in the editor first put away a picker on the photo (RapidRAW 4d52ecd4).

import { beforeEach, describe, expect, it } from 'vitest';
import { cancelCanvasTool, useEditorStore } from './useEditorStore';

const pickersOff = {
  isWbPickerActive: false,
  isRelightPickerActive: false,
  activeCenterMarker: null,
  isStraightenActive: false,
};

const pickers = () => {
  const { isWbPickerActive, isRelightPickerActive, activeCenterMarker, isStraightenActive } = useEditorStore.getState();
  return { isWbPickerActive, isRelightPickerActive, activeCenterMarker, isStraightenActive };
};

describe('cancelCanvasTool', () => {
  beforeEach(() => useEditorStore.setState(pickersOff));

  it('puts away each picker and says one was on', () => {
    for (const on of [
      { isWbPickerActive: true },
      { isRelightPickerActive: true },
      { activeCenterMarker: 'vignette' as const },
      { activeCenterMarker: 'centre' as const },
      { isStraightenActive: true },
    ]) {
      useEditorStore.setState({ ...pickersOff, ...on });
      expect(cancelCanvasTool()).toBe(true);
      expect(pickers()).toEqual(pickersOff);
    }
  });

  it('says none was on and changes nothing, so Esc goes on to leave the editor', () => {
    const before = useEditorStore.getState();
    expect(cancelCanvasTool()).toBe(false);
    expect(useEditorStore.getState()).toBe(before);
  });
});
