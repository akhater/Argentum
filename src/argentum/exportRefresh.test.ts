// Exports into the folder on show appear in it (RapidRAW c36604d3).
import { describe, expect, it } from 'vitest';
import { exportWroteInto } from './exportRefresh';

describe('exportWroteInto', () => {
  it('is true for the folder on show, a folder inside it, a file in it, and beside the originals', () => {
    expect(exportWroteInto({ destination: 'D:\\Photos\\Trip' }, 'D:\\Photos\\Trip')).toBe(true);
    expect(exportWroteInto({ destination: 'D:\\Photos\\Trip\\Exports' }, 'D:\\Photos\\Trip')).toBe(true);
    expect(exportWroteInto({ destination: 'D:\\Photos\\Trip\\IMG_0042_edited.jpg' }, 'D:\\Photos\\Trip')).toBe(true);
    expect(exportWroteInto({ destination: '/photos/trip/out/a.jpg' }, '/photos/trip')).toBe(true);
    expect(exportWroteInto({ destination: null, isOriginalFolder: true }, '/photos/trip')).toBe(true);
  });

  it('is false elsewhere, for a folder whose name only starts the same, and with no folder on show', () => {
    expect(exportWroteInto({ destination: 'D:\\Exports' }, 'D:\\Photos\\Trip')).toBe(false);
    expect(exportWroteInto({ destination: '/photos/trip2/a.jpg' }, '/photos/trip')).toBe(false);
    expect(exportWroteInto({ destination: '/photos/trip', isOriginalFolder: false }, null)).toBe(false);
    expect(exportWroteInto({}, '/photos/trip')).toBe(false);
  });
});
