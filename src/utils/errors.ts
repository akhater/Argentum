// RapidRAW 8e84c0aa: src/utils/errors.ts (the causes and `errorReason`; their ActionToast is not needed,
// the reason goes into our existing toasts).
import i18n, { type ParseKeys } from 'i18next';

const MAX_DETAIL_LENGTH = 160;

/** What the operating system or a library says, and the plain sentence it means. */
const CAUSES: Array<[RegExp, ParseKeys]> = [
  [
    /out of (gpu |video |device )?memory|outofmemory|e_outofmemory|cuda_error_out_of_memory/i,
    'ui.errors.causes.gpuMemory',
  ],
  [/os error (5|13)\b|permission denied|access is denied|eacces|eperm/i, 'ui.errors.causes.permission'],
  [/os error 3\b|cannot find the path specified|path not found|enotdir/i, 'ui.errors.causes.missingFolder'],
  [
    /os error 2\b|no such file|does not exist|cannot find the file specified|file not found|enoent/i,
    'ui.errors.causes.missingFile',
  ],
  [/os error (39|112)\b|no space left|not enough space on the disk|enospc/i, 'ui.errors.causes.diskFull'],
  [
    /offline|no internet|network is unreachable|dns error|failed to fetch|error sending request|connection (refused|reset)|os error (10051|10060|10061|11001)\b/i,
    'ui.errors.causes.offline',
  ],
];

export const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * Why something failed, for a message: a plain sentence when the error is one
 * people meet (GPU memory, permission, missing file or folder, full disk, no
 * internet), else the error's first line, shortened.
 */
export const errorReason = (error: unknown): string => {
  const text = errorText(error);
  const cause = CAUSES.find(([pattern]) => pattern.test(text));
  if (cause) return String(i18n.t(cause[1]));
  const line = text.split('\n')[0].trim();
  return line.length > MAX_DETAIL_LENGTH ? `${line.slice(0, MAX_DETAIL_LENGTH - 1)}…` : line;
};
