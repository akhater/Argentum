// Tests for scripts/release-issues.mjs, on the data GitHub returned for issue #529 and PR #530:
// the PR closed #529, and the closer on the issue's timeline was the PR's commit.
//
// Run:  npm run test:checks   (or node scripts/test-release-issues.mjs)

import assert from 'node:assert/strict';

import {
  closesIssues,
  fixCommits,
  issuesClosedBy,
  mergedComment,
  releasedComment,
  tagContains,
} from './release-issues.mjs';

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

test('the issues a merged PR closes (#530 closes #529)', () => {
  assert.deepEqual(issuesClosedBy({ closingIssuesReferences: { nodes: [{ number: 529, state: 'CLOSED' }] } }), [529]);
  assert.deepEqual(issuesClosedBy({ closingIssuesReferences: { nodes: [] } }), []);
  assert.deepEqual(issuesClosedBy(null), []);
});

test('the fix commits on an issue timeline: a commit closer and a merged-PR closer', () => {
  const nodes = [
    { closer: { __typename: 'Commit', oid: '969328bcab56d2ef7ec77781325427180ee6c95a' } },
    { closer: { __typename: 'PullRequest', mergeCommit: { oid: '41ddd1a226005d9d847126137b9d9009af71bc6f' } } },
    { closer: null },
    {},
  ];
  assert.deepEqual(fixCommits(nodes), [
    '969328bcab56d2ef7ec77781325427180ee6c95a',
    '41ddd1a226005d9d847126137b9d9009af71bc6f',
  ]);
});

test('only a published full release closes issues', () => {
  assert.equal(closesIssues({ isDraft: false, isPrerelease: false }), true);
  assert.equal(closesIssues({ isDraft: false, isPrerelease: true }), false);
  assert.equal(closesIssues({ isDraft: true, isPrerelease: false }), false);
});

test('the tag contains the fix when compare(fix...tag) is ahead or identical', () => {
  assert.equal(tagContains('ahead'), true);
  assert.equal(tagContains('identical'), true);
  assert.equal(tagContains('behind'), false);
  assert.equal(tagContains('diverged'), false);
});

test('the comments name the PR and link the release', () => {
  assert.match(mergedComment(530), /#530/);
  assert.equal(
    releasedComment('26.49.3', 'akhater/Argentum'),
    'Fixed in [Argentum 26.49.3](https://github.com/akhater/Argentum/releases/tag/26.49.3). Update from the app, or download it from the release page.',
  );
});

console.log(`\n${ran - failed}/${ran} passed`);
if (failed) process.exitCode = 1;
