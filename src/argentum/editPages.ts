/**
 * Which group of the Edit panel shows (editSections.ts EDIT_PAGES). Ours.
 *
 * RAWmakase groups its develop tools the same way, behind a rail of icons; here
 * the names sit in the row under the tabs and take no width from the photo.
 * The code is ours.
 */

import { Panel } from '../components/ui/AppProperties';
import { useUIStore } from '../store/useUIStore';
import { EDIT_PAGES, type EditPage } from './editSections';

/** The groups with something to show: Customise panels can hide every section of one. */
export function pagesShown(sections: readonly string[]) {
  return EDIT_PAGES.filter((page) => page.sections.some((section) => sections.includes(section)));
}

/** The page to show: the one asked for, or the first there is when it has nothing left. */
export function currentPage(asked: EditPage, sections: readonly string[]): EditPage {
  const shown = pagesShown(sections);
  return shown.some((page) => page.id === asked) ? asked : (shown[0]?.id ?? asked);
}

export const pageOf = (section: string): EditPage =>
  EDIT_PAGES.find((page) => (page.sections as readonly string[]).includes(section))?.id ?? EDIT_PAGES[0].id;

/**
 * The folds as picking a page leaves them: a page of one section shows it open,
 * a page of several keeps its own.
 */
export function foldsFor<T extends object>(folds: T, id: EditPage): T {
  const sections: readonly string[] = EDIT_PAGES.find((page) => page.id === id)!.sections;
  return sections.length === 1 ? { ...folds, [sections[0]]: true } : folds;
}

/** Shows the Edit tab on `id`. */
export function openEditPage(id: EditPage) {
  useUIStore.setState((s) => ({ editPage: id, collapsibleSectionsState: foldsFor(s.collapsibleSectionsState, id) }));
  useUIStore.getState().setPanel(Panel.Adjustments);
}

/** The shortcut's action for a page (utils/keyboardUtils.ts `edit_page_*`). */
export const editPageAction = (id: EditPage) => ({
  shouldFire: () => true,
  execute: (e: { preventDefault(): void }) => {
    e.preventDefault();
    openEditPage(id);
  },
});
