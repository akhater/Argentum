// Tagging by hand from the right-click menu. No DOM in tests, so this renders the markup.
import { describe, expect, it, vi } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }));
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: (key: string) => key }) }));

const { default: TaggingSubMenu } = await import('./TaggingSubMenu');

describe('the Tagging menu', () => {
  it("shows the photo's tags and a field to add one, and no quick tags", () => {
    const markup = renderToStaticMarkup(
      <TaggingSubMenu
        paths={['/photos/a.CR3']}
        initialTags={[{ tag: 'harbour', isUser: true }]}
        onTagsChanged={() => {}}
        appSettings={{ taggingShortcuts: ['portrait'] }}
        hideContextMenu={() => {}}
      />,
    );
    expect(markup).toContain('harbour');
    expect(markup).toContain('menus.tagging.placeholder');
    expect(markup).not.toContain('portrait');
  });
});
