// Lensfun's lens database, regenerated.
//
// Automatic lens correction reads Lensfun's XML database, shipped in
// src-tauri/lensfun_db (lens_correction::read_lensfun_dir). The folder is
// Lensfun's data/db at one commit, file for file and byte for byte (CC BY-SA
// 3.0), so it follows its source by rule, not by hand (DEC-34):
//
//   * one source commit at a time, named on SOURCE.txt's "# Source:" line with
//     its date. A commit, not a release: Lensfun tags rarely (v0.3.4, 2023, on
//     its 0.3 branch, whose database is the older version 1 format), and its
//     profiles land on master, in the version 2 format the app reads;
//   * the files are generated, never edited by hand;
//   * a file of Lensfun's we leave out is one entry in EXCEPTIONS below, with
//     the reason and what removes it;
//   * check:sources warns when Lensfun changes data/db after that commit.
//
// Run:  node scripts/lensfun-db.mjs <full commit of Lensfun>
// Test: node scripts/test-lensfun-db.mjs

import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { githubHeaders, newestChange } from './rawtherapee-profiles.mjs';

export const REPO = 'lensfun/lensfun';
export const FOLDER = 'data/db';
export const DIR = 'src-tauri/lensfun_db';
export const SOURCE = 'SOURCE.txt';

/**
 * Files of Lensfun's data/db left out of the folder, and why. Each entry:
 *
 *   { file: 'slr-example.xml',
 *     reason: 'what is wrong with it for us, and how we know',
 *     removedWhen: 'what has to happen upstream for this entry to go' }
 *
 * An entry whose file Lensfun no longer has stops the script: delete it.
 */
export const EXCEPTIONS = [];

/** A file's git blob hash, the one GitHub lists: what proves two copies are the same bytes. */
export function blobHash(bytes) {
  return createHash('sha1').update(`blob ${bytes.length}\0`).update(bytes).digest('hex');
}

/** The listing's files the folder takes, by name, with the exceptions left out. */
export function keptFiles(listing, exceptions = EXCEPTIONS) {
  const files = listing.filter((f) => f.type === 'file');
  const names = new Set(files.map((f) => f.name));
  for (const e of exceptions) {
    if (!e.file || !e.reason || !e.removedWhen) throw new Error('an exception needs a file, a reason and removedWhen');
    if (!names.has(e.file)) throw new Error(`exception for ${e.file}: Lensfun no longer has it - delete the entry`);
  }
  if (names.has(SOURCE)) throw new Error(`Lensfun's ${FOLDER} now has a ${SOURCE} of its own: rename ours`);
  const left = new Set(exceptions.map((e) => e.file));
  return files
    .filter((f) => !left.has(f.name))
    .map((f) => {
      if (!/^[0-9a-f]{40}$/.test(f.sha)) throw new Error(`${f.name}: no git hash`);
      if (!/^[\w.-]+$/.test(f.name)) throw new Error(`${f.name}: not a plain file name`);
      return { name: f.name, sha: f.sha };
    })
    .sort((a, b) => a.name.localeCompare(b.name, 'en'));
}

/** SOURCE.txt: what the folder is, and the "# Source:" line naming the commit and its date. */
export function sourceText({ sha, date }, files, exceptions = EXCEPTIONS) {
  return [
    `# Lensfun's lens database: ${FOLDER} of github.com/${REPO}, unchanged (CC BY-SA 3.0).`,
    '# Written by scripts/lensfun-db.mjs - never edit a file in this folder by hand.',
    `# Source: Lensfun ${FOLDER} @ ${sha} (${date}), ${files.length} files, ${exceptions.length} exceptions`,
    '',
  ].join('\n');
}

/** The commit and date SOURCE.txt names, or null if it names none. */
export function recordedSource(text) {
  const m = /^# Source: Lensfun \S+ @ ([0-9a-f]{40}) \((\d{4}-\d{2}-\d{2})\),/m.exec(text);
  return m ? { sha: m[1], date: m[2] } : null;
}

/** The folder's files as they are on disk, by name, with their git blob hashes; SOURCE.txt apart. */
export function folderFiles(dir) {
  return readdirSync(dir, { withFileTypes: true })
    .filter((e) => e.isFile() && e.name !== SOURCE)
    .map((e) => ({ name: e.name, sha: blobHash(readFileSync(join(dir, e.name))) }))
    .sort((a, b) => a.name.localeCompare(b.name, 'en'));
}

