// Retouch > On a selection: the fill is picked before Remove runs (argentum/RemoveSelection.tsx).

import { isValidElement, type ReactElement, type ReactNode } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Mask } from '../components/panel/right/Masks';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../utils/adjustments';
import type { AreaItem } from './removals';

const sent: { useFastInpaint: boolean; prompt: string }[] = [];
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (_name: string, args: { useFastInpaint: boolean; patchDefinition: { prompt: string } }) => {
    sent.push({ useFastInpaint: args.useFastInpaint, prompt: args.patchDefinition.prompt });
    return '{}';
  }),
}));

const { default: RemoveSelection } = await import('./RemoveSelection');
const { default: RemoveControls } = await import('./RemoveControls');
const { useEditorStore } = await import('../store/useEditorStore');
const { useSettingsStore } = await import('../store/useSettingsStore');
await import('./historyOnRelease');

const row = {
  id: 'm',
  name: 'Mask 1',
  invert: false,
  visible: true,
  subMasks: [{ id: 's', type: Mask.Radial, parameters: {} }],
} as unknown as AreaItem;
const before = { ...INITIAL_ADJUSTMENTS, masks: [row], aiPatches: [] } as unknown as Adjustments;

/** Both the server render and the click read the same state. */
const set = <T extends object>(store: { getInitialState(): T; setState(s: Partial<T>): void }, state: Partial<T>) => {
  Object.assign(store.getInitialState(), state);
  store.setState(state);
};
const service = (connected: boolean) => {
  set(useEditorStore, { isAIConnectorConnected: connected });
  set(useSettingsStore, { appSettings: { aiProvider: connected ? 'ai-connector' : 'cpu' } as never });
};

type Props = {
  children?: ReactNode;
  basic?: boolean;
  prompt?: string;
  remove?: unknown;
  onPick?(basic: boolean): void;
  onPrompt?(words: string): void;
  onClick?(): void;
  'data-ag-remove'?: boolean;
};
const find = (node: ReactNode, match: (props: Props) => boolean): Props | undefined => {
  if (Array.isArray(node)) return node.map((child) => find(child, match)).find(Boolean);
  if (!isValidElement(node)) return undefined;
  const props = node.props as Props;
  return match(props) ? props : find(props.children, match);
};

const controls = (tree: ReactElement) => find(tree, (p) => !!p.remove)!;

/** Press Remove, after picking the described fill and typing its words when given. */
function pressRemove(words?: string) {
  const Probe = () => {
    const selection = RemoveSelection({ row }) as ReactElement;
    const passed = controls(selection);
    const inner = RemoveControls(passed as unknown as Parameters<typeof RemoveControls>[0]) as ReactElement;
    const choice = find(inner, (p) => !!p.onPick)!;
    // A change during a server render renders again, as a click would.
    if (words !== undefined && choice.basic) choice.onPick!(false);
    else if (words !== undefined && choice.prompt !== words) choice.onPrompt!(words);
    else find(inner, (p) => p['data-ag-remove'] !== undefined)!.onClick!();
    return null;
  };
  renderToStaticMarkup(<Probe />);
}

const html = () => renderToStaticMarkup(<RemoveSelection row={row} />);
const radios = (markup: string) => markup.match(/<input type="radio"[^>]*>/g)!;

describe('the fill picked before Remove', () => {
  beforeEach(() => {
    sent.length = 0;
    useEditorStore.getState().resetHistory(before);
    set(useEditorStore, {
      adjustments: before,
      history: useEditorStore.getState().history,
      selectedImage: { path: '/photos/a.CR3', isReady: true } as never,
    });
    service(true);
  });

  it('shows both fills above Remove, the surroundings picked', () => {
    const markup = html();
    const [surroundings, described] = radios(markup);
    expect(surroundings).toContain('checked');
    expect(described).not.toContain('checked');
    expect(described).not.toContain('disabled');
    expect(markup.indexOf('type="radio"')).toBeLessThan(markup.indexOf('data-ag-remove'));
    expect(markup).not.toContain('type="text"');
  });

  it('greys the described fill without an AI service and says why', () => {
    service(false);
    const [, described] = radios(html());
    expect(described).toContain('disabled');
    expect(html()).toContain('selectiveNoDescribe');
  });

  it('has no status line or sentence while the service is ready', () => {
    for (const connected of [true, false]) {
      service(connected);
      if (!connected) set(useSettingsStore, { appSettings: { aiProvider: 'cpu' } as never });
      expect(html()).not.toContain('editor.ai.connection');
      expect(html()).not.toContain('InpaintDesc');
    }
  });

  it('says so when the chosen AI service is missing', () => {
    set(useEditorStore, { isAIConnectorConnected: false });
    expect(html()).toContain('editor.ai.connection.notDetected');
  });

  it('runs the built-in fill on one press, in one History step', async () => {
    pressRemove();
    await vi.waitFor(() => expect(useEditorStore.getState().adjustments.aiPatches[0]?.patchData).toEqual({}));
    expect(sent).toEqual([{ useFastInpaint: true, prompt: '' }]);
    expect(useEditorStore.getState().history).toHaveLength(2);
    useEditorStore.getState().undo();
    expect(useEditorStore.getState().adjustments.aiPatches).toEqual([]);
  });

  it('runs the described fill when picked, in one History step', async () => {
    pressRemove('a bench');
    await vi.waitFor(() => expect(useEditorStore.getState().adjustments.aiPatches[0]?.patchData).toEqual({}));
    expect(sent).toEqual([{ useFastInpaint: false, prompt: 'a bench' }]);
    expect(useEditorStore.getState().history).toHaveLength(2);
  });

  it('keeps the words for a selection not drawn yet, without running', () => {
    const undrawn = { ...row, subMasks: [{ ...row.subMasks[0], parameters: { isInitialDraw: true } }] };
    const drawn = row.subMasks;
    row.subMasks = undrawn.subMasks;
    useEditorStore.getState().resetHistory({ ...before, masks: [undrawn] });
    set(useEditorStore, { adjustments: useEditorStore.getState().adjustments });
    pressRemove('a bench');
    row.subMasks = drawn;
    expect(sent).toEqual([]);
    expect(useEditorStore.getState().adjustments.aiPatches[0].prompt).toBe('a bench');
    expect(useEditorStore.getState().history).toHaveLength(2);
  });
});
