# Releasing

A release is a merge commit on `main`, published in this order.

1. **Version.** The tree already carries the next version, bumped right after
   the previous release ("Versioning" in [CHANGELOG.md](../CHANGELOG.md)). If the
   ISO week has rolled over since (`date +%g.%V`), the release sets the real
   `yy.ww.n` in `src-tauri/Cargo.toml`, Argentum's entry in `src-tauri/Cargo.lock`
   and `src-tauri/tauri.conf.json`.
2. **Compatibility corpus.** With the real version set by step 1, from
   `src-tauri/`. The corpus holds a folder for each release, written once and
   never edited after it ships, so this step only ever adds this release's.

   a. If step 1 changed the version, the tree's development version never
   shipped (`gh release view <it>` finds nothing) and its folder is
   the wrong name. Rename `fixtures/compat/<development version>/` and its
   snapshot `fixtures/compat/snapshots/<development version>.txt` to the
   release version with `git mv`, and if `PROCESSING_SINCE` in
   `src/mods/compat_corpus.rs` names the development version, set it to the
   release version. (`a_processing_file_may_be_missing_only_before_it_existed`
   fails until it does.)
   b. Run the corpus tests as they are, and go on only when they are green:

   ```bash
   cargo test --lib mods::compat_corpus
   ```

   Red here is a regression in how an old release's files load or render:
   fix it, do not record it.
   c. Write this release's folder and its snapshot. The snapshot switch takes
   the release's version, so no other snapshot can be rewritten:

   ```bash
   cargo test --lib mods::compat_fixture -- --ignored
   AG_COMPAT_UPDATE=<version> cargo test --lib mods::compat_corpus
   ```

   d. `git status` may show only files under
   `src-tauri/fixtures/compat/<version>/`, `snapshots/<version>.txt` and the
   renames of (a). Any change to an older folder or snapshot is a regression
   to investigate, not to commit. Open the new files and check they hold only
   synthetic values (no path, name or value taken from a real photo or
   machine).
   e. Commit them with the release, then run
   `cargo test --lib mods::compat_corpus -- --include-ignored`: its
   `the_release_being_cut_has_its_folder` fails, naming what is absent, if the
   version in `Cargo.toml` lacks a folder, snapshot or processing-settings
   file.

   The release workflow (step 5) runs a check, `node scripts/check-compat-corpus.mjs
<tag>`, ahead of every build: a release whose folder or snapshot is missing
   builds no installer.

3. **Notes.** First `node scripts/changelog.mjs` folds the entries waiting in
   `changelog.d/` into the section of `CHANGELOG.md` for the version in
   `src-tauri/Cargo.toml` (set by step 1). When that section does not exist yet,
   which is the case after every release, it adds `## <version> — <today>` above
   the previous release first; it refuses to fold when that version is an older
   heading below a newer one. That section, its plain-language line in
   `src/argentum/releases.ts`, and its rows in `docs/ROADMAP.md` and
   `src/argentum/roadmap.ts` say what actually shipped. Whatever a later PR made
   stale is fixed in a "Release <version>" PR.
4. **Speed check.** At the commit being released, on the laptop the budgets come
   from (named in `src-tauri/src/mods/speed_budgets.rs`), on mains power and with
   nothing else using the GPU, from `src-tauri/`:

   ```bash
   cargo test --lib mods::sharpen_gpu::tests::where_the_time_goes -- --ignored --nocapture --test-threads=1
   ```

   It ends with `speed: every row within its budget`, or fails with one line per
   row over budget: row, size, backend, measured and budget. **A breach blocks
   the release** until the slowdown is fixed. GitHub's runners have no real GPU,
   so this cannot run in CI.

   The demosaic a new edit opens with, the same way:

   ```bash
   cargo test --lib mods::demosaic_measure::demosaic_within_budget -- --ignored --nocapture
   ```

   The Lensfun database parse start-up waits for, the same way:

   ```bash
   cargo test --profile measure --lib mods::speed_budgets::lens_parse_within_budget -- --ignored --nocapture
   ```

   Reading an AI mask found under another warp, which every render of such a
   photo does, the same way:

   ```bash
   cargo test --profile measure --lib mods::mask_anchor::tests::rewarp_within_budget -- --ignored --nocapture
   ```

   The engine's slider tick, on the same laptop, from `src-tauri/engine/`, on one
   of your RAWs:

   ```bash
   AG_RAW=a.CR3 cargo test --test budgets -- --ignored --nocapture
   ```

   It prints each slider's ticks and fails when the median tick with every tool
   on is over its budget (`SLIDER_TICK` in `tests/budgets.rs`), or when no RAW is
   set. A breach blocks the release the same way.

   Then, on its own, **the golden photos on your own RAWs**: the check CI runs
   on ten public samples (`src-tauri/src/mods/look_check.rs`), on the RAWs you
   judge the app by, against references kept in `drafts.local/look`, never in
   the repository:

   ```bash
   AG_RAWS="a.CR3;b.NEF" AG_LOOK_REFS=../drafts.local/look \
     cargo test --lib mods::look_check::golden_photos -- --ignored --exact --nocapture
   ```

   A case that moved fails with what moved. If the release's notes say why,
   bless it: the same command with `AG_LOOK_BLESS="<why>"` and
   `AG_LOOK_CASES="<the cases>"`, which adds a row to
   `drafts.local/look/LEDGER.tsv`. If they do not, it blocks the release like a
   speed breach. The first run has no references: bless every case with
   `AG_LOOK_CASES="*"`.

