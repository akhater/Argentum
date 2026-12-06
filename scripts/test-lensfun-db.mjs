// Tests for scripts/lensfun-db.mjs.
//
// The one that matters: src-tauri/lensfun_db is exactly what the script makes
// from the Lensfun commit SOURCE.txt names, file for file and byte for byte
// (git blob hashes against GitHub's listing). A hand edit to a profile, a file
// added or lost, fails here. It reads the listing from GitHub; offline it is
// skipped, in CI it fails.
//
// Run:  npm run test:checks   (or node scripts/test-lensfun-db.mjs)

import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  DIR,
  SOURCE,
  blobHash,
  fetchListing,
  folderDifference,
  keptFiles,
  recordedSource,
  sourceText,
} from './lensfun-db.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const inCI = process.env.CI === 'true' || process.env.CI === '1';

let ran = 0;
let failed = 0;
const test = async (name, fn) => {
  ran += 1;
  try {
    const skipped = await fn();
    console.log(`  ${skipped ? `skip  ${name} (${skipped})` : `ok    ${name}`}`);
  } catch (error) {
    failed += 1;
    console.log(`  FAIL  ${name}`);
    for (const line of String(error.message ?? error).split('\n')) console.log(`          ${line}`);
  }
};

const source = { sha: 'a'.repeat(40), date: '2026-12-03' };
const listing = [
  { type: 'file', name: 'slr-b.xml', sha: blobHash(Buffer.from('b\n')) },
  { type: 'file', name: 'mil-a.xml', sha: blobHash(Buffer.from('a\n')) },
  { type: 'dir', name: 'old', sha: 'c'.repeat(40) },
];
const exception = { file: 'slr-b.xml', reason: 'test', removedWhen: 'test' };

await test('a blob hash is git hash-object of the bytes', () => {
  assert.equal(blobHash(Buffer.from('hello\n')), 'ce013625030ba8dba906f756967f9e9ca394464a');
});

await test('the folder takes the files of the listing, by name; an exception leaves one out', () => {
  assert.deepEqual(
    keptFiles(listing, []).map((f) => f.name),
    ['mil-a.xml', 'slr-b.xml'],
  );
  assert.deepEqual(
    keptFiles(listing, [exception]).map((f) => f.name),
    ['mil-a.xml'],
  );
});

await test('a stale or unexplained exception stops the script', () => {
  assert.throws(() => keptFiles(listing, [{ ...exception, file: 'gone.xml' }]), /no longer has it/);
  assert.throws(() => keptFiles(listing, [{ ...exception, reason: '' }]), /needs a file/);
});

await test('the Source line names the commit and its date, and is read back', () => {
  const text = sourceText(source, keptFiles(listing, []), []);
  assert.match(text, /^# Source: Lensfun data\/db @ a{40} \(2026-12-03\), 2 files, 0 exceptions$/m);
  assert.deepEqual(recordedSource(text), source);
  assert.equal(recordedSource('# Source: something else'), null);
});

await test('a folder that differs by a byte, a file or its Source line is caught', () => {
  const dir = mkdtempSync(join(tmpdir(), 'lensfun-db-'));
  try {
    const expected = keptFiles(listing, []);
    writeFileSync(join(dir, 'mil-a.xml'), 'a\n');
    writeFileSync(join(dir, 'slr-b.xml'), 'b\n');
    writeFileSync(join(dir, SOURCE), sourceText(source, expected));
    assert.equal(folderDifference(dir, expected, source), null);
    writeFileSync(join(dir, 'slr-b.xml'), 'b \n');
    assert.match(folderDifference(dir, expected, source), /slr-b\.xml is not Lensfun's/);
    writeFileSync(join(dir, 'slr-b.xml'), 'b\n');
    writeFileSync(join(dir, 'extra.xml'), 'x');
    assert.match(folderDifference(dir, expected, source), /extra\.xml is not one of Lensfun's/);
    rmSync(join(dir, 'extra.xml'));
    assert.match(folderDifference(dir, expected, { ...source, date: '2026-01-01' }), /SOURCE\.txt/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

await test(`${DIR} is what the script makes from the Lensfun commit it names`, async () => {
  const recorded = recordedSource(readFileSync(join(root, DIR, SOURCE), 'utf8'));
  assert.ok(recorded, `${DIR}/${SOURCE} has no "# Source:" line`);
  let fetched;
  try {
    fetched = await fetchListing(recorded.sha);
  } catch (error) {
    if (inCI) throw error;
    return `could not fetch Lensfun's listing: ${error.cause?.code ?? error.message}`;
  }
  assert.equal(fetched.date, recorded.date, 'the date on the Source line is not the commit date');
  const difference = folderDifference(join(root, DIR), keptFiles(fetched.listing), recorded);
  assert.equal(difference, null, `${difference} - regenerate it, never edit it`);
});

console.log('');
console.log(`  ${ran - failed}/${ran} passed`);
process.exitCode = failed > 0 ? 1 : 0;
