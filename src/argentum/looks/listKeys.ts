/**
 * The keys of a list of looks: the regular list (LooksPanel.tsx) and the
 * external LUT tool's (ProviderLooks.tsx). Ours.
 *
 * Up and Down step through the looks on screen and show each on the photo
 * (the one on shows the photo as it is), Enter puts it on or takes it off as a
 * click does, Esc puts the photo back. The keys used stop here, so the photo
 * does not zoom as well; Left and Right go on to change the photo.
 */

import type { KeyboardEvent } from 'react';
import { useEditorStore } from '../../store/useEditorStore';

export interface KeyedList<L extends { id: string }> {
  /** The looks on screen, in their order: none in a folded group. */
  looks: readonly L[];
  /** The look the arrows are on. */
  cursor: string | null;
  setCursor: (id: string) => void;
  isOn: (look: L) => boolean;
  startPreview: (look: L) => void;
  stopPreview: () => void;
  /** What a click on it does. */
  choose: (look: L) => void;
  /** Esc has something else to do first, so it goes on. */
  escapeElsewhere?: boolean;
}

/** A key on the list itself; one on a control inside it is that control's. */
export function onListKey<L extends { id: string }>(event: KeyboardEvent<HTMLElement>, list: KeyedList<L>) {
  if (event.target !== event.currentTarget || event.altKey || event.ctrlKey || event.metaKey) return;
  const { looks, cursor } = list;
  const used = () => {
    event.preventDefault();
    event.stopPropagation();
  };
  const at = looks.findIndex((l) => l.id === cursor);
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    used();
    if (looks.length === 0) return;
    const step = event.key === 'ArrowDown' ? 1 : -1;
    const next =
      looks[at === -1 ? (step > 0 ? 0 : looks.length - 1) : Math.min(looks.length - 1, Math.max(0, at + step))];
    list.setCursor(next.id);
    [...event.currentTarget.querySelectorAll<HTMLElement>('[data-look]')]
      .find((el) => el.dataset.look === next.id)
      ?.scrollIntoView({ block: 'nearest' });
    if (list.isOn(next)) list.stopPreview();
    else list.startPreview(next);
  } else if (event.key === 'Enter' && at !== -1) {
    used();
    list.choose(looks[at]);
  } else if (event.key === 'Escape' && !list.escapeElsewhere) {
    // Only a preview on screen keeps Esc here; otherwise it does what it does anywhere.
    if (useEditorStore.getState().previewOverride) used();
    list.stopPreview();
  }
}
