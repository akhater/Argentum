// Runs a Rust test command and fails when it ran no test. Ours.
//
// CI runs single tests by their exact name (`--exact`) or a name filter. When
// that test is renamed or moved, cargo runs 0 tests and passes, so a required
// check would go green having checked nothing. This runs the command, passes
// its output through, and fails unless a `test result: ok. N passed` line has
// N of at least 1. The command's own failure is passed on as it is.
//
// Run:  node scripts/tests-ran.mjs <command> [args...]
//       e.g. node ../scripts/tests-ran.mjs cargo test --lib mods::x::tests::y -- --exact
// Test: node scripts/test-tests-ran.mjs
import { spawn } from 'node:child_process';
import { pathToFileURL } from 'node:url';

/** Whether `log` holds a passing test summary that ran at least one test. */
export const testsRan = (log) => /^test result: ok\. [1-9]\d* passed/m.test(log);

/**
 * Runs `command` with `args`, its output passed through to this process's, and
 * resolves to the exit code this script should end with.
 */
export function run(command, args) {
  return new Promise((resolve) => {
    // Only the summary lines are kept: test output can be long.
    let summaries = '';
    const tails = { stdout: '', stderr: '' };
    const keep = (stream, chunk) => {
      const lines = (tails[stream] + chunk).split('\n');
      tails[stream] = lines.pop();
      for (const line of lines) if (line.startsWith('test result:')) summaries += `${line.trimEnd()}\n`;
    };
    const child = spawn(command, args, { stdio: ['inherit', 'pipe', 'pipe'] });
    child.stdout.on('data', (chunk) => {
      process.stdout.write(chunk);
      keep('stdout', chunk.toString());
    });
    child.stderr.on('data', (chunk) => {
      process.stderr.write(chunk);
      keep('stderr', chunk.toString());
    });
    child.on('error', (error) => {
      console.error(`::error::could not run ${command}: ${error.message}`);
      resolve(1);
    });
    child.on('close', (code) => {
      for (const stream of Object.keys(tails)) keep(stream, '\n');
      if (code !== 0) return resolve(code ?? 1);
      if (testsRan(summaries)) return resolve(0);
      console.error(`::error::No test ran: was it renamed or moved? ${[command, ...args].join(' ')}`);
      resolve(1);
    });
  });
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [command, ...args] = process.argv.slice(2);
  if (!command) {
    console.error('usage: node scripts/tests-ran.mjs <command> [args...]');
    process.exitCode = 1;
  } else {
    process.exitCode = await run(command, args);
  }
}
