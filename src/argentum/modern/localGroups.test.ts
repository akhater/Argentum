import { beforeEach, describe, expect, it } from 'vitest';
import { Panel } from '../../components/ui/AppProperties';
import { useUIStore } from '../../store/useUIStore';
import { useEditorStore } from '../../store/useEditorStore';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../../utils/adjustments';
import { localPanel } from './localGroups';
import { RIGHT_TABS, tabOf } from './panels';

describe('the Local tab', () => {
  beforeEach(() => useUIStore.getState().setPanel(Panel.Masks));

  it('is one tab, shown for both of its groups', () => {
    expect(RIGHT_TABS.filter((tab) => tab.panel === Panel.Masks || tab.panel === Panel.Ai)).toHaveLength(1);
    expect(tabOf(Panel.Ai)).toBe(Panel.Masks);
    expect(tabOf(Panel.Masks)).toBe(Panel.Masks);
    expect(tabOf(Panel.Crop)).toBe(Panel.Crop);
  });

  it('opens on the group last shown, after another tab', () => {
    useUIStore.getState().setPanel(Panel.Ai);
    useUIStore.getState().setPanel(Panel.Adjustments);
    expect(localPanel()).toBe(Panel.Ai);
    useUIStore.getState().setUI({ activePanel: Panel.Masks });
    expect(localPanel()).toBe(Panel.Masks);
  });
});

describe('a selected row that Undo or Redo moves between the two lists', () => {
  const row = { id: 'r', subMasks: [{ type: 'radial' }] };
  const asMask = { ...INITIAL_ADJUSTMENTS, masks: [row], aiPatches: [] } as unknown as Adjustments;
  const asRemoval = { ...INITIAL_ADJUSTMENTS, masks: [], aiPatches: [row] } as unknown as Adjustments;
  const editor = () => useEditorStore.getState();

  it('stays selected in the Masks group, whichever it becomes', () => {
    useEditorStore.setState({ adjustments: asRemoval, activeAiPatchContainerId: 'r', activeMaskContainerId: null });
    useUIStore.getState().setPanel(Panel.Ai);
    useEditorStore.setState({ adjustments: asMask });
    expect([useUIStore.getState().activePanel, editor().activeMaskContainerId]).toEqual([Panel.Masks, 'r']);
    useEditorStore.setState({ adjustments: asRemoval });
    expect([useUIStore.getState().activePanel, editor().activeAiPatchContainerId]).toEqual([Panel.Ai, 'r']);
  });

  it('goes back to the Masks list when the removal is gone', () => {
    useEditorStore.setState({ adjustments: asRemoval, activeAiPatchContainerId: 'r', activeMaskContainerId: null });
    useUIStore.getState().setPanel(Panel.Ai);
    useEditorStore.setState({ adjustments: { ...INITIAL_ADJUSTMENTS, masks: [], aiPatches: [] } as Adjustments });
    expect(useUIStore.getState().activePanel).toBe(Panel.Masks);
  });
});
