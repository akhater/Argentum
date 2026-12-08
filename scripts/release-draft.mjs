// The draft release release.yml builds into, found by its tag. Ours.
//
// A release is created as a draft and stays one until every installer is
// built and the Windows and macOS builds have passed the launch check
// (scripts/launch-check.mjs); release.yml then publishes it. Before, the
// release was published first and the installers attached to it as they were
// built, so a build that crashed at start stayed downloadable while its check
// failed. GitHub runs no workflow for a draft being created, so release.yml
// is started by hand with the tag, and this script finds that draft: its id
// (tauri-action uploads to it) and the commit it was created on (what is built).
// The draft must target a full commit sha: on a branch, the build would take
// the branch's commit at the start and publishing would tag the branch's head
// an hour later, which may be a commit nothing built or checked.
//
// Run:  node scripts/release-draft.mjs <tag>   (needs gh, GH_REPO; writes id and sha to GITHUB_OUTPUT)
// Test: node scripts/test-release-draft.mjs
import { appendFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';

/**
 * The draft tagged `tag` among `releases` (GitHub's release objects), as
 * `{ id, target }`. Throws, saying what to do, when there is none, the
 * release with that tag is already published, or it targets anything but a
 * full 40-character commit sha.
 */
export function pickDraft(releases, tag) {
  const release = releases.find((r) => r.tag_name === tag);
  if (!release) {
    throw new Error(
      `no release tagged ${tag}: create it first with gh release create ${tag} --draft --target <merge sha> (docs/RELEASING.md step 5)`,
    );
  }
  if (!release.draft) {
    throw new Error(
      `${tag} is already published, so its installers would go out unchecked: create releases with --draft and let release.yml publish them`,
    );
  }
  const target = release.target_commitish;
  if (!/^[0-9a-f]{40}$/.test(target ?? '')) {
    throw new Error(
      `${tag} targets ${target}, not a commit: recreate the draft with --target <merge sha>, the full 40-character sha (docs/RELEASING.md step 5)`,
    );
  }
  return { id: String(release.id), target };
}

function gh(args) {
  return execFileSync('gh', args, { encoding: 'utf8' });
}

function main(tag) {
  if (!tag) throw new Error('usage: node scripts/release-draft.mjs <tag>');
  const repo = process.env.GH_REPO;
  if (!repo) throw new Error('GH_REPO is not set');
  // Drafts are only in the list: GitHub's releases/tags/<tag> does not find them.
  const fields = '.[] | {tag_name, draft, id, target_commitish}';
  const releases = gh(['api', '--paginate', `repos/${repo}/releases?per_page=100`, '--jq', fields])
    .split('\n')
    .filter((line) => line.trim())
    .map((line) => JSON.parse(line));
  const { id, target: sha } = pickDraft(releases, tag);
  const out = process.env.GITHUB_OUTPUT;
  if (out) appendFileSync(out, `id=${id}\nsha=${sha}\n`);
  console.log(`  ${tag}: draft release ${id}, building ${sha}`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  try {
    main(process.argv[2]);
  } catch (error) {
    console.error(`  ${error.message}`);
    process.exitCode = 1;
  }
}
