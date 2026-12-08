// Tests for scripts/release-draft.mjs.
//
// Run:  npm run test:checks   (or node scripts/test-release-draft.mjs)

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

import { pickDraft } from './release-draft.mjs';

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

const RELEASES = [
  { tag_name: '26.49.4', draft: true, id: 270001, target_commitish: 'b81538564310820ad1a9a773bbd8aae5368754da' },
  { tag_name: '26.49.3', draft: false, id: 269000, target_commitish: '6325cd33b' },
];

test('the draft with the tag gives its id and the commit it targets', () => {
  assert.deepEqual(pickDraft(RELEASES, '26.49.4'), {
    id: '270001',
    target: 'b81538564310820ad1a9a773bbd8aae5368754da',
  });
});

test('a published release is refused: its installers would go out before the launch check', () => {
  assert.throws(() => pickDraft(RELEASES, '26.49.3'), /26\.49\.3 is already published.*--draft/);
});

test('a draft on a branch is refused: publishing would tag whatever the branch points at by then', () => {
  const onMain = [{ tag_name: '26.50.1', draft: true, id: 271000, target_commitish: 'main' }];
  assert.throws(() => pickDraft(onMain, '26.50.1'), /26\.50\.1 targets main, not a commit.*--target <merge sha>/);
});

test('a short sha is refused too: only the full 40-character sha names one commit for good', () => {
  const short = [{ tag_name: '26.50.1', draft: true, id: 271000, target_commitish: 'b81538564' }];
  assert.throws(() => pickDraft(short, '26.50.1'), /targets b81538564, not a commit/);
});

test('a tag with no release says how to create the draft', () => {
  assert.throws(() => pickDraft(RELEASES, '26.50.1'), /gh release create 26\.50\.1 --draft --target/);
});

// The jobs after the builds must run the scripts of the released commit, not of the run's branch.
test('every job after the draft checks out the commit being released', () => {
  const workflow = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  for (const job of ['corpus', 'downloads', 'installer-size', 'issues']) {
    const body = workflow.split(new RegExp(`^  ${job}:`, 'm'))[1].split(/^  [a-z]/m)[0];
    assert.ok(body.includes('ref: ${{ needs.draft.outputs.sha }}'), `${job} checks out another commit`);
    assert.ok(/needs: (draft$|\[draft,)/m.test(body), `${job} does not need draft`);
  }
});

console.log('');
console.log(`  ${ran - failed}/${ran} passed`);
process.exitCode = failed > 0 ? 1 : 0;
