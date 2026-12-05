// Error messages say what went wrong (RapidRAW 8e84c0aa `src/utils/errors.ts`).

import { describe, expect, it, vi } from 'vitest';
import '../i18n';
import { errorReason, loggedReason } from './errors';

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
    ];
    for (const [error, reason] of cases) expect(errorReason(error)).toBe(reason);
  });

  it('says "No internet connection." only when the network could not be reached', () => {
    const offline: Array<[string, string]> = [
      [
        'error sending request for url (https://example.org/model.onnx): client error (Connect): dns error: failed to lookup address information: Name or service not known',
        'linux',
      ],
      [
        'error sending request for url (https://example.org/model.onnx): client error (Connect): tcp connect error: Connection refused (os error 111)',
        'linux',
      ],
      [
        'error sending request for url (https://example.org/model.onnx): client error (Connect): tcp connect error: Network is unreachable (os error 101)',
        'macos',
      ],
      [
        'error sending request for url (https://example.org/model.onnx): client error (Connect): tcp connect error: Une tentative de connexion a échoué. (os error 10060)',
        'windows',
      ],
    ];
    for (const [error, os] of offline) expect(errorReason(error, os)).toBe('No internet connection.');
  });

  it('keeps the cause of any other failed request, without its URL', () => {
    const cases: Array<[string, string]> = [
      [
        'error sending request for url (https://example.org/model.onnx): client error (Connect): invalid peer certificate: UnknownIssuer',
        'error sending request: client error (Connect): invalid peer certificate: UnknownIssuer',
      ],
      [
        'error sending request for url (https://example.org/model.onnx): operation timed out',
        'error sending request: operation timed out',
      ],
      [
        'error sending request for url (https://api.github.com/x): client error (SendRequest): http2 error: stream error received: refused stream',
        'error sending request: client error (SendRequest): http2 error: stream error received: refused stream',
      ],
      // An older backend's message, with no cause after it: not taken for being offline.
      ['error sending request for url (https://example.org/model.onnx)', 'error sending request'],
    ];
    for (const [error, reason] of cases) expect(errorReason(error, 'linux')).toBe(reason);
  });

  it('keeps any other error, its first line only, shortened past 160 characters', () => {
    expect(errorReason('Unsupported RAW format\nstack line 1\nstack line 2')).toBe('Unsupported RAW format');
    expect(errorReason(new Error('Decoder said no'))).toBe('Decoder said no');
    const long = errorReason('x'.repeat(400));
    expect(long).toHaveLength(160);
    expect(long.endsWith('…')).toBe(true);
  });

  it("reads an os error's number as the platform that made it means it", () => {
    // Windows' numbers, in a language whose message the patterns cannot read.
    expect(errorReason('Accès refusé. (os error 5)', 'windows')).toBe('Permission denied.');
    expect(errorReason('Le disque est plein. (os error 39)', 'windows')).toBe('The disk is full.');
    expect(errorReason('Le chemin d’accès spécifié est introuvable. (os error 3)', 'windows')).toBe(
      'The folder is missing.',
    );
    // The same numbers elsewhere are other errors: EIO, ENOTEMPTY, EHOSTDOWN, ESRCH.
    for (const os of ['linux', 'macos']) {
      expect(errorReason('Input/output error (os error 5)', os)).toBe('Input/output error (os error 5)');
      expect(errorReason('Directory not empty (os error 39)', os)).toBe('Directory not empty (os error 39)');
      expect(errorReason('Host is down (os error 112)', os)).toBe('Host is down (os error 112)');
      expect(errorReason('No such process (os error 3)', os)).toBe('No such process (os error 3)');
      expect(errorReason('Permission denied (os error 13)', os)).toBe('Permission denied.');
    }
    // And Windows' 13 is "the data is invalid", not a permission.
    expect(errorReason('Les données ne sont pas valides. (os error 13)', 'windows')).toBe(
      'Les données ne sont pas valides. (os error 13)',
    );
  });

  it('logs the whole error when a caller shows only its reason', () => {
    const logged = vi.spyOn(console, 'error').mockImplementation(() => {});
    const error = 'error sending request for url (https://example.org/m.onnx): dns error: no such host';
    expect(loggedReason('Effect map: x', error, 'linux')).toBe('No internet connection.');
    expect(logged).toHaveBeenCalledWith('Effect map: x:', error);
    logged.mockRestore();
  });

  it('does not take a number inside another os error for a missing file', () => {
    expect(errorReason('Something failed (os error 21)')).toBe('Something failed (os error 21)');
  });
});
