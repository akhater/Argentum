/**
 * What Escape does in the Retouch (AI patch) panel, one step per press.
 *
 * A one-spot patch (a single Clone, Heal, Liquify or Retouch spot) shows as one
 * row: its spot and its container are the same thing to the person. Escape
 * used to drop only the spot there, leaving the row selected, so a second
 * Escape was needed for what looked like one selection.
 */

export type AiPanelEscapeStep = 'stopRename' | 'cancelTask' | 'deselectSubMask' | 'deselectContainer' | null;

export interface AiPanelEscapeState {
  renaming: boolean;
  containerTaskRunning: boolean;
  activeContainerId: string | null;
  activeSubMaskId: string | null;
  /** The active container holds only one Clone/Heal/Liquify/Retouch spot. */
  activeContainerIsStandalone: boolean;
}

// RapidRAW 1a5326422: src/components/panel/right/AIPanel.tsx (Escape in a standalone container)
export function aiPanelEscapeStep(s: AiPanelEscapeState): AiPanelEscapeStep {
  if (s.renaming) return 'stopRename';
  if (s.activeContainerId && s.containerTaskRunning) return 'cancelTask';
  if (s.activeSubMaskId && !s.activeContainerIsStandalone) return 'deselectSubMask';
  if (s.activeContainerId) return 'deselectContainer';
  return null;
}
