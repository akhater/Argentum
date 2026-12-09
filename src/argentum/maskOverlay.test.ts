// The mask overlay is the user's own toggle (RAWmakase 3fc76cae1): a slider hides it
// only while dragged (ImageCanvas's maskOpacity), never turns it off.
import { beforeEach, describe, expect, it } from 'vitest';
import { useEditorStore } from '../store/useEditorStore';
import { KEYBIND_DEFINITIONS } from '../utils/keyboardUtils';
import { useMaskOverlay } from './maskOverlay';

const shown = () => useMaskOverlay.getState().shown;
const pressO = () => useMaskOverlay.getState().toggle();
const select = (container: string | null, component: string | null = null) =>
  useEditorStore.setState({ activeMaskContainerId: container, activeMaskId: component });

describe('mask overlay', () => {
  beforeEach(() => {
    select('a');
    useMaskOverlay.setState({ shown: true });
  });

  it('stays shown after a slider is dragged and released', () => {
    useEditorStore.setState({ isSliderDragging: true });
    useEditorStore.setState({ isSliderDragging: false });
    expect(shown()).toBe(true);
  });

  it('is turned off and on with O only', () => {
    pressO();
    expect(shown()).toBe(false);
    useEditorStore.setState({ isSliderDragging: true });
    useEditorStore.setState({ isSliderDragging: false });
    expect(shown()).toBe(false);
    pressO();
    expect(shown()).toBe(true);
  });

  it('turned off with O stays off for the next mask or component', () => {
    pressO();
    select('b');
    expect(shown()).toBe(false);
    select('b', 'b1');
    expect(shown()).toBe(false);
    pressO();
    expect(shown()).toBe(true);
  });

  it('is O in the shortcuts list, which no other shortcut takes', () => {
    const def = KEYBIND_DEFINITIONS.find((d) => d.action === 'toggle_mask_overlay');
    expect(def?.defaultCombo).toEqual(['KeyO']);
    expect(def?.section).toBe('view');
    const others = KEYBIND_DEFINITIONS.filter((d) => d !== def && d.defaultCombo.join('+') === 'KeyO');
    expect(others).toEqual([]);
  });
});
