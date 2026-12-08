import { describe, expect, it } from 'vitest';
import type { LookFile } from '../ag.generated';
import { fileSwatches } from './fileSwatches';
import type { LutSwatch } from './lutSwatches';

const PHOTO = 'D:/photos/open.cr3';
const OTHER = 'D:/photos/other.cr3';

const file = (look: string, photo = PHOTO): LookFile => ({ camera: 'cam1', look, path: `${photo}.${look}.cube` });
const set = (count: number, photo = PHOTO) => Array.from({ length: count }, (_, at) => file(`look${at + 1}`, photo));

/** A swatch book whose calls wait until answered, with every call and every set it showed. */
function book() {
  const calls: { paths: string[]; answer: (thumbs?: Record<string, string>) => Promise<void> }[] = [];
  const shown: Readonly<Record<string, string>>[] = [];
  const swatches = fileSwatches(
    (paths) =>
      new Promise<LutSwatch[]>((resolve) => {
        calls.push({
          paths,
          answer: async (thumbs = {}) => {
            resolve(paths.map((path) => ({ path, thumb: thumbs[path] ?? `thumb of ${path}` })));
            // The answer, then the next call it lets go.
            await new Promise((done) => setTimeout(done, 0));
          },
        });
      }),
    (next) => shown.push(next),
  );
  const last = () => shown[shown.length - 1] ?? {};
  return { swatches, calls, shown, last };
}

describe('the swatches of the open photo’s look files', () => {
  it('asks for all of a photo’s files in one call', async () => {
    const { swatches, calls, last } = book();
    swatches.show(PHOTO, set(28));
    expect(calls).toHaveLength(1);
    expect(calls[0].paths).toHaveLength(28);
    await calls[0].answer();
    expect(Object.keys(last())).toHaveLength(28);
  });

  it('asks for nothing while the photo cannot draw, nor with no photo', () => {
    const { swatches, calls } = book();
    swatches.show(PHOTO, []);
    swatches.show(null, set(3));
    expect(calls).toHaveLength(0);
  });

  it('a newly made file asks for its own swatch only, and the others stay on screen', async () => {
    const { swatches, calls, shown, last } = book();
    swatches.show(PHOTO, set(3));
    await calls[0].answer();
    const before = last();

    swatches.show(PHOTO, [...set(3), file('look4')]);
    expect(calls).toHaveLength(2);
    expect(calls[1].paths).toEqual([file('look4').path]);
    expect(last()).toBe(before);
    await calls[1].answer();
    expect(last()).toMatchObject(before);
    expect(Object.keys(last())).toHaveLength(4);
    // Nothing on screen went blank at any point.
    expect(shown.every((was, at) => at === 0 || Object.keys(was).length >= Object.keys(shown[at - 1]).length)).toBe(
      true,
    );
  });

  it('the same files again ask for nothing', async () => {
    const { swatches, calls } = book();
    swatches.show(PHOTO, set(3));
    await calls[0].answer();
    swatches.show(PHOTO, set(3));
    swatches.show(PHOTO, [...set(3)].reverse());
    expect(calls).toHaveLength(1);
  });

  it('a file made again at its path asks for that one again, the old swatch showing till then', async () => {
    const { swatches, calls, last } = book();
    const files = set(3);
    swatches.show(PHOTO, files);
    await calls[0].answer();
    const old = last()[files[1].path];

    swatches.remade({ photo: PHOTO, camera: 'cam1', look: 'look2' });
    expect(calls).toHaveLength(2);
    expect(calls[1].paths).toEqual([files[1].path]);
    expect(last()[files[1].path]).toBe(old);
    await calls[1].answer({ [files[1].path]: 'new' });
    expect(last()[files[1].path]).toBe('new');
    expect(Object.keys(last())).toHaveLength(3);
  });

  it('a file made for another photo, or not on screen, asks for nothing', async () => {
    const { swatches, calls } = book();
    swatches.show(PHOTO, set(2));
    await calls[0].answer();
    swatches.remade({ photo: OTHER, camera: 'cam1', look: 'look1' });
    swatches.remade({ photo: PHOTO, camera: 'cam2', look: 'look1' });
    swatches.remade({ photo: PHOTO, camera: 'cam1', look: 'look9' });
    expect(calls).toHaveLength(1);
  });

  it('files that come while a call runs go together in the next one', async () => {
    const { swatches, calls, last } = book();
    swatches.show(PHOTO, set(1));
    swatches.show(PHOTO, set(2));
    swatches.show(PHOTO, set(3));
    expect(calls).toHaveLength(1);
    await calls[0].answer();
    expect(calls).toHaveLength(2);
    expect(calls[1].paths).toEqual([file('look2').path, file('look3').path]);
    await calls[1].answer();
    expect(Object.keys(last())).toHaveLength(3);
  });

  it('drops the swatch a remake replaced while it was on its way', async () => {
    const { swatches, calls, last } = book();
    const files = set(1);
    swatches.show(PHOTO, files);
    swatches.remade({ photo: PHOTO, camera: 'cam1', look: 'look1' });
    await calls[0].answer({ [files[0].path]: 'old' });
    expect(last()[files[0].path]).toBeUndefined();
    expect(calls).toHaveLength(2);
    await calls[1].answer({ [files[0].path]: 'new' });
    expect(last()[files[0].path]).toBe('new');
  });

  it('another photo clears the swatches, asks for its own at once, and drops the last photo’s answer', async () => {
    const { swatches, calls, last } = book();
    swatches.show(PHOTO, set(2));
    swatches.show(OTHER, set(2, OTHER));
    expect(last()).toEqual({});
    expect(calls).toHaveLength(2);
    await calls[0].answer();
    expect(last()).toEqual({});
    await calls[1].answer();
    expect(Object.keys(last())).toEqual(set(2, OTHER).map((f) => f.path));
  });

  it('Preview all of a set: one call per file at most, none cleared', async () => {
    const { swatches, calls, shown } = book();
    const files = set(28);
    for (let made = 1; made <= files.length; made++) {
      swatches.show(PHOTO, files.slice(0, made));
      // Every third file, the call on its way answers.
      if (made % 3 === 0) await calls[calls.length - 1].answer();
    }
    await calls[calls.length - 1].answer();
    expect(calls.length).toBeLessThanOrEqual(files.length);
    expect(calls.flatMap((c) => c.paths)).toHaveLength(28);
    expect(shown.some((was) => Object.keys(was).length === 0)).toBe(false);
  });
});
