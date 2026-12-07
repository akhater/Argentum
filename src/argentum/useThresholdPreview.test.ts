// The held clipping views go through `previewOverride` only: never saved, the photo never marked
// edited, its thumbnail never touched - all three follow the adjustments, which the view never writes.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const calls = vi.hoisted(() => [] as string[]);
vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string) => {
    calls.push(command);
    return new Promise(() => {});
  },
}));

import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { INITIAL_ADJUSTMENTS } from '../utils/adjustments';
import { flushPendingSave } from './pendingSave';
import { BLACK_POINT, WHITE_POINT, type ThresholdView } from './thresholdSliders';
import { attachThresholdPreview } from './useThresholdPreview';

const PATH = 'C:/photos/a.raf';
type Edit = Record<string, unknown>;
/** The parts of the editor's state the view reads and writes. */
const editor = () => useEditorStore.getState() as unknown as { adjustments: Edit; previewOverride: Edit | null };

/** The slider under the pointer, as the DOM lookup would find it. */
let under: ThresholdView | null = null;

function fire(win: EventTarget, type: string, keys: { ctrlKey?: boolean; metaKey?: boolean } = {}) {
  win.dispatchEvent(Object.assign(new Event(type), { ctrlKey: false, metaKey: false, ...keys }));
}

/** Every store change other than the test's own, by the keys it changed. */
let written: string[][] = [];
let ours = false;
let win: EventTarget;
let detach: () => void;
let unsubscribe: () => void;

beforeEach(() => {
  calls.length = 0;
  written = [];
  under = null;
  useUIStore.setState({ activeView: 'editor' } as never);
  useEditorStore.setState({
    selectedImage: { path: PATH, isReady: true },
    adjustments: { ...INITIAL_ADJUSTMENTS, exposure: 0.5 },
    previewOverride: null,
  } as never);
  unsubscribe = useEditorStore.subscribe((now, before) => {
    const s = now as unknown as Edit;
    const prev = before as unknown as Edit;
    if (!ours) written.push(Object.keys(s).filter((k) => s[k] !== prev[k]));
  });
  win = new EventTarget();
  detach = attachThresholdPreview(win, () => under);
});

afterEach(() => {
  detach();
  unsubscribe();
});

/** A change the test makes, as a slider drag would. */
function drag(change: Record<string, number>) {
  ours = true;
  useEditorStore.setState({ adjustments: { ...editor().adjustments, ...change } } as never);
  ours = false;
}

describe('holding the key while dragging a tone slider', () => {
  it.each([
    ['Exposure', WHITE_POINT],
    ['Highlights', WHITE_POINT],
    ['Whites', WHITE_POINT],
    ['Shadows', BLACK_POINT],
    ['Blacks', BLACK_POINT],
  ] as const)('%s shows its view while held, and only through the override', (_slider, view) => {
    const before = editor().adjustments;
    under = view;
    fire(win, 'pointerdown', { ctrlKey: true });
    expect(editor().previewOverride).toEqual({ ...before, showClipping: view });
    expect(editor().adjustments).toBe(before);

    // The view follows the drag.
    drag({ exposure: 1.25 });
    expect(editor().previewOverride).toEqual({ ...editor().adjustments, showClipping: view });

    fire(win, 'pointerup');
    expect(editor().previewOverride).toBeNull();
    expect(editor().adjustments.showClipping).toBe(before.showClipping);
    // Nothing but the override was written: the edit, and so the save, the edited mark and the
    // thumbnail's cache key, never saw the view.
    expect(written.flat().every((k) => k === 'previewOverride')).toBe(true);
    expect(calls).toEqual([]);
  });

  it('Cmd holds it as well as Ctrl, and letting go mid drag hides it; pressing again brings it back', () => {
    under = WHITE_POINT;
    fire(win, 'pointerdown', { metaKey: true });
    expect(editor().previewOverride?.showClipping).toBe(WHITE_POINT);
    fire(win, 'keyup');
    expect(editor().previewOverride).toBeNull();
    fire(win, 'keydown', { ctrlKey: true });
    expect(editor().previewOverride?.showClipping).toBe(WHITE_POINT);
    fire(win, 'blur');
    expect(editor().previewOverride).toBeNull();
  });

  it('without the key, or on another slider, nothing shows', () => {
    under = BLACK_POINT;
    fire(win, 'pointerdown');
    expect(editor().previewOverride).toBeNull();
    fire(win, 'pointerup');
    under = null;
    fire(win, 'pointerdown', { ctrlKey: true });
    expect(editor().previewOverride).toBeNull();
    expect(written).toEqual([]);
  });

  it('never goes over somebody else’s override, such as before/after', () => {
    const theirs = { mine: true };
    useEditorStore.setState({ previewOverride: theirs } as never);
    under = WHITE_POINT;
    fire(win, 'pointerdown', { ctrlKey: true });
    fire(win, 'pointerup');
    expect(editor().previewOverride).toBe(theirs);
  });

  it('a cancelled pointer (pen or touch) hides it, as letting go does', () => {
    under = WHITE_POINT;
    fire(win, 'pointerdown', { ctrlKey: true });
    expect(editor().previewOverride?.showClipping).toBe(WHITE_POINT);
    fire(win, 'pointercancel');
    expect(editor().previewOverride).toBeNull();
  });

  it('keeps a before/after view set during the hold: neither the drag nor letting go clears it', () => {
    under = WHITE_POINT;
    fire(win, 'pointerdown', { ctrlKey: true });
    const theirs = { mine: true };
    useEditorStore.setState({ previewOverride: theirs } as never);
    drag({ exposure: 2 });
    expect(editor().previewOverride).toBe(theirs);
    fire(win, 'pointerup');
    expect(editor().previewOverride).toBe(theirs);
  });

  it('a save while the view is up writes nothing', () => {
    under = BLACK_POINT;
    fire(win, 'pointerdown', { ctrlKey: true });
    flushPendingSave({ current: { path: PATH, adjustments: { ...INITIAL_ADJUSTMENTS } } });
    expect(calls.filter((c) => c === 'save_metadata_and_update_thumbnail')).toEqual([]);
  });
});
