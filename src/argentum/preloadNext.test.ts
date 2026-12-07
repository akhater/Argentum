import { describe, expect, it } from 'vitest';
import { directionOfTravel } from './preloadNext';

describe('directionOfTravel', () => {
  const list = ['a', 'b', 'c', 'd'];

  it('follows the arrow that was pressed', () => {
    expect(directionOfTravel(list, 'b', 'c', -1)).toBe(1);
    expect(directionOfTravel(list, 'c', 'b', 1)).toBe(-1);
  });

  it('follows a step that wrapped at either end', () => {
    expect(directionOfTravel(list, 'd', 'a', -1)).toBe(1);
    expect(directionOfTravel(list, 'a', 'd', 1)).toBe(-1);
  });

  it('keeps the way it was after a jump, a first photo or a photo out of the list', () => {
    expect(directionOfTravel(list, 'a', 'c', -1)).toBe(-1);
    expect(directionOfTravel(list, null, 'c', 1)).toBe(1);
    expect(directionOfTravel(list, 'gone', 'c', -1)).toBe(-1);
  });
});
