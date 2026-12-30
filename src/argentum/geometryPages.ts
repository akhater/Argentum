/**
 * Which group of the Geometry tab shows (editSections.ts GEOMETRY_PAGES). Ours.
 *
 * Kept for the session, as the Edit tab's group is. The group not shown stays
 * mounted and hidden, so the crop overlay, the shortcuts and the tools in
 * progress behave the same on both.
 */

import { useUIStore } from '../store/useUIStore';
import { GEOMETRY_PAGES, type GeometryPage } from './editSections';
import { useEditorLayout } from './layout/editorLayout';

/** Shows the group `id`; a group of one pane shows it open. */
export function openGeometryPage(id: GeometryPage) {
  useUIStore.setState({ geometryPage: id });
  const sections: readonly string[] = GEOMETRY_PAGES.find((page) => page.id === id)!.sections;
  const { panels, changePanels } = useEditorLayout.getState();
  if (sections.length === 1 && panels.folded.includes(sections[0])) {
    changePanels({ folded: panels.folded.filter((pane) => pane !== sections[0]) });
  }
}
