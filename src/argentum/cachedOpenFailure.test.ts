import { describe, expect, it } from 'vitest';
import { cachedOpenFailure } from './cachedOpenFailure';

describe('cachedOpenFailure', () => {
  it('leaves a photo opened since alone', () => {
    expect(cachedOpenFailure(new Error('decode failed'), '/a.raf', '/b.raf')).toEqual({
      markReady: false,
      report: false,
    });
  });

  it('marks the open photo ready after a cancelled load, quietly', () => {
    expect(cachedOpenFailure('load cancelled', '/a.raf', '/a.raf')).toEqual({ markReady: true, report: false });
  });

  it('marks the open photo ready and reports any other failure', () => {
    expect(cachedOpenFailure(new Error('decode failed'), '/a.raf', '/a.raf')).toEqual({
      markReady: true,
      report: true,
    });
  });
});
