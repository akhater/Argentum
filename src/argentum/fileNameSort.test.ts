// The library's name order (fileNameSort.ts, used by hooks/useSortedLibrary.ts). RapidRAW 9d3f0d1e.
import { describe, expect, it } from 'vitest';
import { compareFileNames } from './fileNameSort';
import { fileNameOf } from './paths';
import { computeSortedLibrary } from '../hooks/useSortedLibrary';
import { ImageFile, SortDirection } from '../components/ui/AppProperties';

describe('compareFileNames', () => {
  it('reads digits as numbers, so IMG_2 comes before IMG_10', () => {
    const names = ['IMG_10.CR3', 'IMG_2.CR3', 'IMG_1.CR3', 'IMG_100.CR3', 'IMG_20.CR3'];
    expect([...names].sort(compareFileNames)).toEqual([
      'IMG_1.CR3',
      'IMG_2.CR3',
      'IMG_10.CR3',
      'IMG_20.CR3',
      'IMG_100.CR3',
    ]);
  });

  it('gives names the numeric order calls equal a fixed order', () => {
    expect(compareFileNames('IMG_01.ARW', 'IMG_1.ARW')).not.toBe(0);
    expect(Math.sign(compareFileNames('IMG_01.ARW', 'IMG_1.ARW'))).toBe(
      -Math.sign(compareFileNames('IMG_1.ARW', 'IMG_01.ARW')),
    );
    expect(compareFileNames('a.nef', 'a.nef')).toBe(0);
  });

  it('takes the name from a Windows or a POSIX path', () => {
    expect(fileNameOf('C:\\photos\\IMG_2.CR3')).toBe('IMG_2.CR3');
    expect(fileNameOf('/home/me/photos/IMG_2.CR3')).toBe('IMG_2.CR3');
    expect(fileNameOf('IMG_2.CR3')).toBe('IMG_2.CR3');
  });
});

describe('the library sorted by name', () => {
  const image = (path: string, modified = 0) =>
    ({ path, modified, is_edited: false, tags: [] }) as unknown as ImageFile;
  const sorted = (paths: string[], key: string, order = SortDirection.Ascending) =>
    computeSortedLibrary(
      {
        imageList: paths.map((p) => image(p)),
        imageRatings: {},
        filterCriteria: { rating: 0, rawStatus: 'all', colors: [], flag: 'all', edited: 'all' },
        searchCriteria: { tags: [], text: '', mode: 'OR' },
        sortCriteria: { key, order },
      },
      { appSettings: {} },
    ).map((i) => fileNameOf(i.path));

  it('puts IMG_2 before IMG_10, and after it when descending', () => {
    const paths = ['/p/IMG_10.CR3', '/p/IMG_2.CR3', '/p/IMG_1.CR3'];
    expect(sorted(paths, 'name')).toEqual(['IMG_1.CR3', 'IMG_2.CR3', 'IMG_10.CR3']);
    expect(sorted(paths, 'name', SortDirection.Descending)).toEqual(['IMG_10.CR3', 'IMG_2.CR3', 'IMG_1.CR3']);
  });

  it('breaks a tie on another key by the same name order', () => {
    expect(sorted(['/p/IMG_10.CR3', '/p/IMG_2.CR3'], 'date')).toEqual(['IMG_2.CR3', 'IMG_10.CR3']);
  });
});
