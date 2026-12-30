import { beforeEach, describe, expect, it } from 'vitest';
import { Panel } from '../../components/ui/AppProperties';
import { useUIStore } from '../../store/useUIStore';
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
