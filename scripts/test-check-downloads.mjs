// Tests for scripts/check-downloads.mjs, against a local server and the committed list.
//
// Run:  npm run test:checks   (or node scripts/test-check-downloads.mjs)

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';

import { answers, check, exitCodeFor, isOurLoss, readList } from './check-downloads.mjs';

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

const server = createServer((request, response) => {
  if (request.url === '/file') {
    response.writeHead(request.headers.range ? 206 : 200).end('x');
  } else if (request.url === '/large') {
    response.writeHead(302, { Location: '/file', 'X-Linked-ETag': `"${'a'.repeat(64)}"` }).end();
  } else {
    response.writeHead(404).end();
  }
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const base = `http://127.0.0.1:${server.address().port}`;

await test('an address that serves its file answers; a missing one says why', async () => {
  assert.equal(await answers(`${base}/file`), null);
  assert.equal(await answers(`${base}/gone`), 'HTTP 404');
  assert.ok(await answers('http://127.0.0.1:9/nothing-listens-here'));
});

await test('an address that names another file than the pinned one is caught', async () => {
  assert.equal(await answers(`${base}/large`, 'a'.repeat(64)), null);
  assert.equal(await answers(`${base}/large`, 'b'.repeat(64)), 'serves another file');
});

await test('a copy of ours is lost only when its host says so', () => {
  const ours = 'https://huggingface.co/akhater77/argentum-models/resolve/x/m.onnx';
  for (const error of ['HTTP 404', 'HTTP 401', 'serves another file'])
    assert.ok(isOurLoss({ url: ours, error }), error);
  for (const error of [null, 'HTTP 429', 'HTTP 503', 'ECONNRESET'])
    assert.ok(!isOurLoss({ url: ours, error }), String(error));
  assert.ok(!isOurLoss({ url: 'https://example.com/m.onnx', error: 'HTTP 404' }));
});

await test('a file is lost only when none of its addresses answers', async () => {
  const entries = [
    { name: 'kept.onnx', url: `${base}/gone` },
    { name: 'kept.onnx', url: `${base}/file` },
    { name: 'lost.onnx', url: `${base}/gone` },
    { name: 'lost.onnx', url: `${base}/also-gone` },
  ];
  const { results, lost } = await check(entries);
  assert.deepEqual(
    results.map((r) => r.error),
    ['HTTP 404', null, 'HTTP 404', 'HTTP 404'],
  );
  assert.deepEqual(lost, ['lost.onnx']);
});

await test('the run fails only when a file has no address left or a copy of ours is lost', () => {
  assert.equal(exitCodeFor([], []), 0);
  assert.equal(exitCodeFor(['lost.onnx'], []), 1);
  assert.equal(exitCodeFor([], [{ name: 'ours.onnx' }]), 1);
});

await test('the committed list gives each file both of our copies, and its checksum', () => {
  const text = readFileSync(new URL('../src-tauri/download-addresses.tsv', import.meta.url), 'utf8');
  const entries = readList(text);
  assert.ok(entries.length > 80, `${entries.length} addresses`);
  const byName = new Map();
  for (const e of entries) byName.set(e.name, [...(byName.get(e.name) ?? []), e]);
  for (const [name, addresses] of byName) {
    for (const host of ['https://huggingface.co/akhater77/', 'https://github.com/akhater/'])
      assert.equal(addresses.filter((e) => e.url.startsWith(host)).length, 1, `${name} at ${host}`);
    for (const e of addresses) {
      assert.ok(e.url.startsWith('https://'), e.url);
      assert.match(e.sha256, /^[0-9a-f]{64}$/, name);
    }
  }
});

server.close();
console.log(`\n  ${ran - failed}/${ran} passed`);
process.exitCode = failed ? 1 : 0;