/** The first way the folder differs from what the script makes, or null when it is exactly that. */
export function folderDifference(dir, expected, source) {
  const have = new Map(folderFiles(dir).map((f) => [f.name, f.sha]));
  for (const f of expected) {
    if (!have.has(f.name)) return `${f.name} is missing`;
    if (have.get(f.name) !== f.sha) return `${f.name} is not Lensfun's (git hash ${have.get(f.name)}, theirs ${f.sha})`;
    have.delete(f.name);
  }
  if (have.size > 0) return `${[...have.keys()][0]} is not one of Lensfun's files`;
  const text = existsSync(join(dir, SOURCE)) ? readFileSync(join(dir, SOURCE), 'utf8') : null;
  if (text !== sourceText(source, expected)) return `${SOURCE} is not what the script writes`;
  return null;
}

async function api(path) {
  const url = `https://api.github.com/repos/${REPO}/${path}`;
  const response = await fetch(url, { headers: githubHeaders(), signal: AbortSignal.timeout(20000) });
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  return response.json();
}

/** data/db's listing at one commit, and the commit's date (UTC). */
export async function fetchListing(sha) {
  const [listing, commit] = await Promise.all([
    api(`contents/${FOLDER}?ref=${sha}&per_page=1000`),
    api(`commits/${sha}`),
  ]);
  return { listing, date: commit.commit.committer.date.slice(0, 10) };
}

/** One file of data/db at one commit, checked against the hash the listing gives it. */
async function fetchFile(sha, file) {
  const url = `https://raw.githubusercontent.com/${REPO}/${sha}/${FOLDER}/${file.name}`;
  const response = await fetch(url, { signal: AbortSignal.timeout(30000) });
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (blobHash(bytes) !== file.sha) throw new Error(`${file.name}: what was downloaded is not the file listed`);
  return bytes;
}

/** For check:sources: a warning when Lensfun changed data/db after the folder's commit, else null. */
export async function lensfunWarning(root) {
  // A checkout without the folder (the e2e test's throwaway forks) has nothing to check.
  const path = join(root, DIR, SOURCE);
  if (!existsSync(join(root, DIR))) return null;
  const recorded = existsSync(path) ? recordedSource(readFileSync(path, 'utf8')) : null;
  if (!recorded) return `${DIR} names no Lensfun commit - node scripts/lensfun-db.mjs <commit>`;
  let newest;
  try {
    newest = await newestChange(REPO, FOLDER);
  } catch (error) {
    return `could not ask GitHub for Lensfun's database changes, so ${DIR} is unchecked (${error.cause?.code ?? error.message})`;
  }
  if (!newest || newest === recorded.sha) return null;
  return `Lensfun changed its lens database after the folder's commit - node scripts/lensfun-db.mjs ${newest}`;
}

async function main(sha) {
  if (!/^[0-9a-f]{40}$/.test(sha ?? ''))
    throw new Error('usage: node scripts/lensfun-db.mjs <full 40-character commit>');
  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  const dir = join(root, DIR);
  const { listing, date } = await fetchListing(sha);
  const files = keptFiles(listing);
  const before = new Map(folderFiles(dir).map((f) => [f.name, f.sha]));
  const bytes = await Promise.all(files.map((f) => (before.get(f.name) === f.sha ? null : fetchFile(sha, f))));
  files.forEach((f, i) => bytes[i] && writeFileSync(join(dir, f.name), bytes[i]));
  const kept = new Set(files.map((f) => f.name));
  const gone = [...before.keys()].filter((name) => !kept.has(name));
  for (const name of gone) rmSync(join(dir, name));
  writeFileSync(join(dir, SOURCE), sourceText({ sha, date }, files));
  const changed = bytes.filter(Boolean).length;
  console.log(`  ${DIR}: Lensfun ${sha.slice(0, 8)} (${date}), ${files.length} files`);
  console.log(
    `  ${changed} written, ${gone.length} removed${changed + gone.length ? ' - git diff it before merging' : ''}`,
  );
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  main(process.argv[2]).catch((error) => {
    console.error(`  ${error.message}`);
    process.exitCode = 1;
  });
}
