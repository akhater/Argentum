import { describe, expect, it } from 'vitest';
import { emptyGrid, type EmptyGridState } from './emptyGrid';

const idle: EmptyGridState = { isLoading: false, hasSearch: false, hasShownFilters: false, unfilteredCount: 0 };

describe('emptyGrid', () => {
  it('says nothing while the folder loads', () => {
    expect(emptyGrid({ ...idle, isLoading: true })).toBe('loading');
  });

  it('says a folder with no photos is empty, not filtered', () => {
    expect(emptyGrid(idle)).toBe('emptyFolder');
  });

  it('keeps the search and filter views', () => {
    expect(emptyGrid({ ...idle, hasSearch: true, unfilteredCount: 4 })).toBe('noSearchResults');
    expect(emptyGrid({ ...idle, hasShownFilters: true, unfilteredCount: 4 })).toBe('filtersHideAll');
  });

  it('still says nothing matches when photos are there but hidden', () => {
    expect(emptyGrid({ ...idle, unfilteredCount: 4 })).toBe('noMatch');
  });
});
