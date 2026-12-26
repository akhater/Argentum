import type { ReactElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import SectionRow from './SectionRow';
import { isEditSectionOpen, openedAlone } from './sectionFolds';

const LISTED = ['profile', 'basic', 'curves', 'color'];
const FOLDS = { basic: true, curves: true, color: false, providerLooksFolded: true };

describe('the section row', () => {
  it('opens a section alone and leaves the folds that are not listed', () => {
    expect(openedAlone(FOLDS, LISTED, 'color')).toEqual({
      profile: false,
      basic: false,
      curves: false,
      color: true,
      providerLooksFolded: true,
    });
  });

  it('leaves the open section open on a second click', () => {
    const once = openedAlone(FOLDS, LISTED, 'color');
    expect(openedAlone(once, LISTED, 'color')).toEqual(once);
  });

  it('reads a section the folds do not name as open (Profile, until first folded)', () => {
    expect(isEditSectionOpen(FOLDS, 'profile')).toBe(true);
    expect(isEditSectionOpen(FOLDS, 'color')).toBe(false);
  });

  const row = (onPick: (id: string) => void) => (
    <SectionRow
      label="Adjustments"
      sections={[
        { id: 'basic', title: 'Basic' },
        { id: 'color', title: 'Color' },
      ]}
      folds={FOLDS}
      onPick={onPick}
    />
  );

  it('marks the open sections', () => {
    const html = renderToStaticMarkup(row(() => {}));
    expect(html).toContain('class="ag-section-name agm-on" aria-expanded="true">Basic');
    expect(html).toContain('class="ag-section-name" aria-expanded="false">Color');
  });

  it('picks the section whose name is clicked', () => {
    const onPick = vi.fn();
    const nav = SectionRow(row(onPick).props) as ReactElement<{ children: ReactElement<{ onClick(): void }>[] }>;
    nav.props.children[1].props.onClick();
    expect(onPick).toHaveBeenCalledWith('color');
  });
});

describe('the dot in the row', () => {
  it('marks only the edited section', () => {
    const html = renderToStaticMarkup(
      <SectionRow
        label="Adjustments"
        sections={[
          { id: 'basic', title: 'Basic', edited: true },
          { id: 'color', title: 'Color', edited: false },
        ]}
        folds={FOLDS}
        onPick={() => {}}
      />,
    );
    expect(html.match(/ag-edited-dot/g)).toHaveLength(1);
    expect(html.indexOf('ag-edited-dot')).toBeLessThan(html.indexOf('Color'));
  });
});