5. **Publish.** Create the release as a draft, then start the release workflow
   with its tag, with no `v` in either:

   ```bash
   gh release create <version> --draft --target <merge sha> --title "Argentum <version> — <summary>" --notes-file <notes>
   gh workflow run release.yml -f tag=<version>
   ```

   GitHub starts no workflow when a draft is created, hence the second command.
   `.github/workflows/release.yml` finds the draft (`scripts/release-draft.mjs`;
   it refuses a release that is already published), builds the installers at
   the draft's commit and attaches them to the draft, and launches the Windows and
   macOS builds (`scripts/launch-check.mjs`; the Linux builds are not started). Then it opens the notes with a
   **Download** table (Windows, Windows on ARM, Mac with Apple Silicon, Mac with
   Intel: a direct link to each file; Linux: which file to pick) and two
   lines: the Windows SmartScreen step and the macOS one-time steps
   (`scripts/release-downloads.mjs`), and only then publishes the release, which
   creates the tag. **If a build or the launch check fails, the release stays a
   draft** that no one can see or download: fix the cause (a new release commit
   and draft if the code was wrong), or re-run the failed jobs for a flaky
   runner. Never publish a draft by hand around a failed check.
   Then the `issues` job closes every issue labelled `fixed: next release` whose
   fix the release contains, with a link to it (`scripts/release-issues.mjs`).
   Merging a PR that says "Fixes #N" reopens #N with that label
   (`.github/workflows/issues.yml`), so an issue stays open until users can
   get the fix. A pre-release closes nothing; for one that missed it, run
   **Issues close at release** from the Actions tab with the tag.
   Before publishing, the `installer-size` job compares each installer of the
   draft with the same file of the latest published release
   (`scripts/installer-size.mjs`) and fails when one grew by more than 3%, which
   keeps the release a draft: add a line starting `Installer size:` to the
   draft's notes saying why, then re-run the failed jobs.

   To try the installers before anyone else can, add `-f hold=true`: the run builds,
   launches and size-checks as usual and stops before publishing, and the draft
   and its files stay visible only to people who can write to the repository.
   When the run is green and the build is approved, publish that same draft and
   close its issues:

   ```bash
   gh release edit <version> --draft=false --target <merge sha>
   gh workflow run issues.yml -f tag=<version>
   ```

   The draft's `--target` must be the full 40-character merge sha:
   `scripts/release-draft.mjs` refuses a branch or a short sha, and the publish
   step tags that same sha, the commit that was built and checked.

   The macOS builds are signed with the self-signed certificate in the
   `MACOS_CERTIFICATE` secret, and fail without it. Keep that certificate:
   macOS ties each user's privacy answers to it, so a new one makes every Mac
   ask again once.

6. **Bump.** A "Bump development version to <next>" PR changes the same three
   lines as step 1.

## Periodic checks

- **Workflow action pins.** Every third-party action in `.github/workflows/` and
  `.github/actions/` is pinned to a full commit sha, with the tag it was taken
  from in a trailing comment. Nothing updates them on its own: review them at each
  release (`git grep -n "uses: .*@[0-9a-f]\{40\}"`) and move a pin by resolving
  the new tag with `gh api repos/<owner>/<repo>/git/ref/tags/<tag>`. The
  `tauri-action` pin is a commit from its `dev` branch; its FIXME says why.
