// Tests for scripts/check-sources.mjs.
//
// The one that matters: every wiring line is in today's tree, and a tree that
// lost one fails. The rest test the warnings without the network.
//
// Run:  npm run test:checks   (or node scripts/test-check-sources.mjs)

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  FLASHRAW,
  WIRING,
  harvestWarning,
  littleExifCheck,
  lockedLittleExif,
  missingWiring,
  pinWarning,
  pinnedFlashRaw,
  pinnedLittleExif,
  pinnedRawler,
  rawlerWarning,
  reviewedRelease,
} from './check-sources.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const readTree = (file) => {
  try {
    return readFileSync(join(root, file), 'utf8');
  } catch {
    return null;
  }
};

let ran = 0;
let failed = 0;
const test = (name, fn) => {
  ran += 1;
  try {
    fn();
    console.log(`  ok    ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`  FAIL  ${name}`);
    for (const line of String(error.message ?? error).split('\n')) console.log(`          ${line}`);
  }
};

test('every wiring line is in the tree', () => {
  const missing = missingWiring(readTree);
  assert.deepEqual(
    missing.map(({ file, pattern }) => `${file} ${pattern}`),
    [],
  );
});

test('a file that lost its wiring line is reported', () => {
  const [first] = WIRING;
  const read = (file) => (file === first.file ? readTree(file).replace(first.pattern, '= removed(') : readTree(file));
  assert.deepEqual(
    missingWiring(read).map(({ pattern }) => pattern),
    [first.pattern],
  );
});

test('a file that is gone is reported once per line it held', () => {
  const read = (file) => (file === 'src-tauri/src/formats.rs' ? null : readTree(file));
  assert.equal(missingWiring(read).length, 1);
});

test('the dependency-list pattern is not satisfied by a comment', () => {
  const rule = WIRING.find(({ pattern }) => String(pattern).includes('tiffDepth'));
  assert.equal(rule.pattern.test('// see [tiffDepth] in the effect'), false);
  assert.equal(rule.pattern.test('}, [format, tiffDepth]);'), true);
});

test('the CHANGELOG names the RapidRAW release last read', () => {
  assert.match(reviewedRelease(readTree('CHANGELOG.md')) ?? '', /^v\d+\.\d+\.\d+$/);
  assert.equal(reviewedRelease('Forked from RapidRAW 1.6.6; read up to `v1.6.7`.'), 'v1.6.7');
  assert.equal(reviewedRelease('no marker here'), null);
});

test('a newer RapidRAW release asks for a harvest review', () => {
  const tags = new Map([
    ['v1.6.6', 'a'],
    ['v1.6.7', 'b'],
    ['v1.6.8', 'c'],
  ]);
  assert.match(harvestWarning('v1.6.7', tags), /v1\.6\.8 is out .* read up to v1\.6\.7/);
  assert.equal(harvestWarning('v1.6.8', tags), null);
  assert.match(harvestWarning(null, tags), /names no RapidRAW release/);
});

test('the engine pins one FlashRaw version', () => {
  assert.match(pinnedFlashRaw(readTree('src-tauri/engine/Cargo.toml')) ?? '', /^\d+\.\d+\.\d+$/);
  assert.equal(pinnedFlashRaw('flashraw = { version = "=0.1.1", default-features = false }'), '0.1.1');
  assert.equal(
    pinnedFlashRaw('flashraw = { git = "https://github.com/akhater/flashraw", rev = "ee9d8b5e", version = "=0.1.1" }'),
    '0.1.1',
  );
  assert.equal(pinnedFlashRaw('flashraw = "0.1"'), null);
  assert.equal(pinnedFlashRaw('flashraw-core = "=0.1.1"'), null);
});

test('FlashRaw builds from our fork, and the releases watched are upstream', () => {
  assert.match(
    readTree('src-tauri/engine/Cargo.toml'),
    /^flashraw = \{ git = "https:\/\/github\.com\/akhater\/flashraw", rev = "[0-9a-f]{40}"/m,
  );
  assert.equal(FLASHRAW, 'https://github.com/ybouane/flashraw');
});

test('a newer FlashRaw release asks for a measurement', () => {
  const tags = new Map([
    ['v0.1.1', 'a'],
    ['v0.1.10', 'b'],
  ]);
  assert.match(pinWarning('0.1.1', tags), /FlashRaw v0\.1\.10 is out and the engine pins 0\.1\.1/);
  assert.equal(pinWarning('0.1.10', tags), null);
  assert.equal(pinWarning('0.2.0', tags), null); // published before it was tagged
  assert.match(pinWarning(null, tags), /no longer pins FlashRaw/);
});

test('Argentum pins one rawler commit', () => {
  assert.match(pinnedRawler(readTree('src-tauri/Cargo.toml')) ?? '', /^[0-9a-f]{40}$/);
  assert.equal(pinnedRawler('rawler = { git = "https://example.com/x.git", rev = "abc123" }'), 'abc123');
  assert.equal(pinnedRawler('rawler = "0.7"'), null);
  assert.equal(pinnedRawler('rawler-core = { git = "x", rev = "abc123" }'), null);
  assert.equal(pinnedRawler('# rawler = { git = "x", rev = "abc123" }'), null);
});

// `test` is synchronous, so these runs happen first and their results are asserted below.
const ours = pinnedRawler(readTree('src-tauri/Cargo.toml'));
const shoeboxPinning = (rev) => async () => `[dependencies]\nrawler = { git = "x", rev = "${rev}" }\n`;
const samePin = await rawlerWarning(root, shoeboxPinning(ours));
const otherPin = await rawlerWarning(root, shoeboxPinning('16b9b01068ac1f7a9b5319705a075ef6c7789d7a'));
const noPin = await rawlerWarning(root, async () => '404: Not Found');
const offline = await rawlerWarning(root, async () => {
  throw new TypeError('fetch failed');
});
const noCheckout = await rawlerWarning(join(root, 'no-such-checkout'), shoeboxPinning(ours));

test('a matching rawler pin says nothing', () => {
  assert.equal(samePin, null);
});

test('a different rawler pin names both commits and asks to align them', () => {
  assert.ok(otherPin.includes(ours.slice(0, 7)), otherPin);
  assert.ok(otherPin.includes('16b9b01'), otherPin);
  assert.ok(!otherPin.includes('16b9b010'), otherPin); // short commits, not the full ones
  assert.match(otherPin, /move both to the same commit/);
});

test('a Shoebox file that cannot be read is one line, not a failure', () => {
  assert.match(noPin, /Shoebox/);
  assert.match(offline, /could not read Shoebox's Cargo\.toml \(fetch failed\)/);
  for (const warning of [noPin, offline]) assert.ok(!warning.includes('\n'), warning);
});

test('a checkout without the Cargo.toml has nothing to check', () => {
  assert.equal(noCheckout, null);
});

console.log('');
console.log(`  ${ran - failed}/${ran} passed`);
process.exitCode = failed > 0 ? 1 : 0;

const lockOf = (version, source) =>
  `[[package]]\nname = "little_exif"\nversion = "${version}"\nsource = "${source}"\ndependencies = []\n`;
const FORK = 'git+https://github.com/akhater/little_exif.git?rev=' + 'a'.repeat(40) + '#' + 'a'.repeat(40);
const forkToml = `little_exif = { git = "https://github.com/akhater/little_exif.git", rev = "${'a'.repeat(40)}" }\n`;
const upstreamTags = (...names) => new Map(names.map((name) => [name, 'x']));

test('little_exif: the fork commit is read from Cargo.toml and from Cargo.lock', () => {
  assert.equal(pinnedLittleExif(forkToml), 'a'.repeat(40));
  assert.equal(pinnedLittleExif('little_exif = "0.6.23"'), null);
  assert.equal(pinnedLittleExif('# little_exif = { git = "x", rev = "abc" }'), null);
  assert.deepEqual(lockedLittleExif(lockOf('0.6.23', FORK)), { version: '0.6.23', rev: 'a'.repeat(40) });
  assert.deepEqual(lockedLittleExif(lockOf('0.6.23', 'registry+https://github.com/rust-lang/crates.io-index')), {
    version: '0.6.23',
    rev: null,
  });
});

test('little_exif: this checkout pins the same fork commit in both files', () => {
  const result = littleExifCheck(readTree('src-tauri/Cargo.toml'), readTree('src-tauri/Cargo.lock'), new Map());
  assert.equal(result.failure, undefined);
});

test('little_exif: a fork pinned differently in Cargo.toml and Cargo.lock fails', () => {
  const other = lockOf('0.6.23', FORK.replaceAll('a', 'b'));
  assert.match(littleExifCheck(forkToml, other, new Map()).failure, /pinned at aaaaaaa in Cargo.toml and bbbbbbb/);
  assert.match(
    littleExifCheck('little_exif = "0.6.23"', lockOf('0.6.23', FORK), new Map()).failure,
    /nothing in Cargo.toml/,
  );
  assert.match(
    littleExifCheck(forkToml, lockOf('0.6.23', 'registry+x'), new Map()).failure,
    /the registry in Cargo.lock/,
  );
});

test('little_exif: a newer upstream release warns, the same or an older one does not', () => {
  const lock = lockOf('0.6.23', FORK);
  assert.match(
    littleExifCheck(forkToml, lock, upstreamTags('v0.6.23', 'v0.6.24')).warning,
    /v0\.6\.24 is out and our fork is based on 0\.6\.23/,
  );
  assert.equal(littleExifCheck(forkToml, lock, upstreamTags('v0.6.9', 'v0.6.23')).warning, undefined);
  assert.equal(littleExifCheck(forkToml, lock, upstreamTags('v0.6.22')).warning, undefined);
});

test('little_exif: once the registry crate is back there is nothing to check', () => {
  assert.deepEqual(littleExifCheck('little_exif = "0.7.0"', lockOf('0.7.0', 'registry+x'), upstreamTags('v0.9.0')), {});
});
