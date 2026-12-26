import { describe, expect, it } from 'vitest';
import { renderToStaticMarkup } from 'react-dom/server';
import { KEYBIND_DEFINITIONS } from '../utils/keyboardUtils';
import EditPageRow from './EditPageRow';
import { currentPage, foldsFor, pageOf, pagesShown } from './editPages';
import { EDIT_PAGES, EDIT_SECTION_KEYS } from './editSections';

const ALL = ['profile', 'basic', 'curves', 'color', 'details', 'effects'];

describe("the Edit panel's groups", () => {
  it('put every section on exactly one', () => {
    const placed = EDIT_PAGES.flatMap((page): readonly string[] => page.sections);
    expect([...placed].sort()).toEqual(['profile', ...Object.keys(EDIT_SECTION_KEYS)].sort());
    expect(pageOf('curves')).toBe('basic');
    expect(pageOf('details')).toBe('detail');
  });

  it('leave out a group with every section hidden, and show another instead', () => {
    const hidden = ALL.filter((section) => section !== 'color');
    expect(pagesShown(hidden).map((page) => page.id)).toEqual(['basic', 'detail', 'effects']);
    expect(currentPage('color', hidden)).toBe('basic');
    expect(currentPage('effects', hidden)).toBe('effects');
  });

  it('open the one section of a group, and leave the folds of Basic alone', () => {
    const folds = { basic: false, color: false };
    expect(foldsFor(folds, 'color')).toEqual({ basic: false, color: true });
    expect(foldsFor(folds, 'basic')).toBe(folds);
  });

  it('have Alt+1 to 4, taken by nothing else', () => {
    const actions = EDIT_PAGES.map(({ id }) => `edit_page_${id}`);
    actions.forEach((action, i) => {
      const combo = ['alt', `Digit${i + 1}`].join('+');
      const holders = KEYBIND_DEFINITIONS.filter((d) => d.defaultCombo.join('+') === combo);
      expect(holders.map((d) => d.action)).toEqual([action]);
    });
  });

  it('put a dot on an edited group only', () => {
    const html = renderToStaticMarkup(
      <EditPageRow
        label="Adjustments"
        pages={[
          { id: 'basic', title: 'Basic', edited: false },
          { id: 'color', title: 'Color', edited: true },
        ]}
        current="basic"
        onPick={() => {}}
      />,
    );
    expect(html.match(/ag-edited-dot/g)).toHaveLength(1);
    expect(html.indexOf('ag-edited-dot')).toBeGreaterThan(html.indexOf('>Color'));
  });

  it('mark the group shown', () => {
    const html = renderToStaticMarkup(
      <EditPageRow
        label="Adjustments"
        pages={[
          { id: 'basic', title: 'Basic' },
          { id: 'color', title: 'Color' },
        ]}
        current="color"
        onPick={() => {}}
      />,
    );
    expect(html.match(/aria-current="page"/g)).toHaveLength(1);
    expect(html).toContain('agm-on" aria-current="page">Color');
  });
});
