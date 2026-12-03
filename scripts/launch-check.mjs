// Starts the built app once, on a fresh profile, and fails when it does not stay up. Ours.
//
// 26.48.1 crashed at every start: the first call from the interface,
// `frontend_ready`, panicked on the main thread. Every check was green, because
// none of them started the app. This one does, in CI (app.yml), on the debug
// build the unit test job already compiles.
//
// It passes when the app logs `READY` (the end of `frontend_ready`, so the
// window is shown and the interface has called in) and is still running
// `STAY_UP_MS` later. It fails when the app exits on its own, logs a panic,
// leaves a `crash.log` (mods/crash_log.rs), or is not ready within `READY_MS`.
//
// A debug build loads the interface from `devUrl` in tauri.conf.json, so the
// built `dist/` is served there with `vite preview`, as a release would load it.
// The profile is a new empty HOME, so nothing of a previous run or of the
// machine's user is read: Linux and macOS only (Windows finds its folders
// through the shell, not HOME). On Linux run it under a display and a session
// bus: `dbus-run-session -- xvfb-run -a node scripts/launch-check.mjs <app>`.
//
// Run:  node scripts/launch-check.mjs src-tauri/target/debug/Argentum
// Test: node scripts/test-launch-check.mjs
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

/** The line `frontend_ready` logs once the window is shown (src-tauri/src/lib.rs). */
export const READY = 'Launch check: frontend ready, window shown';

/** The prefix of the line the panic hook logs (src-tauri/src/mods/crash_log.rs). */
export const PANIC = 'PANIC!';

/** The file the panic hook appends every panic to (src-tauri/src/mods/crash_log.rs). */
export const CRASH_LOG = 'crash.log';

/** How long the app gets from its start to the interface calling in. */
const READY_MS = 30_000;

/** How long it must keep running after that: 26.48.1 died within a second. */
const STAY_UP_MS = 5_000;

/** How long `vite preview` gets to serve the interface. */
const SERVE_MS = 30_000;

/**
 * What went wrong, as one line each; empty when the launch passed.
 * `exit` is how the app ended before it was stopped ({ code, signal }), or null.
 */
export function verdict({ readyMs, exit, panics, crashLog }) {
  const failures = [];
  if (exit) {
    const how = exit.signal ? `signal ${exit.signal}` : `code ${exit.code}`;
    failures.push(`the app exited on its own (${how})${readyMs == null ? ' before the interface called in' : ''}`);
  } else if (readyMs == null) {
    failures.push(`the interface did not call in within ${READY_MS / 1000} s`);
  }
  for (const line of panics) failures.push(`panic: ${line}`);
  if (crashLog) failures.push(`${CRASH_LOG} was written:\n${crashLog.trim()}`);
  return failures;
}

/** Every `crash.log` under `dir`, read; null when there is none. */
export function findCrashLog(dir) {
  const found = [];
  const walk = (folder) => {
    for (const entry of readdirSync(folder, { withFileTypes: true })) {
      const path = join(folder, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.name === CRASH_LOG) found.push(`${path}\n${readFileSync(path, 'utf8')}`);
    }
  };
  walk(dir);
  return found.length ? found.join('\n') : null;
}

const delay = (ms) => new Promise((done) => setTimeout(done, ms));

/** Waits until `url` answers 200, or throws after `ms`. */
async function waitForServer(url, ms) {
  const until = Date.now() + ms;
  while (Date.now() < until) {
    try {
      const response = await fetch(url, { signal: AbortSignal.timeout(2_000) });
      await response.body?.cancel();
      if (response.ok) return;
    } catch {
      // Not up yet.
    }
    await delay(250);
  }
  throw new Error(`${url} did not answer within ${ms / 1000} s`);
}

/** Stops `child` and waits for it, forcibly after five seconds. */
async function stop(child) {
  if (child.exitCode != null || child.signalCode != null) return;
  const ended = new Promise((done) => child.once('exit', done));
  child.kill('SIGTERM');
  if ((await Promise.race([ended.then(() => true), delay(5_000).then(() => false)])) === false) {
    child.kill('SIGKILL');
    await ended;
  }
}

async function main(app) {
  if (!app || !existsSync(app)) throw new Error(`usage: node scripts/launch-check.mjs <built app>, not found: ${app}`);
  if (!existsSync('dist/index.html')) throw new Error('dist/index.html is missing: run `npm run build` first');
  const { devUrl } = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8')).build;
  const port = new URL(devUrl).port;

  const server = spawn(process.execPath, ['node_modules/vite/bin/vite.js', 'preview', '--port', port, '--strictPort'], {
    stdio: 'ignore',
  });
  try {
    await waitForServer(devUrl, SERVE_MS);

    const home = mkdtempSync(join(tmpdir(), 'argentum-launch-'));
    const env = { ...process.env, HOME: home, RUST_BACKTRACE: '1' };
    for (const name of ['XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_CACHE_HOME', 'XDG_STATE_HOME']) delete env[name];
    console.log(`Starting ${app} with the empty profile ${home}`);

    const started = Date.now();
    const child = spawn(resolve(app), [], { env, stdio: ['ignore', 'pipe', 'pipe'] });
    let readyMs = null;
    const panics = [];
    let exit = null;
    let onReady;
    const ready = new Promise((done) => (onReady = done));
    const exited = new Promise((done) =>
      child.once('exit', (code, signal) => {
        exit = { code, signal };
        done();
      }),
    );
    for (const stream of [child.stdout, child.stderr]) {
      let rest = '';
      stream.setEncoding('utf8');
      stream.on('data', (chunk) => {
        const lines = (rest + chunk).split('\n');
        rest = lines.pop();
        for (const line of lines) {
          console.log(`  | ${line}`);
          if (line.includes(PANIC)) panics.push(line.trim());
          if (readyMs == null && line.includes(READY)) {
            readyMs = Date.now() - started;
            onReady();
          }
        }
      });
    }

    await Promise.race([ready, exited, delay(READY_MS)]);
    if (readyMs != null) {
      console.log(`The interface called in after ${readyMs} ms; watching for ${STAY_UP_MS / 1000} s more.`);
      await Promise.race([exited, delay(STAY_UP_MS)]);
    }
    const ended = exit;
    await stop(child);

    const failures = verdict({ readyMs, exit: ended, panics, crashLog: findCrashLog(home) });
    if (failures.length) {
      for (const failure of failures) console.log(`::error::launch check: ${failure.replaceAll('\n', '%0A')}`);
      process.exitCode = 1;
    } else {
      console.log(`Launch check passed: ready in ${readyMs} ms, still running ${STAY_UP_MS / 1000} s later, no panic.`);
    }
  } finally {
    await stop(server);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv[2]).catch((error) => {
    console.log(`::error::launch check: ${error.message}`);
    process.exitCode = 1;
  });
}
