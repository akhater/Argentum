// Tests for scripts/changelog.mjs: run with `node scripts/test-changelog.mjs`.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { cargoVersion, fold, localDate, readFragments, sectionOf, withVersion } from './changelog.mjs';

const CHANGELOG = `# Changelog

Newest first.

## 26.44.2 — 2026-10-27

### Changed

- **One change.** Already here.

### Fixed

- **One fix.** Already here.
  Second line of it.

## 26.44.1 — 2026-10-27

### Fixed

- **An old fix.**
`;

test('a fragment is named by its section', () => {
  assert.equal(sectionOf('atomic-write.fixed.md'), 'Fixed');
  assert.equal(sectionOf('lazy-locales.removed.md'), 'Removed');
  assert.equal(sectionOf('atomic-write.md'), null);
  assert.equal(sectionOf('atomic-write.bugfix.md'), null);
});

test('fragments land at the end of their section in the top version, as if written there', () => {
  const folded = fold(CHANGELOG, [
    { name: 'b-thumbnails.fixed.md', text: '- **Second fix.**\n' },
    { name: 'a-saves.fixed.md', text: '- **First fix.** Two\n  lines.\n' },
    { name: 'packs.added.md', text: '- **New thing.**\n' },
    { name: 'splash.removed.md', text: '- **Gone.**\n' },
  ]);
  assert.equal(
    folded,
    `# Changelog

Newest first.

## 26.44.2 — 2026-10-27

### Added

- **New thing.**

### Changed

- **One change.** Already here.

### Fixed

- **One fix.** Already here.
  Second line of it.
- **First fix.** Two
  lines.
- **Second fix.**

### Removed

- **Gone.**

## 26.44.1 — 2026-10-27

### Fixed

- **An old fix.**
`,
  );
});

test('no fragments leave CHANGELOG.md as it is', () => {
  assert.equal(fold(CHANGELOG, []), CHANGELOG);
});

test('a fragment with no known section is refused', () => {
  assert.throws(() => fold(CHANGELOG, [{ name: 'oops.md', text: '- x\n' }]), /<topic>\./);
});

test("every fragment in this tree's changelog.d is named right", () => {
  const root = fileURLToPath(new URL('..', import.meta.url));
  for (const { name } of readFragments(root)) {
    assert.ok(sectionOf(name), `changelog.d/${name}: name it <topic>.<section>.md`);
  }
});

test("the version is Cargo.toml's [package] version, not a dependency's", () => {
  const toml =
    '[package]\r\nname = "argentum"\r\nversion = "26.49.4"\r\n\r\n[dependencies]\r\nserde = { version = "1.0" }\r\n';
  assert.equal(cargoVersion(toml), '26.49.4');
  assert.equal(cargoVersion('[workspace]\nversion = "1"\n\n[package]\nname = "a"\nversion = "2.0.0"\n'), '2.0.0');
  assert.throws(() => cargoVersion('[dependencies]\nversion = "1"\n'), /no \[package\] version/);
  const root = fileURLToPath(new URL('..', import.meta.url));
  assert.match(cargoVersion(readFileSync(`${root}src-tauri/Cargo.toml`, 'utf8')), /^\d+\.\d+\.\d+$/);
});

test('a top version that is already the one being cut is left as it is', () => {
  assert.equal(withVersion(CHANGELOG, '26.44.2', '2026-10-28'), CHANGELOG);
});

test('right after a release, entries go under a new heading, not the shipped version', () => {
  const folded = fold(withVersion(CHANGELOG, '26.44.3', '2026-10-28'), [
    { name: 'later.fixed.md', text: '- **A later fix.**\n' },
  ]);
  assert.equal(
    folded,
    `# Changelog

Newest first.

## 26.44.3 — 2026-10-28

### Fixed

- **A later fix.**

## 26.44.2 — 2026-10-27

### Changed

- **One change.** Already here.

### Fixed

- **One fix.** Already here.
  Second line of it.

## 26.44.1 — 2026-10-27

### Fixed

- **An old fix.**
`,
  );
});

test('a changelog with no version yet gets the heading at its end', () => {
  assert.equal(
    withVersion('# Changelog\n\nNewest first.\n', '1.0.0', '2026-01-02'),
    '# Changelog\n\nNewest first.\n\n## 1.0.0 — 2026-01-02\n',
  );
});

test('a version below a newer heading is refused, not added twice', () => {
  assert.throws(
    () => withVersion(CHANGELOG, '26.44.1', '2026-10-28'),
    /26\.44\.1 \(src-tauri\/Cargo\.toml\) is below 26\.44\.2/,
  );
});

test('the heading date is the local calendar date', () => {
  assert.equal(localDate(new Date(2026, 0, 5, 23, 59)), '2026-01-05');
});
