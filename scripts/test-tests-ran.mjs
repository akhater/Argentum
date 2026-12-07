// Tests for scripts/tests-ran.mjs.
//
// Run:  npm run test:checks   (or node scripts/test-tests-ran.mjs)

import assert from 'node:assert/strict';

import { run, testsRan } from './tests-ran.mjs';

let ran = 0;
let failed = 0;
const test = async (name, fn) => {
  ran += 1;
  try {
    await fn();
    console.log(`  ok    ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`  FAIL  ${name}`);
    for (const line of String(error.message ?? error).split('\n')) console.log(`          ${line}`);
  }
};

/** A command that prints `out` and exits with `code`, as cargo test would. */
const fake = (out, code = 0) =>
  run(process.execPath, ['-e', `process.stdout.write(${JSON.stringify(out)}); process.exitCode = ${code};`]);

await test('one test passed counts as a run', () => {
  assert.ok(
    testsRan(
      'running 1 test\ntest a::b ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2412 filtered out; finished in 3.10s\n',
    ),
  );
});

await test('0 passed does not, which is what a renamed test gives with --exact', () => {
  assert.ok(
    !testsRan(
      'running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 2413 filtered out; finished in 0.00s\n',
    ),
  );
});

await test('a run with no summary at all does not', () => {
  assert.ok(!testsRan('error: no such command\n'));
});

await test('10 passed is a run; the count is not read as 1 then 0', () => {
  assert.ok(testsRan('test result: ok. 10 passed; 0 failed\n'));
});

await test('several binaries: one that ran a test is enough', () => {
  assert.ok(testsRan('test result: ok. 0 passed; 0 failed\ntest result: ok. 3 passed; 0 failed\n'));
});

await test('the command passing with one test exits 0', async () => {
  assert.equal(await fake('test result: ok. 1 passed; 0 failed\n'), 0);
});

await test('the command passing with no test exits 1', async () => {
  assert.equal(await fake('test result: ok. 0 passed; 0 failed; 5 filtered out\n'), 1);
});

await test('a summary on the last line with no newline still counts', async () => {
  assert.equal(await fake('test result: ok. 2 passed; 0 failed'), 0);
});

await test("the command's own failure is passed on", async () => {
  assert.equal(await fake('test result: FAILED. 0 passed; 1 failed\n', 101), 101);
});

await test('a command that cannot start fails', async () => {
  assert.equal(await run('no-such-command-for-tests-ran', []), 1);
});

console.log('');
console.log(`  ${ran - failed}/${ran} passed`);
process.exitCode = failed > 0 ? 1 : 0;
