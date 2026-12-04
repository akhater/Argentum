// Profile > Rendering lists the five technical renderings; a camera look is put
// on from the Looks tab and shown here by name (RawToneRendering.tsx).
import { describe, expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import type { SelectedImage } from '../components/ui/AppProperties';

vi.mock('./ag', () => ({ ag: vi.fn(() => new Promise(() => {})) }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }));
vi.mock('../hooks/useEditorActions', () => ({ useEditorActions: () => ({ setAdjustments: () => {} }) }));

await import('../i18n');
(await import('./locales')).registerArgentumTranslations();
const { default: RawToneRendering } = await import('./RawToneRendering');
const { useEditorStore } = await import('../store/useEditorStore');

/** The menu as it draws on a RAW whose edit asks for `rendering`. */
function menuFor(rendering: string) {
  const state = {
    selectedImage: { path: '/photos/a.RAF', isRaw: true, isReady: true } as unknown as SelectedImage,
    adjustments: { ...useEditorStore.getState().adjustments, rawToneRendering: rendering },
  };
  // A server render reads the initial state.
  Object.assign(useEditorStore.getInitialState(), state);
  useEditorStore.setState(state);
  const html = renderToStaticMarkup(<RawToneRendering />);
  const options = [...html.matchAll(/<option value="([^"]*)"( selected="")?>([^<]*)<\/option>/g)].map((m) => ({
    value: m[1],
    selected: !!m[2],
    label: m[3],
  }));
  return { html, options };
}

const TECHNICAL = ['default', 'baseCurve', 'autoMatched', 'dngStandard', 'linear'];

describe('Profile > Rendering', () => {
  it('lists the five technical renderings and no camera look', () => {
    const { options } = menuFor('dngStandard');
    expect(options.map((o) => o.value)).toEqual(TECHNICAL);
    expect(options.find((o) => o.selected)?.value).toBe('dngStandard');
  });

  it('shows a Fuji-ish look by name as its value, and says how to take it off', () => {
    const { options, html } = menuFor('fujiLook:Classic Chrome-ish');
    expect(options.map((o) => o.value)).toEqual([...TECHNICAL, 'fujiLook:Classic Chrome-ish']);
    expect(options.find((o) => o.selected)).toMatchObject({ label: 'Classic Chrome-ish' });
    expect(html).toContain('Pick a rendering here to take it off');
    expect(html).not.toContain('disabled=""');
  });

  it('shows Camera Look as its value', () => {
    const { options } = menuFor('cameraLook');
    expect(options.find((o) => o.selected)).toMatchObject({ value: 'cameraLook', label: 'Camera Look' });
  });
});
