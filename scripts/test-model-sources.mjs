// Tests for scripts/model-sources.mjs, against made-up sources and the committed lists.
//
// Run:  npm run test:checks   (or node scripts/test-model-sources.mjs)

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import { readList } from './check-downloads.mjs';
import { compare } from './model-sources.mjs';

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

const LIST = {
  repositories: { 'models/a/b': { 'm.onnx': 'one', 'old.onnx': 'two' } },
  families: [{ author: 'maker', search: 'sam', for: 'masks', known: ['maker/sam2'] }],
};
const lfs = (path, oid) => ({ path, lfs: { oid } });
const source = (files, ids) => async (path) => (path.startsWith('models?') ? ids.map((id) => ({ id })) : files);
const failing = (message) => async (path) => {
  throw new Error(`https://huggingface.co/api/${path}: ${message}`);
};
const SAME = [lfs('m.onnx', 'one'), lfs('old.onnx', 'two')];

await test('sources that have not moved say nothing', async () => {
  const { news, notChecked } = await compare(LIST, source(SAME, ['maker/sam2']));
  assert.deepEqual([news, notChecked], [[], []]);
});

await test('a changed, a new and a removed model are each named, other files are not', async () => {
  const files = [lfs('m.onnx', 'other'), lfs('new.onnx', 'three'), lfs('runtime.dll', 'x'), { path: 'README.md' }];
  const { news } = await compare(LIST, source(files, ['maker/sam2']));
  assert.deepEqual(news, [
    'models/a/b: m.onnx changed',
    'models/a/b: new.onnx is new',
    'models/a/b: old.onnx was removed',
  ]);
});

await test('a newer model from the same maker is named once, then known', async () => {
  const today = source(SAME, ['maker/sam3', 'maker/sam2']);
  const { news, now } = await compare(LIST, today);
  assert.deepEqual(news, ['maker/sam3 is new (masks)']);
  assert.deepEqual((await compare(now, today)).news, []);
});

await test('a source that is gone is news; one that cannot be read is not checked, and keeps its state', async () => {
  for (const status of ['HTTP 404', 'HTTP 401']) {
    assert.equal((await compare(LIST, failing(status))).news[0], 'models/a/b: gone');
  }
  for (const trouble of ['HTTP 429', 'HTTP 503', 'ENOTFOUND']) {
    const { news, notChecked, now } = await compare(LIST, failing(trouble));
    assert.deepEqual(news, [], trouble);
    assert.equal(notChecked.length, 2, trouble);
    assert.deepEqual(now, LIST);
  }
});

await test('every Hugging Face source a file comes from is watched, with that file as we use it', () => {
  const committed = JSON.parse(readFileSync(new URL('./model-sources.json', import.meta.url), 'utf8'));
  const addresses = readList(readFileSync(new URL('../src-tauri/download-addresses.tsv', import.meta.url), 'utf8'));
  let seen = 0;
  for (const { url, sha256 } of addresses) {
    const [, repository, path] = url.match(/^https:\/\/huggingface\.co\/([^/]+\/[^/]+)\/resolve\/[^/]+\/([^?]+)/) ?? [];
    if (!repository || repository.startsWith('akhater77/')) continue;
    const known = committed.repositories[`models/${repository}`];
    assert.ok(known, `${repository} is not in scripts/model-sources.json`);
    if (!/\.(onnx|onnx_data|bin)$/.test(path)) continue;
    assert.equal(known[path], sha256, `${repository}: ${path}`);
    seen += 1;
  }
  assert.ok(seen > 20, `${seen} files`);
});

console.log(`\n  ${ran - failed}/${ran} passed`);
process.exitCode = failed ? 1 : 0;
