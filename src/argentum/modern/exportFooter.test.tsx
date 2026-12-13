// The left column's pinned Export…: in the editor it waits until the open photo has
// loaded (RAWmakase 36effcf7); in the grid it needs a photo chosen.

import { renderToStaticMarkup } from 'react-dom/server';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';
import { AG_NS } from '../locales';
import en from '../locales/en.json';

vi.mock('@tauri-apps/api/core', () => ({ invoke: () => Promise.resolve() }));

const { ExportFooter } = await import('./LeftColumn');
const { useEditorStore } = await import('../../store/useEditorStore');
const { useLibraryStore } = await import('../../store/useLibraryStore');

/** A store's state, for a server render too (it reads the first state). */
function set<T extends object>(store: { getInitialState(): T; setState(s: Partial<T>): void }, state: Partial<T>) {
  Object.assign(store.getInitialState(), state);
  store.setState(state);
}

function disabled(editing: boolean, { ready = false, selection = [] as string[], active = null as string | null }) {
  set(useEditorStore, { selectedImage: { path: 'a.dng', isReady: ready } as never });
  set(useLibraryStore, { multiSelectedPaths: selection, libraryActivePath: active });
  const tag = renderToStaticMarkup(<ExportFooter editing={editing} />).match(/<button[^>]*>/)?.[0] ?? '';
  return /\sdisabled/.test(tag);
}

beforeAll(async () => {
  await i18n.use(initReactI18next).init({ lng: 'en', resources: { en: { [AG_NS]: en } } });
});

describe('the pinned Export…', () => {
  it('waits in the editor until the open photo has loaded', () => {
    expect(disabled(true, { ready: false })).toBe(true);
    expect(disabled(true, { ready: true })).toBe(false);
  });
  it('needs a photo chosen in the grid', () => {
    expect(disabled(false, {})).toBe(true);
    expect(disabled(false, { selection: ['b.dng'] })).toBe(false);
    expect(disabled(false, { active: 'b.dng' })).toBe(false);
  });
});
