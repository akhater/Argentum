// Issues close when a release has their fix, not when the fix merges. Ours.
//
// Users only get a fix from a release, so an issue closed at merge reads as "fixed" while their
// copy still has the bug. Two steps, both run by workflows so none is forgotten:
//
//   merged <pr>     (.github/workflows/issues.yml, when a PR merges into main)
//                   Every issue the PR closes ("Fixes #N") is reopened, labelled LABEL, and told
//                   the fix is merged and the issue closes with the release that has it.
//   released <tag>  (.github/workflows/release.yml, once the release is published; by hand
//                   from issues.yml's Run workflow for a release that missed it)
//                   Every open issue labelled LABEL whose fix the tag contains is closed with a
//                   link to the release, and loses the label. A pre-release closes nothing.
//
// Run:  node scripts/release-issues.mjs merged <pr> | released <tag>   (needs gh, GH_REPO)
// Test: node scripts/test-release-issues.mjs
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

import { REPO } from './release-downloads.mjs';

export const LABEL = 'fixed: next release';
const LABEL_COLOR = '0e8a16';
const LABEL_DESCRIPTION = 'Fixed on main; closes when a release includes it';

/** Issue numbers a merged PR closes, from GraphQL `closingIssuesReferences`. */
export function issuesClosedBy(pr) {
  return (pr?.closingIssuesReferences?.nodes ?? []).map((issue) => issue.number);
}

/** Commits that fixed an issue: what closed it, a merged PR's merge commit or a commit, from its timeline. */
export function fixCommits(timelineNodes) {
  return (timelineNodes ?? [])
    .map(({ closer }) => (closer?.__typename === 'PullRequest' ? closer.mergeCommit?.oid : closer?.oid))
    .filter(Boolean);
}

/** True when a release closes issues: published, not a draft, not a pre-release. */
export function closesIssues(release) {
  return !release.isDraft && !release.isPrerelease;
}

/** True when GitHub's compare of `fix...tag` says the tag contains the fix. */
export function tagContains(compareStatus) {
  return compareStatus === 'ahead' || compareStatus === 'identical';
}

export function mergedComment(pr) {
  return `The fix is merged in #${pr}. This issue stays open until a release includes it, then closes with a link to that release.`;
}

export function releasedComment(tag, repo) {
  return `Fixed in [Argentum ${tag}](https://github.com/${repo}/releases/tag/${tag}). Update from the app, or download it from the release page.`;
}

const gh = (args) => execFileSync('gh', args, { encoding: 'utf8' });
const graphql = (query, fields, run = gh) =>
  JSON.parse(
    run(['api', 'graphql', '-f', `query=${query}`, ...Object.entries(fields).flatMap(([k, v]) => ['-F', `${k}=${v}`])]),
  ).data.repository;

function ensureLabel(repo) {
  gh(['label', 'create', LABEL, '--repo', repo, '--color', LABEL_COLOR, '--description', LABEL_DESCRIPTION, '--force']);
}

const issueState = (repo, n) =>
  gh(['issue', 'view', String(n), '--repo', repo, '--json', 'state', '-q', '.state']).trim();

async function merged(repo, prNumber) {
  const [owner, name] = repo.split('/');
  const pr = graphql(
    'query($o:String!,$n:String!,$pr:Int!){repository(owner:$o,name:$n){pullRequest(number:$pr){merged closingIssuesReferences(first:50){nodes{number}}}}}',
    { o: owner, n: name, pr: prNumber },
  ).pullRequest;
  if (!pr.merged) return console.log(`#${prNumber} is not merged: nothing to do`);
  const issues = issuesClosedBy(pr);
  if (issues.length === 0) return console.log(`#${prNumber} closes no issue`);
  ensureLabel(repo);
  for (const n of issues) {
    // GitHub closes them as the merge lands; wait for that, so the reopen is not undone after it.
    for (let i = 0; i < 24 && issueState(repo, n) !== 'CLOSED'; i++) await new Promise((r) => setTimeout(r, 5000));
    gh(['issue', 'reopen', String(n), '--repo', repo, '--comment', mergedComment(prNumber)]);
    gh(['issue', 'edit', String(n), '--repo', repo, '--add-label', LABEL]);
    console.log(`#${n}: reopened, labelled "${LABEL}"`);
  }
}

/** `run` is gh, or a stand-in for it in the tests. */
export function released(repo, tag, run = gh) {
  const [owner, name] = repo.split('/');
  const release = JSON.parse(run(['release', 'view', tag, '--repo', repo, '--json', 'isDraft,isPrerelease']));
  if (!closesIssues(release)) return console.log(`${tag} is a draft or a pre-release: no issue closes`);
  const open = JSON.parse(
    run(['issue', 'list', '--repo', repo, '--label', LABEL, '--state', 'open', '--limit', '200', '--json', 'number']),
  );
  if (open.length === 200) console.warn('200 open issues, the page limit: the list may be cut; run this again');
  for (const { number } of open) {
    const timeline = graphql(
      'query($o:String!,$n:String!,$i:Int!){repository(owner:$o,name:$n){issue(number:$i){timelineItems(itemTypes:[CLOSED_EVENT],last:20){nodes{... on ClosedEvent{closer{__typename ... on PullRequest{mergeCommit{oid}} ... on Commit{oid}}}}}}}}',
      { o: owner, n: name, i: number },
      run,
    ).issue.timelineItems.nodes;
    const fixes = fixCommits(timeline);
    let shipped;
    try {
      shipped = fixes.some((sha) =>
        tagContains(run(['api', `repos/${repo}/compare/${sha}...${tag}`, '-q', '.status']).trim()),
      );
    } catch (error) {
      console.error(`#${number}: could not compare its fix with ${tag}, left open (${error.message})`);
      process.exitCode = 1;
      continue;
    }
    if (!shipped) {
      console.log(`#${number}: fix ${fixes.join(', ') || '(none found)'} not in ${tag}, left open`);
      continue;
    }
    run([
      'issue',
      'close',
      String(number),
      '--repo',
      repo,
      '--reason',
      'completed',
      '--comment',
      releasedComment(tag, repo),
    ]);
    run(['issue', 'edit', String(number), '--repo', repo, '--remove-label', LABEL]);
    console.log(`#${number}: closed, released in ${tag}`);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [mode, arg] = process.argv.slice(2);
  const repo = process.env.GH_REPO || REPO;
  if (mode === 'merged' && /^\d+$/.test(arg ?? '')) await merged(repo, Number(arg));
  else if (mode === 'released' && arg) released(repo, arg);
  else {
    console.error('usage: node scripts/release-issues.mjs merged <pr> | released <tag>');
    process.exitCode = 2;
  }
}
