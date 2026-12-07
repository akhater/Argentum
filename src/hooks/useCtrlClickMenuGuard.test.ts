// macOS ctrl+click on a thumbnail, the filmstrip or a colour wheel (useCtrlClickMenuGuard.ts).
// RapidRAW 4e17e94d6.
import { describe, expect, it, vi } from 'vitest';
import { createCtrlClickMenuGuard } from './useCtrlClickMenuGuard';

const menuEvent = (ctrlKey: boolean) => ({ ctrlKey, preventDefault: vi.fn(), stopPropagation: vi.fn() });
const clickEvent = () => ({ stopPropagation: vi.fn() });

describe('the ctrl+click menu guard', () => {
  it('turns the menu macOS raises on ctrl+click into the click action, once', () => {
    const onCtrlClick = vi.fn();
    const guard = createCtrlClickMenuGuard(() => onCtrlClick);
    guard.onPointerDownCapture({ button: 0, ctrlKey: true });
    const menu = menuEvent(true);
    guard.onContextMenuCapture(menu);
    expect(menu.preventDefault).toHaveBeenCalled();
    expect(menu.stopPropagation).toHaveBeenCalled();
    expect(onCtrlClick).toHaveBeenCalledTimes(1);

    const click = clickEvent();
    guard.onClickCapture(click);
    expect(click.stopPropagation).toHaveBeenCalled();
    const nextClick = clickEvent();
    guard.onClickCapture(nextClick);
    expect(nextClick.stopPropagation).not.toHaveBeenCalled();
  });

  it('only blocks the menu when no click action is given (colour wheel)', () => {
    const guard = createCtrlClickMenuGuard(() => undefined);
    guard.onPointerDownCapture({ button: 0, ctrlKey: true });
    const menu = menuEvent(true);
    guard.onContextMenuCapture(menu);
    expect(menu.preventDefault).toHaveBeenCalled();
    const click = clickEvent();
    guard.onClickCapture(click);
    expect(click.stopPropagation).not.toHaveBeenCalled();
  });

  it('leaves a real right-click menu alone', () => {
    const onCtrlClick = vi.fn();
    const guard = createCtrlClickMenuGuard(() => onCtrlClick);
    guard.onPointerDownCapture({ button: 2, ctrlKey: false });
    const menu = menuEvent(false);
    guard.onContextMenuCapture(menu);
    expect(menu.preventDefault).not.toHaveBeenCalled();
    expect(onCtrlClick).not.toHaveBeenCalled();
  });

  it('leaves a right-click with ctrl held, and a keyboard menu after a ctrl+click, alone', () => {
    const onCtrlClick = vi.fn();
    const guard = createCtrlClickMenuGuard(() => onCtrlClick);
    guard.onPointerDownCapture({ button: 2, ctrlKey: true });
    const rightWithCtrl = menuEvent(true);
    guard.onContextMenuCapture(rightWithCtrl);
    expect(rightWithCtrl.preventDefault).not.toHaveBeenCalled();

    guard.onPointerDownCapture({ button: 0, ctrlKey: true });
    const keyboardMenu = menuEvent(false);
    guard.onContextMenuCapture(keyboardMenu);
    expect(keyboardMenu.preventDefault).not.toHaveBeenCalled();
    expect(onCtrlClick).not.toHaveBeenCalled();
  });

  it('calls the latest click action', () => {
    let action = vi.fn();
    const first = action;
    const guard = createCtrlClickMenuGuard(() => action);
    action = vi.fn();
    guard.onPointerDownCapture({ button: 0, ctrlKey: true });
    guard.onContextMenuCapture(menuEvent(true));
    expect(first).not.toHaveBeenCalled();
    expect(action).toHaveBeenCalledTimes(1);
  });
});
