import { beforeEach, describe, expect, it } from 'vitest';
import { Panel } from '../../components/ui/AppProperties';
import { useUIStore } from '../../store/useUIStore';
import { useEditorStore } from '../../store/useEditorStore';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../../utils/adjustments';
import { openGroup, openSelective, pickByHand, useSelectiveGroup } from './localGroups';
import { RIGHT_TABS, tabOf } from './panels';

const brush = { id: 'b', subMasks: [{ id: 'bs', type: 'heal' }] };
const removal = { id: 'r', subMasks: [{ id: 'rs', type: 'radial' }] };
const mask = { id: 'm', subMasks: [{ id: 'ms', type: 'radial' }] };
const edit = { ...INITIAL_ADJUSTMENTS, masks: [mask], aiPatches: [brush, removal] } as unknown as Adjustments;

const editor = () => useEditorStore.getState();
const shown = () => [useSelectiveGroup.getState().group, useUIStore.getState().activePanel];
const picked = () => [editor().activeMaskContainerId, editor().activeAiPatchContainerId];

beforeEach(() => {
  useEditorStore.setState({
    adjustments: edit,
    activeMaskContainerId: null,
    activeMaskId: null,
    activeAiPatchContainerId: null,
    activeAiSubMaskId: null,
  });
  useSelectiveGroup.setState({ group: 'masks' });
  useUIStore.getState().setPanel(Panel.Masks);
});

describe('the Selective tab', () => {
  it('is one tab, shown for both of its panels', () => {
    expect(RIGHT_TABS.filter((tab) => tab.panel === Panel.Masks || tab.panel === Panel.Ai)).toHaveLength(1);
    expect(tabOf(Panel.Ai)).toBe(Panel.Masks);
    expect(tabOf(Panel.Masks)).toBe(Panel.Masks);
  });

  it('opens on the group last shown, after another tab', () => {
    openGroup('adjust');
    useUIStore.getState().setPanel(Panel.Adjustments);
    openSelective();
    expect(shown()).toEqual(['adjust', Panel.Masks]);
    openGroup('retouch');
    useUIStore.getState().setPanel(Panel.Crop);
    openSelective();
    expect(shown()).toEqual(['retouch', Panel.Ai]);
  });
});

describe('moving between the three groups', () => {
  it('keeps the picked mask, and lets go of its part in Adjust', () => {
    useEditorStore.setState({ activeMaskContainerId: 'm', activeMaskId: 'ms' });
    openGroup('adjust');
    expect(picked()).toEqual(['m', null]);
    expect(editor().activeMaskId).toBeNull();
    openGroup('retouch');
    expect([shown(), picked()]).toEqual([
      ['retouch', Panel.Masks],
      ['m', null],
    ]);
  });

  it('keeps a picked removal, on the panel that edits it', () => {
    useEditorStore.setState({ activeAiPatchContainerId: 'r' });
    openGroup('retouch');
    expect([shown(), picked()]).toEqual([
      ['retouch', Panel.Ai],
      [null, 'r'],
    ]);
    openGroup('masks');
    expect([shown(), picked()]).toEqual([
      ['masks', Panel.Ai],
      [null, 'r'],
    ]);
  });

  it('lets go of a by-hand edit on leaving Retouch', () => {
    pickByHand('b');
    openGroup('retouch');
    expect([shown(), picked()]).toEqual([
      ['retouch', Panel.Ai],
      [null, 'b'],
    ]);
    openGroup('masks');
    expect([shown(), picked()]).toEqual([
      ['masks', Panel.Masks],
      [null, null],
    ]);
  });

  it('picks a by-hand edit in place of a selection, on the panel that paints it', () => {
    openGroup('retouch');
    useEditorStore.setState({ activeMaskContainerId: 'm' });
    pickByHand('b');
    expect([shown(), picked()]).toEqual([
      ['retouch', Panel.Ai],
      [null, 'b'],
    ]);
  });
});

describe('a selected row that Undo or Redo moves between the two lists', () => {
  const row = { id: 'r', subMasks: [{ type: 'radial' }] };
  const asMask = { ...INITIAL_ADJUSTMENTS, masks: [row], aiPatches: [] } as unknown as Adjustments;
  const asRemoval = { ...INITIAL_ADJUSTMENTS, masks: [], aiPatches: [row] } as unknown as Adjustments;

  it('stays selected in the group shown, whichever it becomes', () => {
    useSelectiveGroup.setState({ group: 'retouch' });
    useEditorStore.setState({ adjustments: asRemoval, activeAiPatchContainerId: 'r', activeMaskContainerId: null });
    useUIStore.getState().setPanel(Panel.Ai);
    useEditorStore.setState({ adjustments: asMask });
    expect([...shown(), editor().activeMaskContainerId]).toEqual(['retouch', Panel.Masks, 'r']);
    useEditorStore.setState({ adjustments: asRemoval });
    expect([...shown(), editor().activeAiPatchContainerId]).toEqual(['retouch', Panel.Ai, 'r']);
  });

  it('goes back to the Masks panel when the removal is gone', () => {
    useEditorStore.setState({ adjustments: asRemoval, activeAiPatchContainerId: 'r', activeMaskContainerId: null });
    useUIStore.getState().setPanel(Panel.Ai);
    useEditorStore.setState({ adjustments: { ...INITIAL_ADJUSTMENTS, masks: [], aiPatches: [] } as Adjustments });
    expect(useUIStore.getState().activePanel).toBe(Panel.Masks);
  });
});
