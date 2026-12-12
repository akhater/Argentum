// The top bar's Enhance…: what it works on, when it can be pressed, and its icon-only width.

import { renderToStaticMarkup } from 'react-dom/server';
import { beforeAll, describe, expect, it, vi } from 'vitest';
import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';
import { AG_NS } from '../locales';
import en from '../locales/en.json';
import { enhanceTargets } from '../superResolution';

vi.mock('@tauri-apps/api/core', () => ({ invoke: () => Promise.resolve() }));

const { default: EnhanceButton } = await import('./EnhanceButton');
const { useEditorStore } = await import('../../store/useEditorStore');
const { useLibraryStore } = await import('../../store/useLibraryStore');
const { useSettingsStore } = await import('../../store/useSettingsStore');

/** A store's state, for a server render too (it reads the first state). */
function set<T extends object>(store: { getInitialState(): T; setState(s: Partial<T>): void }, state: Partial<T>) {
  Object.assign(store.getInitialState(), state);
  store.setState(state);
}

function render(
  editing: boolean,
  { photo, selection = [], aiFree = false }: { photo?: string; selection?: string[]; aiFree?: boolean },
) {
  set(useEditorStore, { selectedImage: photo ? ({ path: photo, isReady: true } as never) : null });
  set(useLibraryStore, { multiSelectedPaths: selection });
  set(useSettingsStore, { appSettings: (aiFree ? { aiProvider: 'ai-free' } : {}) as never });
  return renderToStaticMarkup(<EnhanceButton editing={editing} />);
}

const buttonTag = (html: string) => html.match(/<button[^>]*>/)?.[0] ?? '';

beforeAll(async () => {
  await i18n.use(initReactI18next).init({ lng: 'en', resources: { en: { [AG_NS]: en } } });
});

describe('enhanceTargets', () => {
  it('takes the open photo, whatever the grid has selected', () => {
    expect(enhanceTargets('a.dng', ['b.dng', 'c.dng'])).toEqual(['a.dng']);
  });
  it('takes every photo selected in the grid when none is open', () => {
    expect(enhanceTargets(null, ['b.dng', 'c.dng'])).toEqual(['b.dng', 'c.dng']);
    expect(enhanceTargets(undefined, ['b.dng'])).toEqual(['b.dng']);
  });
  it('takes nothing when the grid has nothing selected', () => {
    expect(enhanceTargets(null, [])).toEqual([]);
  });
});

describe('Enhance… on the top bar', () => {
  it('works on the selection in the grid and says how many', () => {
    const tag = buttonTag(render(false, { selection: ['a.dng', 'b.dng', 'c.dng'] }));
    expect(tag).not.toMatch(/disabled/);
    expect(tag).toContain('Enhance the 3 selected photos');
    expect(tag).toContain(`aria-label="${en.mwEnhance}"`);
  });
  it('works on the open photo, not the grid selection', () => {
    const tag = buttonTag(render(true, { photo: 'a.dng', selection: ['b.dng', 'c.dng'] }));
    expect(tag).not.toMatch(/disabled/);
    expect(tag).toContain(en.mwEnhanceTipOne);
  });
  it('is greyed with nothing selected', () => {
    expect(buttonTag(render(false, {}))).toMatch(/disabled/);
  });
  it('stays in AI-Free mode, where Denoise needs no AI', () => {
    expect(buttonTag(render(false, { selection: ['a.dng'], aiFree: true }))).not.toMatch(/disabled/);
  });
  it('keeps its name in the label that hides below 1200 px', () => {
    expect(render(false, { selection: ['a.dng'] })).toContain(`<span class="agm-lbl">${en.mwEnhance}</span>`);
  });
});

describe('the top bar below 1200 px', () => {
  // The stylesheet's text. Vitest hands a ?raw CSS import over empty, so it is read from disk;
  // the module name is built so the browser-only types need no Node declarations.
  let css = '';
  beforeAll(async () => {
    const fs: { readFileSync(file: URL, encoding: 'utf8'): string } = await import(/* @vite-ignore */ 'node:' + 'fs');
    css = fs.readFileSync(new URL('./modern.css', import.meta.url), 'utf8');
  });
  it('shows icons only: the name beside each icon hides', () => {
    expect(css).toMatch(/@media \(max-width: 1199px\) \{\s*\.agm-top \.agm-lbl \{\s*display: none;/);
  });
  it('shortens the thumbnail-size slider below 1024 px', () => {
    expect(css).toMatch(/@media \(max-width: 1023px\) \{\s*\.agm-top \.agm-size \{\s*width: 60px;/);
  });
});
