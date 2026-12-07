import { type MouseEvent, type PointerEvent, useMemo, useRef } from 'react';

// RapidRAW 4e17e94d6: src/hooks/useCtrlClickMenuGuard.ts, split so the logic is testable without a DOM.
// macOS turns ctrl+click into a right-click, so ctrl-drag gestures would also open a context menu.
// Pass onCtrlClick to run the ctrl+click action on that press instead; a click that may follow is skipped.
// On Windows and Linux a ctrl+click raises no contextmenu event, so nothing here runs there.

type PressEvent = Pick<PointerEvent, 'button' | 'ctrlKey'>;
type MenuEvent = Pick<MouseEvent, 'ctrlKey' | 'preventDefault' | 'stopPropagation'>;
type ClickEvent = Pick<MouseEvent, 'stopPropagation'>;

export function createCtrlClickMenuGuard(getOnCtrlClick: () => ((e: MouseEvent) => void) | undefined) {
  let isCtrlPress = false;
  let skipClick = false;

  return {
    onPointerDownCapture(e: PressEvent) {
      isCtrlPress = e.button === 0 && e.ctrlKey;
      skipClick = false;
    },
    onContextMenuCapture(e: MenuEvent) {
      // Also require ctrl on the menu event itself, so a keyboard-opened menu after a plain ctrl+click isn't swallowed.
      if (!isCtrlPress || !e.ctrlKey) return;
      isCtrlPress = false;
      e.preventDefault();
      e.stopPropagation();
      const onCtrlClick = getOnCtrlClick();
      if (onCtrlClick) {
        onCtrlClick(e as MouseEvent);
        skipClick = true;
      }
    },
    onClickCapture(e: ClickEvent) {
      if (!skipClick) return;
      skipClick = false;
      e.stopPropagation();
    },
  };
}

export function useCtrlClickMenuGuard(onCtrlClick?: (e: MouseEvent) => void) {
  const onCtrlClickRef = useRef(onCtrlClick);
  onCtrlClickRef.current = onCtrlClick;
  return useMemo(() => createCtrlClickMenuGuard(() => onCtrlClickRef.current), []);
}
