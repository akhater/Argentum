// A photo added inside the filmstrip's rendered range is asked for (RapidRAW 7af29d6f).

import { describe, expect, it } from 'vitest';
import { missingThumbnails } from './filmstripThumbnails';

const list = (...paths: string[]) => paths.map((path) => ({ path }));

describe('missingThumbnails', () => {
  it('asks for a virtual copy inserted inside the rendered range, and only for it', () => {
    const cached = { '/a.CR3': 'a', '/b.CR3': 'b', '/c.CR3': 'c' };
    const after = list('/a.CR3', '/a.CR3?vc=1a2b3c', '/b.CR3', '/c.CR3');
    expect(missingThumbnails(after, { start: 0, stop: 3 }, cached)).toEqual(['/a.CR3?vc=1a2b3c']);
  });

  it('leaves out what lies past the range or the list, and asks nothing before a first render', () => {
    const images = list('/a.CR3', '/b.CR3', '/c.CR3');
    expect(missingThumbnails(images, { start: 1, stop: 5 }, {})).toEqual(['/b.CR3', '/c.CR3']);
    expect(missingThumbnails(images, null, {})).toEqual([]);
  });
});
