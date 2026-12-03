// Error messages say what went wrong (RapidRAW 8e84c0aa `src/utils/errors.ts`).

import { describe, expect, it } from 'vitest';
import '../i18n';
import { errorReason } from './errors';

describe('errorReason', () => {
  it('turns the errors people meet into a plain sentence, on every platform', () => {
    const cases: Array<[unknown, string]> = [
      ['Access is denied. (os error 5)', 'Permission denied.'],
      ['Permission denied (os error 13)', 'Permission denied.'],
      ['The system cannot find the file specified. (os error 2)', 'The file is missing.'],
      ['No such file or directory (os error 2)', 'The file is missing.'],
      ['The system cannot find the path specified. (os error 3)', 'The folder is missing.'],
      ['There is not enough space on the disk. (os error 112)', 'The disk is full.'],
      ['No space left on device (os error 28 ENOSPC)', 'The disk is full.'],
      [new Error('Device lost: Out of GPU memory while creating texture'), 'Out of GPU memory.'],
      ['error sending request for url (https://example.org/model.onnx)', 'No internet connection.'],
    ];
    for (const [error, reason] of cases) expect(errorReason(error)).toBe(reason);
  });

  it('keeps any other error, its first line only, shortened past 160 characters', () => {
    expect(errorReason('Unsupported RAW format\nstack line 1\nstack line 2')).toBe('Unsupported RAW format');
    expect(errorReason(new Error('Decoder said no'))).toBe('Decoder said no');
    const long = errorReason('x'.repeat(400));
    expect(long).toHaveLength(160);
    expect(long.endsWith('…')).toBe(true);
  });

  it('does not take a number inside another os error for a missing file', () => {
    expect(errorReason('Something failed (os error 21)')).toBe('Something failed (os error 21)');
  });
});
