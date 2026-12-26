// Tests for scripts/fetch-retry.mjs, with a stubbed fetch and no waiting.
//
// Run:  npm run test:checks   (or node scripts/test-fetch-retry.mjs)

import assert from 'node:assert/strict';

import { fetchRetry } from './fetch-retry.mjs';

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

const URL = 'https://example.test/file';

/** A fetch that answers from `answers` in turn (a Response, or an Error to throw), and the waits asked for. */
function stub(...answers) {
  const calls = [];
  const waits = [];
  const fetch = async (url, init) => {
    calls.push({ url, init });
    const answer = answers[Math.min(calls.length, answers.length) - 1];
    if (answer instanceof Error) throw answer;
    return answer();
  };
  const wait = async (ms) => void waits.push(ms);
  return { calls, waits, options: { fetch, wait } };
}

const status =
  (code, headers = {}) =>
  () =>
    new Response('no', { status: code, headers });
const body = (content) => () => new Response(content);
const offline = () => new TypeError('fetch failed', { cause: { code: 'ECONNRESET' } });

await test('503 then 200 passes, after one wait of 1 s', async () => {
  const s = stub(status(503), body('rows'));
  assert.equal(await fetchRetry(URL, s.options), 'rows');
  assert.equal(s.calls.length, 2);
  assert.deepEqual(s.waits, [1000]);
});

await test('503 four times fails with the URL and status, after waits of 1, 3 and 9 s', async () => {
  const s = stub(status(503));
  await assert.rejects(fetchRetry(URL, s.options), { message: `${URL}: HTTP 503` });
  assert.equal(s.calls.length, 4);
  assert.deepEqual(s.waits, [1000, 3000, 9000]);
});

await test('429 and a network error are retried', async () => {
  const s = stub(status(429), offline(), body('rows'));
  assert.equal(await fetchRetry(URL, s.options), 'rows');
  assert.equal(s.calls.length, 3);
});

await test('a network error that stays fails with the URL, the code and its cause', async () => {
  const s = stub(offline());
  await assert.rejects(fetchRetry(URL, s.options), (error) => {
    assert.equal(error.message, `${URL}: ECONNRESET`);
    assert.equal(error.cause.code, 'ECONNRESET');
    return true;
  });
  assert.equal(s.calls.length, 4);
});

await test('a body that breaks off is retried', async () => {
  const broken = () => ({
    ok: true,
    text: async () => {
      throw new TypeError('terminated');
    },
  });
  const s = stub(broken, body('rows'));
  assert.equal(await fetchRetry(URL, s.options), 'rows');
  assert.equal(s.calls.length, 2);
});

await test('404 and 403 fail at once, with one call', async () => {
  for (const code of [404, 403]) {
    const s = stub(status(code));
    await assert.rejects(fetchRetry(URL, s.options), { message: `${URL}: HTTP ${code}` });
    assert.equal(s.calls.length, 1);
    assert.deepEqual(s.waits, []);
  }
});

await test('Retry-After sets the wait, in seconds or as a date, and no longer than 60 s', async () => {
  const soon = new Date(Date.now() + 20_000).toUTCString();
  const s = stub(
    status(429, { 'retry-after': '7' }),
    status(503, { 'retry-after': soon }),
    status(503, { 'retry-after': '3600' }),
    body('rows'),
  );
  await fetchRetry(URL, s.options);
  assert.equal(s.waits[0], 7000);
  assert.ok(s.waits[1] > 15_000 && s.waits[1] <= 20_000, `waited ${s.waits[1]}`);
  assert.equal(s.waits[2], 60_000);
});

await test('a body is returned unchanged: text, bytes and JSON', async () => {
  const bytes = new Uint8Array([0, 255, 13, 10, 0]);
  assert.equal(await fetchRetry(URL, stub(body('a\r\nb\n')).options), 'a\r\nb\n');
  assert.deepEqual(await fetchRetry(URL, { ...stub(body(bytes)).options, as: 'bytes' }), bytes);
  assert.deepEqual(await fetchRetry(URL, { ...stub(body('{"a":1}')).options, as: 'json' }), { a: 1 });
});

await test('headers are sent, and every attempt has its own time limit', async () => {
  const s = stub(status(500), body('rows'));
  await fetchRetry(URL, { ...s.options, headers: { Accept: 'x' } });
  assert.deepEqual(s.calls[0].init.headers, { Accept: 'x' });
  assert.notEqual(s.calls[0].init.signal, s.calls[1].init.signal);
});

console.log(`\n${ran - failed}/${ran} passed`);
process.exitCode = failed ? 1 : 0;
