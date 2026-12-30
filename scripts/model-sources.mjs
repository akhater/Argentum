// Says when a source of our AI models has something new: a file changed, added or
// removed where we took ours from, or a newer model from the same makers. Ours.
//
// Downloads cannot show it: they are pinned by SHA-256 and mostly by commit, so they
// go on serving the file we chose. This compares each source as it is today with
// scripts/model-sources.json, the state last looked at. Nothing is ever replaced here:
// a new model changes masks and edits, so it is tested first, then uploaded to both of
// our copies (src-tauri/src/mods/mirror.rs) and pinned like the others.
//
// Exits 1 when there is something to look at, so the weekly run says so. A source that
// cannot be read (offline, busy) is "not checked" and exits 0.
//
// Run:    npm run check:models               (weekly: .github/workflows/downloads.yml)
// Looked: node scripts/model-sources.mjs --update   records today's state, and says it
// Test:   node scripts/test-model-sources.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { fetchRetry } from './fetch-retry.mjs';

const LIST = fileURLToPath(new URL('./model-sources.json', import.meta.url));
const API = 'https://huggingface.co/api/';

/** Model weights; the runtimes and tools some of these repositories also hold are left out. */
const MODEL_FILE = /\.(onnx|onnx_data|onnx\.data|bin|pth|pt|safetensors)$/;

const read = (path) => fetchRetry(`${API}${path}`, { as: 'json', timeoutMs: 30_000 });

/** A repository's model files today: { path: SHA-256 }. */
export async function filesOf(repository, get = read) {
  const tree = await get(`${repository}/tree/main?recursive=true`);
  const models = tree.filter((f) => f.lfs && MODEL_FILE.test(f.path));
  return Object.fromEntries(models.map((f) => [f.path, f.lfs.oid]).sort(([a], [b]) => (a < b ? -1 : 1)));
}

/** The ids of the models a maker publishes under a search word today. */
export async function familyOf({ author, search }, get = read) {
  const found = await get(`models?author=${author}&search=${search}&limit=100`);
  return found.map((m) => m.id).sort();
}

/** What differs between a repository's `known` files and `now`, one line each. */
export const fileNews = (repository, known, now) => [
  ...Object.keys(now)
    .filter((path) => known[path] !== now[path])
    .map((path) => `${repository}: ${path} ${path in known ? 'changed' : 'is new'}`),
  ...Object.keys(known)
    .filter((path) => !(path in now))
    .map((path) => `${repository}: ${path} was removed`),
];

/**
 * Every source of `list` compared with today: { news, notChecked, now }. `now` is `list`
 * with today's state wherever it could be read. Hugging Face answers 401 for a repository
 * that does not exist, so that and 404 are news; every other failure is not checked.
 */
export async function compare(list, get = read) {
  const news = [];
  const notChecked = [];
  const now = structuredClone(list);
  const look = async (name, one) => {
    try {
      await one();
    } catch (error) {
      if (/HTTP 40[14]$/.test(error.message)) news.push(`${name}: gone`);
      else notChecked.push(`${name} (${error.message})`);
    }
  };
  for (const [repository, known] of Object.entries(list.repositories)) {
    await look(repository, async () => {
      now.repositories[repository] = await filesOf(repository, get);
      news.push(...fileNews(repository, known, now.repositories[repository]));
    });
  }
  for (const [at, family] of list.families.entries()) {
    await look(`${family.author} ${family.search}`, async () => {
      now.families[at].known = await familyOf(family, get);
      const added = now.families[at].known.filter((id) => !family.known.includes(id));
      news.push(...added.map((id) => `${id} is new (${family.for})`));
    });
  }
  return { news, notChecked, now };
}

async function main() {
  const list = JSON.parse(readFileSync(LIST, 'utf8'));
  const { news, notChecked, now } = await compare(list);
  const mark = process.env.GITHUB_ACTIONS ? '::warning::' : '  ';
  for (const line of notChecked) console.log(`${mark}not checked: ${line}`);
  for (const line of news) console.log(`${mark}${line}`);
  const sources = Object.keys(list.repositories).length + list.families.length;
  console.log(`Model sources: ${sources - notChecked.length} of ${sources} read, ${news.length} change(s).`);
  if (process.argv.includes('--update')) writeFileSync(LIST, `${JSON.stringify(now, null, 2)}\n`);
  else if (news.length) process.exitCode = 1;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) await main();
