/**
 * The Edit panel's row of section names: which sections it lists and what a
 * click on one does to the folds. Ours.
 *
 * The folds are the panel's own (useUIStore `collapsibleSectionsState`, kept in
 * settings as `adjustmentLayout.openSections`), so the row and the section
 * headers always agree. A name opens its section the way Focus Mode opens one
 * (ControlsPanel.tsx `handleToggleSection`), whether or not that mode is on.
 */

/** A section the state does not name is open: Profile, until it is first folded. */
export const isEditSectionOpen = (state: object, id: string): boolean =>
  (state as Record<string, boolean | undefined>)[id] !== false;

/**
 * The folds after a click on `id`'s name: it is open, the other listed sections
 * are folded, and whatever else the state holds (the Looks tab's folds) stays.
 */
export function openedAlone<T extends object>(state: T, listed: readonly string[], id: string): T {
  return { ...state, ...Object.fromEntries(listed.map((section) => [section, section === id])) };
}
