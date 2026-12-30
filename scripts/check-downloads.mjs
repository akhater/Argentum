// Asks every address Argentum downloads from whether it still serves its file. Ours.
//
// The addresses are the ones the build and the app use: a test in
// src-tauri/src/mods/mirror.rs writes them to src-tauri/download-addresses.tsv
// and fails when the committed list is out of date. Each file has our two copies,
// then its original address. One that stops answering is a WARNING and never a
// failure: hosts and networks flake, and another address still serves the file.
// Two things are to act on, and make the run exit 1: a file with no address left,
// and a copy of ours that is gone or is not the pinned file. The second shows
// nowhere else, because downloads go on working from the next address.
//
// Run:  npm run check:downloads   (weekly in CI: .github/workflows/downloads.yml)
// Test: node scripts/test-check-downloads.mjs
import { appendFileSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const LIST = new URL('../src-tauri/download-addresses.tsv', import.meta.url);

/** How long one address gets to answer. */
const TIMEOUT_MS = 30_000;

/** Where our own copies are (`hugging_face!` and `github!` in mirror.rs). */
const OURS = ['https://huggingface.co/akhater77/argentum-models/', 'https://github.com/akhater/argentum-models/'];

const OTHER_FILE = 'serves another file';

/** Addresses asked at once. */
const AT_ONCE = 6;

/** The list's `name<TAB>address<TAB>SHA-256` lines as [{ name, url, sha256 }], comments and blanks left out. */
export const readList = (text) =>
  text
    .split(/\r?\n/)
    .filter((line) => line.trim() && !line.startsWith('#'))
    .map((line) => {
      const [name, url, sha256] = line.split('\t');
      return { name, url, sha256 };
    });

/**
 * Why `url` does not serve its file, or null when it does. Its first byte is asked for,
 * nothing more. Hugging Face names a large file's SHA-256 in X-Linked-ETag before it
 * redirects, so there the file is also known to be the pinned one.
 */
export async function answers(url, sha256) {
  const ask = async (address, redirect) => {
    const response = await fetch(address, {
      headers: { Range: 'bytes=0-0', 'User-Agent': 'Argentum check-downloads' },
      signal: AbortSignal.timeout(TIMEOUT_MS),
      redirect,
    });
    await response.body?.cancel();
    return response;
  };
  try {
    const named = (await ask(url, 'manual')).headers.get('x-linked-etag')?.replaceAll('"', '');
    if (sha256 && named?.length === 64 && named !== sha256) return OTHER_FILE;
    const response = await ask(url, 'follow');
    return response.status === 200 || response.status === 206 ? null : `HTTP ${response.status}`;
  } catch (error) {
    return String(error.cause?.code ?? error.message ?? error);
  }
}

/**
 * Whether a failed result is a copy of ours that is really gone or changed: its host
 * answered and said so. A busy host (408, 429, 5xx) or a network error proves nothing.
 */
export const isOurLoss = ({ url, error }, ours = OURS) =>
  Boolean(error) &&
  ours.some((base) => url.startsWith(base)) &&
  (error === OTHER_FILE || /^HTTP 4(?!08|29)/.test(error));

/**
 * Every entry asked through `ask` (url, sha256 -> null, or why it failed), a few at a time. Returns
 * the entries with their `error`, and the names left with no address that answers.
 */
export async function check(entries, ask = answers) {
  const results = [];
  for (let at = 0; at < entries.length; at += AT_ONCE) {
    const batch = entries.slice(at, at + AT_ONCE);
    results.push(...(await Promise.all(batch.map(async (e) => ({ ...e, error: await ask(e.url, e.sha256) })))));
  }
  const names = [...new Set(results.map((r) => r.name))];
  const lost = names.filter((name) => results.every((r) => r.name !== name || r.error));
  return { results, lost };
}

/** The run's exit code: 1 when a file has no address left or a copy of ours is lost, else 0. */
export const exitCodeFor = (lost, ourLosses) => (lost.length + ourLosses.length > 0 ? 1 : 0);

async function main() {
  const { results, lost } = await check(readList(readFileSync(LIST, 'utf8')));
  const failed = results.filter((r) => r.error);
  const ourLosses = failed.filter((r) => isOurLoss(r));
  for (const r of failed) console.log(`  warning: ${r.name} does not answer at ${r.url} (${r.error})`);
  for (const name of lost) console.log(`  WARNING: ${name} has no address that answers: the download fails`);
  for (const r of ourLosses) console.log(`  WARNING: our copy of ${r.name} is gone or changed: ${r.url}`);
  process.exitCode = exitCodeFor(lost, ourLosses);
  console.log(`Download addresses: ${results.length - failed.length} of ${results.length} answer.`);
  if (process.env.GITHUB_ACTIONS && failed.length) {
    for (const r of failed) console.log(`::warning::${r.name} does not answer at ${r.url} (${r.error})`);
    const lines = failed.map((r) => `- \`${r.name}\`: ${r.url} (${r.error})`);
    const head = lost.length
      ? `${lost.length} file(s) with no address left`
      : ourLosses.length
        ? `${ourLosses.length} of our own copies gone or changed`
        : 'every file still has an address';
    appendFileSync(
      process.env.GITHUB_STEP_SUMMARY,
      `## Download addresses: ${failed.length} not answering, ${head}\n\n${lines.join('\n')}\n`,
    );
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) await main();
