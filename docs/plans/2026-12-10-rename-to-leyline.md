# The Engine Is Renamed Leyline: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Nothing a user types, reads or sets says Montjoie; no answer of any command changes but for the name in it.

**Architecture:** One mechanical change in three commits: the crates, then everything a user sees, then the documents. What is data (hash tags, the corpus of the engine's own history, hashed sample files, fact files) keeps the old name.

**Tech Stack:** Rust, the existing crates. No new dependency.

**Spec:** `docs/design/2026-12-10-rename-to-leyline.md` ("the design"), approved by the owner on 10 December 2026.

## Global Constraints

- **Names.** Product: Leyline. Command and `[[bin]]`: `leyline`. Packages: `sorcerer-leyline-lang`, `sorcerer-leyline-store`, `sorcerer-leyline-history`, `sorcerer-leyline-deps`, `sorcerer-leyline-dupes`, `sorcerer-leyline-testkit`, and `sorcerer-leyline` (today `montjoie-cli`). Library names follow the packages (`sorcerer_leyline_lang` and so on); no `[lib] name` and no renamed dependency key. Folders: `crates/leyline-lang`, `-store`, `-history`, `-deps`, `-dupes`, `-testkit`, `-cli`. Environment variables: `MONTJOIE_X` becomes `LEYLINE_X`, every one. Working-tree folder `.leyline/`; store `leyline/store.db` in the git directory (and every other file the engine keeps beside it); cache folder `…/leyline`; temporary folders `leyline-…`.
- **What keeps the old name, byte for byte:**
  1. The eight hash tags: the byte strings that begin `b"montjoie\0` in `similarity.rs` (two), `matching/state.rs` (one), `meaning.rs` (two) and `tree.rs` (three). Each gains one comment line: the tag is mixed into hashes and keeps the engine's first name so that no hash moves.
  2. The corpus of the engine's own history, which is this repository at commit `5b83f47`, when the crates were `crates/montjoie-*`: `corpus-expected/montjoie-lineage-facts-heldout.toml` whole; every data line of `corpus-expected/montjoie-formatter-differences.txt` (its `#` header lines may name the renamed variable); the corpus's label `"montjoie"` wherever the harness, `scripts/fetch-corpora.sh` or CI names the corpus or its folder `target/corpora/montjoie`; the identifiers that name that corpus (`MONTJOIE_COMMIT`, `montjoie_is_formatter_invariant`, `the_montjoie_facts_are_a_held_out_file_only` and their like); every entry of `PINNED_FAILURES`.
  3. The five fact files under `corpus-expected/` (`*-lineage-facts*.toml`) and `heldout.sha256`: not a byte changes. Their comments say how each key was made.
  4. Every file under `crates/*/tests/corpus/` (the hashed sample sources).
  5. In documents: an address of the pinned corpus quoted as a fact (`crates/montjoie-lang/src/extract.rs:NodeInfo` in a key, an outcome or a list of misses). A path that points a reader at today's code is renamed.
  6. `docs/design/2026-12-10-rename-to-leyline.md` and this plan.
- No behaviour changes. No fallback reads an old folder, file or variable.
- **No pinned value is edited.** If a test that pins a hash, a count or a fingerprint fails after a step, stop and report which and why; do not update it.
- Nothing under `crates/*/src/matching/` or `params.rs` changes but crate paths in `use` lines and paths, and the one comment of point 1.
- `scripts/check-language-neutral.sh` must pass; it names crate paths and is updated with them.
- No test and no builder runs the real indexer, `npm`, `npx` or any installer, and no ignored test. `cargo` may fetch nothing new: build with `--offline` if the lock file needs regenerating, and report if that fails.
- Documents contain no personal names.
- Each commit leaves `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `scripts/check-language-neutral.sh` and `cargo test --workspace --no-fail-fast` passing; the whole output of the last is written to a file (run it in the background; it takes several minutes).
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **A change that is not the name.** A rename this wide hides an edit. Every hunk is the name, a path, or layout that `cargo fmt` moved because a path grew longer.
2. **Data rewritten by the rename.** The six kinds under Global Constraints, each compared with `main` byte for byte where the constraint says so.
3. **A place the old name still decides something:** a folder, a file, a variable, a message, a temporary name. The search in step 9 is the test.
4. **An old store or ignore file read by accident.** The test below pins that `.montjoie/ignore` is not read and that nothing is created under the old names.
5. **Documents that now say something false:** a quoted corpus address renamed, a command in a transcript that no longer matches its output, the readme's account of the name.

---

### Task 1: The rename

**Files:** every tracked file that holds the name, less those under "What keeps the old name". About 5,000 lines in 207 files; `git grep -il montjoie` lists them.

**Interfaces:** none new. Every public item keeps its name within its crate; only crate names change.

- [ ] **Step 1: Record the baseline.** `git grep -ic montjoie | awk -F: '{s+=$2} END {print s}'` and the list of files, into the report. `git rev-parse HEAD`.

- [ ] **Step 2: The crates (commit 1).** `git mv` the seven folders. In each `Cargo.toml`: the package name, the dependencies' names and paths, the feature `tuning = ["sorcerer-leyline-history/tuning"]`. The `[[bin]]` stays `montjoie` in this commit. In code: `montjoie_lang` and its six fellows become `sorcerer_leyline_lang` and so on, in `use` lines, paths and doc links. Crate paths and `-p` arguments in `scripts/` and `.github/workflows/ci.yml` change here too, since the checks read them. Commands quoted in documents wait for commit 3. The spikes' manifests (`spikes/*/*/Cargo.toml`) point at the new paths and names; spikes are not built. Regenerate `Cargo.lock` with `cargo build --offline`.

- [ ] **Step 3: Check and commit.** `cargo fmt --all`, then everything Global Constraints lists. Expected: all pass, and no test's expected text changed.

```bash
git add -A && git commit -m "crates: montjoie-* become sorcerer-leyline-*"
```

- [ ] **Step 4: Write the failing tests**, in `crates/leyline-cli/tests/cli.rs`, in the manner of the tests there that assert `.git/montjoie` does not exist:

  - `the_old_ignore_file_is_not_read`: a repository with `.montjoie/ignore` listing `b.py` and no `.leyline/ignore`; `defs` lists `b.py`'s definitions. And with `.leyline/ignore` listing `b.py`: it does not.
  - `nothing_is_kept_under_the_old_name`: after `index` in a fresh repository, `.git/leyline/store.db` exists and `.git/montjoie` does not.
  - `the_old_variable_is_not_read`: `doctor` run with `MONTJOIE_HOME` set to one folder and `LEYLINE_HOME` to another reports the second; with only `MONTJOIE_HOME` set it does not report that folder.

- [ ] **Step 5: Run them.** Expected: each FAILS (the binary is still `montjoie` and reads the old names). Record how each failed.

- [ ] **Step 6: Everything a user sees (commit 2).** The `[[bin]]` and clap's `name`; `Command::cargo_bin`; the `montjoie:` prefix of every message and every `Run \`montjoie …\`` in one; `.montjoie` to `.leyline`; `montjoie/store.db` and its siblings in the git directory; the cache folder in `home.rs`; temporary folder names; all 29 `MONTJOIE_*` variables in source, tests, language data (`languages/python/deps.toml`, `setup.toml`), `scripts/` and `.github/workflows/ci.yml` (with `-p` arguments and paths there); comments in source and language data. Expected output in tests changes only by the name.

- [ ] **Step 7: Run the tests of step 4, then check and commit.** Expected: the three pass; everything Global Constraints lists passes.

```bash
git add -A && git commit -m "cli, deps, languages: the command is leyline; its folders and variables follow"
```

- [ ] **Step 8: The documents (commit 3).** `README.md`, `docs/`, `spikes/` (text and code), `languages/*/SOURCES`. Montjoie becomes Leyline, `montjoie` the command becomes `leyline`, crate paths and `-p` arguments follow commit 1 and 2, with the exceptions of point 5 and 6. The readme's paragraph on the name is replaced by exactly:

  > The name: a ley line is a line of power under the land that other things draw on. Leyline is the layer the other tools read from. Its command is `leyline`; its crates are `sorcerer-leyline` and `sorcerer-leyline-*`. Until December 2026 it was called Montjoie.

  `docs/decisions.md` is renamed like any document; its entry about this rename is the controller's.

- [ ] **Step 9: The search.** `git grep -n -i montjoie` and sort every hit under one of: a hash tag or its comment; the corpus of the engine's own history (label, folder, identifiers, pinned entries, its two expected files, its line in `heldout.sha256`); a fact file; a hashed sample file; a quoted corpus address in a document; the readme's sentence; the rename's design and plan; the three tests of step 4. A hit that fits none is renamed or reported. The sorted counts go in the report.

- [ ] **Step 10: Compare the data with `main`.** `git diff --stat main -- crates/leyline-cli/tests/corpus-expected crates/leyline-lang/tests/corpus` (git follows the renamed folders): the only changed lines are `#` header lines of expected files that named a variable or a `-p` argument. The five fact files, `heldout.sha256` and every sample file: no change.

- [ ] **Step 11: Check and commit.**

```bash
git add -A && git commit -m "docs: Montjoie is Leyline"
```

---

## After the task

The controller's, in this order:

1. The review of the task, which is the review of the branch: on the most capable model, against this plan and the design.
2. The code is frozen and tagged `frozen-rename-leyline` (local; not pushed). Then, once:
   - httpx, Olifant, Django and the engine's own history indexed from nothing with the new binary, and every event compared with the stores of the engine before the rename: none differs.
   - The ignored corpus tests, and the dependency tests with the real indexer, give what they gave on `main` before the rename.
   - `origin` in the checkout points at the repository's new address.
3. A short outcome, `docs/plans/2026-12-10-rename-to-leyline-outcome.md`; an entry in `docs/decisions.md`; the design's status line.

## Rulings made in this plan

Each is the planner's, and the owner's to reverse.

1. **The five fact files and `heldout.sha256` are not touched,** though comments in four of them name the old command. They record how each key was made, and two are guarded by a checksum. Cost if wrong: four stale comments.
2. **Identifiers and labels that name the corpus of the engine's own history keep `montjoie`** (`MONTJOIE_COMMIT`, test names, `target/corpora/montjoie`). The design's call 2 says the corpus keeps its name. Cost if wrong: the old name in a dozen test identifiers.
3. **Library names follow the package names** (`sorcerer_leyline_lang::`), as the design says, with no `[lib] name` to shorten them. Cost if wrong: long paths, and a second pass to shorten them.
4. **The command's crate lives in `crates/leyline-cli`** though its package is `sorcerer-leyline`. Cost if wrong: one folder renamed at the move.
5. **Three commits, each green,** so the review can read the crates, the surface and the documents apart. Cost if wrong: none.
6. **The readme's sentence on the name is the planner's wording.** Cost if wrong: one sentence.
7. **Spikes are renamed in text and manifests and not built.** Cost if wrong: a spike that no longer builds, as some already may not.
