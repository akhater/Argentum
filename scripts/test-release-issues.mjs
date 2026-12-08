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
  released,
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

// A fake gh for `released`: these open issues, each fixed by the commit "sha<number>".
const fakeGh =
  (numbers, calls, broken = []) =>
  (args) => {
    calls.push(args.join(' '));
    if (args[0] === 'release') return '{"isDraft":false,"isPrerelease":false}';
    if (args[1] === 'list') return JSON.stringify(numbers.map((number) => ({ number })));
    if (args[1] === 'graphql') {
      const number = args.find((a) => a.startsWith('i=')).slice(2);
      const nodes = [{ closer: { __typename: 'Commit', oid: `sha${number}` } }];
      return JSON.stringify({ data: { repository: { issue: { timelineItems: { nodes } } } } });
    }
    if (broken.some((n) => args[1].includes(`/compare/sha${n}...`))) throw new Error('HTTP 404: Not Found');
    return args[0] === 'api' ? 'ahead\n' : '';
  };

const captured = (fn) => {
  const { log, warn, error } = console;
  const lines = [];
  console.log = console.warn = console.error = (line) => lines.push(line);
  try {
    fn();
  } finally {
    Object.assign(console, { log, warn, error });
  }
  return lines.join('\n');
};

test('a failing compare is reported, fails the run and leaves the other issues to close', () => {
  const calls = [];
  const out = captured(() => released('o/r', '1.0.0', fakeGh([1, 2], calls, [1])));
  const exitCode = process.exitCode;
  process.exitCode = undefined;
  assert.equal(exitCode, 1);
  assert.match(out, /#1: .*404/);
  assert.ok(calls.some((c) => c.startsWith('issue close 2 ')));
  assert.ok(!calls.some((c) => c.startsWith('issue close 1 ')));
});

test('a full page of 200 issues warns that the list may be cut', () => {
  const numbers = (count) => Array.from({ length: count }, (_, i) => i + 1);
  assert.match(
    captured(() => released('o/r', '1.0.0', fakeGh(numbers(200), []))),
    /200.*may be cut/,
  );
  assert.doesNotMatch(
    captured(() => released('o/r', '1.0.0', fakeGh(numbers(199), []))),
    /may be cut/,
  );
});

console.log(`\n${ran - failed}/${ran} passed`);
if (failed) process.exitCode = 1;
