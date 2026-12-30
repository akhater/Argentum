/**
 * The Local tab's two groups: Masks (areas) and Retouch (brushes). Each is its
 * own panel as before, so the keys and the canvas do not change; the tab goes
 * back to the one last shown, for the session. Ours.
 */

import { Panel } from '../../components/ui/AppProperties';
import { useUIStore } from '../../store/useUIStore';

let last: Panel = Panel.Masks;

useUIStore.subscribe((state) => {
  if (state.activePanel === Panel.Masks || state.activePanel === Panel.Ai) last = state.activePanel;
});

export const localPanel = (): Panel => last;
