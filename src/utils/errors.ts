// RapidRAW 8e84c0aa: src/utils/errors.ts (the causes and `errorReason`; their ActionToast is not needed,
// the reason goes into our existing toasts).
import i18n, { type ParseKeys } from 'i18next';
import { platform } from '@tauri-apps/plugin-os';

const MAX_DETAIL_LENGTH = 160;

/**
 * An os error's number means one thing on Windows and another elsewhere (5 is access denied on
 * Windows and EIO on Linux and macOS; 39 a full disk on Windows and ENOTEMPTY on Linux), and
 * Windows words its messages in the system's language, so its numbers are read only on Windows.
 * Ours: RapidRAW's list read every number on every platform.
 */
type OsCodes = { windows: string; elsewhere: string };

/** What the operating system or a library says, and the plain sentence it means. */
const CAUSES: Array<[string, OsCodes | null, ParseKeys]> = [
  [
    'out of (gpu |video |device )?memory|outofmemory|e_outofmemory|cuda_error_out_of_memory',
    null,
    'ui.errors.causes.gpuMemory',
  ],
  ['permission denied|access is denied|eacces|eperm', { windows: '5', elsewhere: '13' }, 'ui.errors.causes.permission'],
  [
    'cannot find the path specified|path not found|enotdir',
    { windows: '3', elsewhere: '' },
    'ui.errors.causes.missingFolder',
  ],
  [
    'no such file|does not exist|cannot find the file specified|file not found|enoent',
    { windows: '2', elsewhere: '2' },
    'ui.errors.causes.missingFile',
  ],
  [
    'no space left|not enough space on the disk|enospc',
    { windows: '39|112', elsewhere: '' },
    'ui.errors.causes.diskFull',
  ],
  // Only what says the network could not be reached. reqwest's "error sending request" is every
  // failed request (a proxy's certificate, a timeout, HTTP/2 refused): the cause the backend
  // joins after it (`error_chain::why`) decides, and a request that matches none keeps its words.
  [
    'offline|no internet|network is unreachable|no route to host|dns error|failed to fetch|connection (refused|reset)',
    { windows: '10051|10060|10061|11001', elsewhere: '' },
    'ui.errors.causes.offline',
  ],
];

/** The pattern of one cause on `os` (as `@tauri-apps/plugin-os` names it; '' when unknown: every number). */
const patternOn = (words: string, codes: OsCodes | null, os: string): RegExp => {
  const numbers = !codes
    ? ''
    : os === 'windows'
      ? codes.windows
      : os === ''
        ? [codes.windows, codes.elsewhere].filter(Boolean).join('|')
        : codes.elsewhere;
  return new RegExp(numbers ? `os error (${numbers})\\b|${words}` : words, 'i');
};

const hostOs = (): string => {
  try {
    return platform();
  } catch {
    return '';
  }
};

export const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * Why something failed, for a message: a plain sentence when the error is one
 * people meet (GPU memory, permission, missing file or folder, full disk, no
 * internet), else the error's first line, shortened, without the URL a failed
 * request names (so its cause fits). `os` is the platform the error came from,
 * this one unless a test says otherwise.
 */
export const errorReason = (error: unknown, os: string = hostOs()): string => {
  const text = errorText(error);
  const cause = CAUSES.find(([words, codes]) => patternOn(words, codes, os).test(text));
  if (cause) return String(i18n.t(cause[2]));
  const line = text
    .split('\n')[0]
    .replace(/ for url \([^)]*\)/, '')
    .trim();
  return line.length > MAX_DETAIL_LENGTH ? `${line.slice(0, MAX_DETAIL_LENGTH - 1)}…` : line;
};

/**
 * `errorReason` for a message, after logging the whole error under `context`: the reason may be a
 * plain sentence or a shortened line, and the log keeps what it left out.
 */
export const loggedReason = (context: string, error: unknown, os?: string): string => {
  console.error(`${context}:`, error);
  return errorReason(error, os);
};
