// Tests for scripts/check-compat-corpus.mjs, on the real corpus and on a folder made here.
//
// Run:  npm run test:checks   (or node scripts/test-check-compat-corpus.mjs)

import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

import { FOLDER_FILES, cargoVersion, problems } from './check-compat-corpus.mjs';

let failed = 0;
const test = (name, fn) => {
  try {
    fn();
    console.log(`  ok    ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`  FAIL  ${name}`);
    for (const line of String(error.message ?? error).split('\n')) console.log(`          ${line}`);
  }
};

const corpus = (version, files) => {
  const root = mkdtempSync(join(tmpdir(), 'compat-'));
  mkdirSync(join(root, version), { recursive: true });
  mkdirSync(join(root, 'snapshots'));
  for (const file of files) writeFileSync(join(root, version, file), '{}');
  writeFileSync(join(root, 'snapshots', `${version}.txt`), '');
  return root;
};

test('a version with no folder is named, folder and snapshot', () => {
  const found = problems('99.99.9', undefined, corpus('26.1.1', FOLDER_FILES));
  assert.equal(found.length, FOLDER_FILES.length + 1);
  assert.match(found.join('\n'), /compat\/99\.99\.9\/settings\.json is missing/);
  assert.match(found.join('\n'), /snapshots\/99\.99\.9\.txt is missing/);
});

test("the script reads the [package] version, not another table's", () => {
  const root = mkdtempSync(join(tmpdir(), 'compat-'));
  mkdirSync(join(root, 'src-tauri'));
  const toml = '[workspace.package]\nversion = "1.0.0"\n\n[package]\nversion = "2.0.0"\n';
  writeFileSync(join(root, 'src-tauri', 'Cargo.toml'), toml);
  const script = fileURLToPath(new URL('./check-compat-corpus.mjs', import.meta.url));
  const run = spawnSync(process.execPath, [script], { cwd: root, encoding: 'utf8' });
  assert.match(run.stderr, /not ready for 2\.0\.0/);
});

test('a complete folder passes', () => {
  assert.deepEqual(problems('26.1.1', '26.1.1', corpus('26.1.1', FOLDER_FILES)), []);
});

test('a folder without the processing settings file is named', () => {
  const found = problems('26.1.1', undefined, corpus('26.1.1', FOLDER_FILES.slice(0, 2)));
  assert.deepEqual(found, ['src-tauri/fixtures/compat/26.1.1/argentum-processing.json is missing']);
});

test('a tag that is not the Cargo.toml version fails', () => {
  assert.match(problems('26.1.1', '26.1.2', corpus('26.1.1', FOLDER_FILES))[0], /tagged 26\.1\.2/);
});

test('the version is read from Cargo.toml', () => {
  assert.equal(cargoVersion('[package]\nname = "x"\nversion = "26.47.4"\n'), '26.47.4');
});

// A run with no tag builds the development version, which has no folder yet.
test('release.yml checks the corpus only when the run has a tag', () => {
  const workflow = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  const guarded = /- name: Corpus folder for this version\r?\n\s+if: inputs\.tag != ''\r?\n/;
  assert.match(workflow, guarded);
});

process.exit(failed ? 1 : 0);
