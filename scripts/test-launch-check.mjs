// Tests for scripts/launch-check.mjs: the verdict, on the way 26.48.1 failed and on a good start.
//
// Run:  npm run test:checks   (or node scripts/test-launch-check.mjs)

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { READY, executable, logDir, verdict } from './launch-check.mjs';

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

test('a start that called in and kept running passes', () => {
  assert.deepEqual(verdict({ readyMs: 2400, exit: null, panics: [], crashLog: null }), []);
});

test("26.48.1's start fails: a panic, a crash log and an exit", () => {
  const failures = verdict({
    readyMs: null,
    exit: { code: 101, signal: null },
    panics: ['PANIC! at src/lib.rs:1859:13 - there is no reactor running'],
    crashLog: 'there is no reactor running',
  });
  assert.equal(failures.length, 3);
  assert.match(failures[0], /exited on its own \(code 101\) before the interface called in/);
});

test('an abort is named by its signal', () => {
  assert.match(
    verdict({ readyMs: 900, exit: { code: null, signal: 'SIGABRT' }, panics: [], crashLog: null })[0],
    /signal SIGABRT/,
  );
});

test('a start that never calls in fails', () => {
  assert.match(verdict({ readyMs: null, exit: null, panics: [], crashLog: null })[0], /did not call in/);
});

test('a panic a worker caught still fails the start', () => {
  assert.equal(verdict({ readyMs: 900, exit: null, panics: ['PANIC! at x'], crashLog: null }).length, 1);
});

test("the log folder is Tauri's app_log_dir on each system", () => {
  const id = 'co.argentum.editor';
  assert.equal(logDir('linux', id, '/h', null), join('/h', '.local', 'share', id, 'logs'));
  assert.equal(logDir('darwin', id, '/h', null), join('/h', 'Library', 'Logs', id));
  assert.equal(logDir('win32', id, 'C:/h', 'C:/h/AppData/Local'), join('C:/h/AppData/Local', id, 'logs'));
});

test('a macOS bundle is started by the executable inside it, anything else as given', () => {
  const bundle = join('release', 'bundle', 'macos', 'Argentum.app');
  assert.equal(executable(bundle), join(bundle, 'Contents', 'MacOS', 'Argentum'));
  assert.equal(executable('release/Argentum.exe'), 'release/Argentum.exe');
  assert.equal(executable('debug/Argentum'), 'debug/Argentum');
});

test('the app logs the ready line the check waits for', () => {
  const lib = readFileSync(new URL('../src-tauri/src/lib.rs', import.meta.url), 'utf8');
  assert.ok(lib.includes(`"${READY}"`), `src-tauri/src/lib.rs no longer logs "${READY}"`);
});

console.log(`\n${ran - failed}/${ran} passed`);
if (failed) process.exitCode = 1;
