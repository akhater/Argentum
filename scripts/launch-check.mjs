// Starts the built app once, on a fresh profile, and fails when it does not stay up. Ours.
//
// 26.48.1 crashed at every start: the first call from the interface,
// `frontend_ready`, panicked on the main thread. Every check was green, because
// none of them started the app. This one does, in CI: in app.yml on the debug
// build the unit test job already compiles, and in build.yml on each Windows and
// macOS release build, before the release notes go out.
//
// It passes when the app logs `READY` (the end of `frontend_ready`, so the
// window is shown and the interface has called in) and is still running
// `STAY_UP_MS` later. It fails when the app exits on its own, logs a panic,
// leaves a `crash.log` (mods/crash_log.rs), or is not ready within `READY_MS`.
// The app's output and its `app.log` are both read: a Windows release build
// has no console.
//
// A debug build loads the interface from `devUrl` in tauri.conf.json, so the
// built `dist/` is served there with `vite preview`; a release build carries
// its own (`--release`). On Linux and macOS the profile is a new empty HOME. On
// Windows the app finds its folders through the shell, not HOME, so it runs on
// the machine's profile, which must not hold the app's folders yet: on a CI
// runner it is new. On Linux run it under a display and a session bus:
// `dbus-run-session -- xvfb-run -a node scripts/launch-check.mjs <app>`. A macOS
// `.app` is started by the executable inside it, not with `open`, so its exit
// and output are seen.
//
// Run:  node scripts/launch-check.mjs <built app> [--release]
// Test: node scripts/test-launch-check.mjs
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

/** The line `frontend_ready` logs once the window is shown (src-tauri/src/lib.rs). */
export const READY = 'Launch check: frontend ready, window shown';

/** The prefix of the line the panic hook logs (src-tauri/src/mods/crash_log.rs). */
export const PANIC = 'PANIC!';

/** The file the panic hook appends every panic to (src-tauri/src/mods/crash_log.rs). */
export const CRASH_LOG = 'crash.log';

/** The app's log, emptied at every start (`LOG_FILE` in src-tauri/src/lib.rs). */
const APP_LOG = 'app.log';

/** How long the app gets from its start to the interface calling in. */
const READY_MS = 30_000;

/** How long it must keep running after that: 26.48.1 died within a second. */
const STAY_UP_MS = 5_000;

/** How long `vite preview` gets to serve the interface. */
const SERVE_MS = 30_000;

/** The file to run for the built app at `app`: inside a macOS bundle, the one named like it. */
export function executable(app) {
  return app.endsWith('.app') ? join(app, 'Contents', 'MacOS', basename(app, '.app')) : app;
}

/**
 * The folder holding `app.log` and `crash.log`: Tauri's `app_log_dir` for
 * `identifier` on `platform`, with `home` as the user's home folder.
 */
export function logDir(platform, identifier, home, localAppData) {
  if (platform === 'win32') return join(localAppData, identifier, 'logs');
  if (platform === 'darwin') return join(home, 'Library', 'Logs', identifier);
  return join(home, '.local', 'share', identifier, 'logs');
}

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

const readIfThere = (path) => (existsSync(path) ? readFileSync(path, 'utf8') : null);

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

/** Starts `app` with `env` and watches it; resolves to the verdict's inputs. */
async function watch(app, env, logs) {
  const started = Date.now();
  const child = spawn(resolve(executable(app)), [], { env, stdio: ['ignore', 'pipe', 'pipe'] });
  let readyMs = null;
  const panics = new Set();
  let exit = null;
  let onReady;
  const ready = new Promise((done) => (onReady = done));
  const exited = new Promise((done) =>
    child.once('exit', (code, signal) => {
      exit = { code, signal };
      done();
    }),
  );
  const see = (line) => {
    if (line.includes(PANIC)) panics.add(line.trim().replace(/^.*?PANIC!/, PANIC));
    if (readyMs == null && line.includes(READY)) {
      readyMs = Date.now() - started;
      onReady();
    }
  };
  for (const stream of [child.stdout, child.stderr]) {
    let rest = '';
    stream.setEncoding('utf8');
    stream.on('data', (chunk) => {
      const lines = (rest + chunk).split('\n');
      rest = lines.pop();
      for (const line of lines) {
        console.log(`  | ${line}`);
        see(line);
      }
    });
  }
  // A Windows release build writes nothing to its output: read its log as well.
  const poll = setInterval(() => (readIfThere(join(logs, APP_LOG)) ?? '').split('\n').forEach(see), 250);

  await Promise.race([ready, exited, delay(READY_MS)]);
  if (readyMs != null) {
    console.log(`The interface called in after ${readyMs} ms; watching for ${STAY_UP_MS / 1000} s more.`);
    await Promise.race([exited, delay(STAY_UP_MS)]);
  }
  const ended = exit;
  await stop(child);
  clearInterval(poll);
  (readIfThere(join(logs, APP_LOG)) ?? '').split('\n').forEach(see);
  return { readyMs, exit: ended, panics: [...panics] };
}

async function main([app, mode]) {
  if (!app || !existsSync(executable(app)))
    throw new Error(`usage: node scripts/launch-check.mjs <built app> [--release], not found: ${app}`);
  const release = mode === '--release';
  const { identifier, build } = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));

  const env = { ...process.env, RUST_BACKTRACE: '1' };
  let home = homedir();
  if (process.platform !== 'win32') {
    home = mkdtempSync(join(tmpdir(), 'argentum-launch-'));
    env.HOME = home;
    for (const name of ['XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_CACHE_HOME', 'XDG_STATE_HOME']) delete env[name];
  }
  const logs = logDir(process.platform, identifier, home, process.env.LOCALAPPDATA);
  if (existsSync(logs)) throw new Error(`${logs} already exists: the profile is not new`);

  let server = null;
  if (!release) {
    if (!existsSync('dist/index.html')) throw new Error('dist/index.html is missing: run `npm run build` first');
    const port = new URL(build.devUrl).port;
    server = spawn(process.execPath, ['node_modules/vite/bin/vite.js', 'preview', '--port', port, '--strictPort'], {
      stdio: 'ignore',
    });
  }
  try {
    if (server) await waitForServer(build.devUrl, SERVE_MS);
    console.log(`Starting ${app}; its log folder is ${logs}`);
    const seen = await watch(app, env, logs);
    const failures = verdict({ ...seen, crashLog: readIfThere(join(logs, CRASH_LOG)) });
    if (failures.length) {
      for (const failure of failures) console.log(`::error::launch check: ${failure.replaceAll('\n', '%0A')}`);
      process.exitCode = 1;
    } else {
      console.log(
        `Launch check passed: ready in ${seen.readyMs} ms, still running ${STAY_UP_MS / 1000} s later, no panic.`,
      );
    }
  } finally {
    if (server) await stop(server);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((error) => {
    console.log(`::error::launch check: ${error.message}`);
    process.exitCode = 1;
  });
}
