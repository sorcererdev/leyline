# Meeting the monorepo's rules, part 3: layers. Stage A, the libraries. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The six library crates (lang, store, city, history, dupes, deps) are laid out
in the monorepo's layer directories, a check in CI refuses a dependency that points
outward, and no answer, no test file and no speed has moved.

**Architecture:** Each crate's files move into `domain/`, `ports/`, `usecases/` and
`adapters/` under its `src/`, one crate at a time in the order the crates depend on
each other. Git and the indexer's scratch folder go behind two traits that the use
cases take as type parameters. Every `lib.rs` keeps exporting today's names, and the
public functions keep today's signatures, so the tests and the command-line crate do
not change.

**Tech stack:** Rust 1.98.1 (pinned), cargo, bash and perl for the check, GitHub
Actions. No new crate from crates.io.

**Spec:** `docs/design/2026-12-25-monorepo-rules-part3-layers.md`

Stage B, the command-line crate, has its own plan, written after this stage is merged.

## Global constraints

- **No answer moves.** Not one byte of any command's stdout or stderr, and no exit
  code.
- **No test file changes.** `git diff main --diff-filter=MDR --stat -- 'crates/*/tests'`
  prints nothing at every commit of this stage: no file there is modified, deleted or
  renamed. A test module inside a source file moves with its file, whole. No test is
  removed, ignored or loosened. A new test is a new file under a crate's `tests/`, or a
  new function in a source file's own test module.
- **The command-line crate's source does not change** in this stage. If a line of it
  must change for the workspace to compile, the task's report names the line and why.
- **Public names and signatures stay.** After a crate's task, the set of names its
  `lib.rs` exports is the set it exports at `main`, each under the same path, and each
  public function takes the arguments it takes at `main` (a function may gain a type
  parameter that callers' arguments infer). The task's report gives both counts of
  names.
- **The layers** (the spec has the full table): `domain` uses nothing else of its
  crate and reaches no file, process, environment, network, clock or terminal; `ports`
  uses `domain`; `usecases` uses `domain` and `ports`, reaches none of those either,
  and builds no text for a person; `adapters` uses anything.
- **An inner layer names things by a layer's path.** In a `domain/`, `ports/` or
  `usecases/` file, after `crate::` or `sorcerer_leyline_…::` comes a layer that file
  may use, or `error`, `budget` or `tuning`. The layer modules of every sorted crate
  are `pub`. A layer's `mod.rs` may re-export its files' items so that the path is
  short.
- **A moved file is not rewritten.** A commit that moves files changes only where they
  are, the `mod` lines, and the paths in `use` lines and in expressions. What a split
  or a port needs comes in later commits of the same task.
- **What this stage writes new** (the two ports, a use case's top function, a file made
  by a split) follows the ten rules in the spec under "How the code reads".
- A `mod.rs` holds only `mod` and `use` lines. No function is longer than 100 lines.
- No language name in any file under `crates/*/src` except the lang crate's
  `registry.rs`, wherever that file then is.
- The gates hold at every commit: `cargo fmt --all --check`;
  `cargo clippy --offline --workspace --all-targets -- -D warnings`;
  `scripts/check-language-neutral.sh`; `scripts/check-mod-rs.sh`;
  `scripts/check-platform.sh`; `scripts/check-layers.sh`;
  `scripts/check-layers-test.sh`;
  `LEYLINE_REQUIRE_TOOLS=1 cargo test --offline --workspace --no-fail-fast`.
- **A run counts only if it compiled the change.** The worktree shares one target
  folder with others. Before a run whose count goes in a report:
  `cargo clean --offline -p sorcerer-leyline -p sorcerer-leyline-city -p sorcerer-leyline-history -p sorcerer-leyline-deps -p sorcerer-leyline-store -p sorcerer-leyline-lang -p sorcerer-leyline-dupes -p sorcerer-leyline-testkit -p sorcerer-leyline-platform`,
  and the run's output shows `Compiling sorcerer-leyline`. On the development machine
  the suite is 2,272 passed, 0 failed, 66 ignored, plus the tests this plan adds.
- Cargo runs with `CARGO_TARGET_DIR=<the main checkout>/target`, never into the
  worktree's own `target/`.
- A builder runs no installer, no `npm`, no `npx`, never `leyline setup`, nothing on the
  network, and never the real indexer. A builder never pushes and never uses
  `git stash`, `git reset`, `git clean`, `git rebase`, `git revert` or a checkout of
  another branch.
- Every commit ends with the owner's `Signed-off-by` line, then the co-author line, both
  written by hand.
- No personal name and no home path in any committed file.

## Review focus

Each line has its test or its proof in the task named.

1. **A violation written in a form the check does not read:** a `use crate::{…}` group
   over several lines, `pub(crate) use`, a path inside an expression, a `super::super::`
   chain, a path after a test module. Each form is planted by the check's own test.
   (Task 1.)
2. **A read that goes around the per-thread reader,** or a reader made more often than
   today. The answers would be right and indexing slow, and no test can pin it, since
   how often the parallel work asks for a reader is rayon's to decide. The proof is the
   speed read after Task 3; Task 3's test shows the parallel reads go through the
   port's reader.
3. **Two programs asking for one tree at once** after the lock went behind the port:
   the second waits, then reads what the first kept, and the indexer runs once.
   `crates/leyline-deps/tests/stop.rs` holds the test of the wait; Task 12 adds the
   count of runs.
4. **A stop while the tree is being exported or the indexer runs,** after `run_once`
   moved: everything ends and no folder is left. The existing interrupt tests of deps
   and of the command line cover it; Task 12 runs them three times.
5. **A name exported today that nothing in the workspace uses** disappears without a
   compile error. Each crate's task compares the names. (Tasks 4 to 13.)
6. **A tuning build** still reads its variables when a test calls the library with no
   program around it. (Task 8.)

## For the one who runs the build

Not a builder's work; written here so that the order is one list.

- Before Task 1: the speed reports of part 2's table at `main`, the middle of three,
  with the load read before and after.
- After Task 2: build the release program at `main` in the main checkout and record
  with the new script; then record again at each point below and compare.
- After Task 3: the history report on httpx and Olifant, a lineage and the diffs. A
  figure a tenth slower stops the stage until the port's shape is changed.
- CI rounds (push `layers`, one watcher, read once): after Tasks 1, 6, 9, 13 and 14.
- After Task 14: the recordings compared, the speed table, a release build of all
  targets read for warnings, CI's corpus job run locally, then the whole-branch review,
  the outcome document and the section of `docs/decisions.md`.

---

### Task 1: The check, its test, and the list of crates

**Files:**
- Create: `scripts/check-layers.sh`, `scripts/check-layers-test.sh`,
  `scripts/layered-crates.txt`
- Modify: `.github/workflows/ci.yml` (two steps beside the three checks, on Linux)

**Interfaces:**
- Produces: `scripts/check-layers.sh [ROOT]` (ROOT defaults to the repository), exit 0
  when nothing is refused, else exit 1 after printing each refusal as
  `FILE:LINE: <layer> may not use <what>` or `FILE: <why>`.
- Produces: `scripts/layered-crates.txt` under ROOT, one crate a line, the directory's
  name under `crates/` after one of three words: `layered NAME`, `pending NAME`,
  `flat NAME REASON…`. Lines starting with `#` are comments. At this task's end the
  file says `flat` for `leyline-platform` (all of it is adapter code; part 4 replaces
  it with the monorepo's) and `leyline-testkit` (support for tests and the stand-in
  program), and `pending` for the seven others.

What the check does, in bash and perl as `scripts/check-mod-rs.sh` is (no tool that is
not on a hosted runner and on macOS):

1. Every directory under `ROOT/crates` is on the list exactly once, else it is refused
   by name. A `pending` or `flat` crate is not read further.
2. In a `layered` crate, every `.rs` file under `src/` is under `domain/`, `ports/`,
   `usecases/`, `adapters/`, `cli/` or `bin/`, or is `src/lib.rs`, `src/main.rs`,
   `src/error.rs`, or one of the two files the script names with a comment giving the
   reason: `leyline-lang/src/budget.rs` (the time budget reads the clock and is used
   all through the domain, as the monorepo's core keeps its shared stop flag at its
   root) and `leyline-history/src/tuning.rs` (compiled only under the `tuning` feature,
   which no shipped build has).
3. Each file in a layer directory is read up to its `#[cfg(test)]` line followed by
   `mod tests`, skipping comment lines. Refused, per layer:
   - a path to an outer layer of its own crate, however written: `crate::LAYER` in a
     `use` or an expression, an item of a `use crate::{…}` group on one line or
     several, a `super::` chain that climbs out of the file's layer into another.
     `domain` may use no other layer; `ports` not `usecases`, `adapters`, `cli`;
     `usecases` not `adapters`, `cli`; `adapters` not `cli`.
   - in `domain/`, `ports/` and `usecases/`: after `crate::` or
     `sorcerer_leyline_NAME::` (also as an item of a group) any next name that is not
     a layer the file may use (`domain` for a domain file; `domain`, `ports` for a
     ports file; `domain`, `ports`, `usecases` for a use case) or `error`, `budget`,
     `tuning`.
   - in `domain/` and `usecases/`: `std::fs`, `std::process`, `std::env`, `std::net`
     (also as an item of a `use std::{…}` group), `std::time::SystemTime`,
     `Instant::now`, `Utc::now`, `Local::now`, `std::io::stdin`, `reqwest`,
     `canonicalize`.
   - in `domain/`, `ports/` and `usecases/`: `println!`, `print!`, `eprintln!`,
     `eprint!`, `io::stdout`, `io::stderr`.

- [ ] **Step 1: Write `scripts/check-layers-test.sh`.** It makes a scratch ROOT in a
  temporary folder, with its own `scripts/layered-crates.txt` and small crates, runs
  the check on it, and fails with a message naming the case when a case goes wrong.
  The cases, each its own planted file and its own assertion on the printed line:
  - clean code in every layer passes; a `flat` crate full of the refused forms passes;
    a `pending` crate is not read;
  - a crate directory missing from the list is refused by name; a crate listed twice
    is refused;
  - a file at `src/helper.rs` of a layered crate is refused; `src/lib.rs`,
    `src/error.rs`, `src/bin/x.rs` are not; `budget.rs` passes in `leyline-lang` and is
    refused in another crate;
  - each outward pair (`domain`→`ports`, `domain`→`usecases`, `domain`→`adapters`,
    `domain`→`cli`, `ports`→`usecases`, `ports`→`adapters`, `ports`→`cli`,
    `usecases`→`adapters`, `usecases`→`cli`, `adapters`→`cli`), and each inward pair
    passing;
  - each written form for one pair: `use crate::adapters::x;`,
    `pub(crate) use crate::adapters::x;`, `crate::adapters::x::f()` in an expression,
    `use crate::{domain::a, adapters::b};` on one line and the same over three lines,
    `use super::super::adapters::x;` from `usecases/a/b.rs`;
  - a root re-export: `use crate::Repo;` and `use sorcerer_leyline_history::Repo;` in a
    use case are refused; `use sorcerer_leyline_history::ports::x;` and
    `crate::error::Error` pass; `sorcerer_leyline_platform::files::x` in a domain file
    is refused and in an adapter passes; `sorcerer_leyline_store::usecases::x` is
    refused in a domain file and passes in a use case;
  - each I/O name, once in `domain/` (refused), once in `usecases/` (refused), once in
    `adapters/` (passes); `use std::{fs, io};` in a domain file is refused;
  - each terminal form in `domain/`, `ports/`, `usecases/` (refused) and in
    `adapters/` (passes);
  - the same forms on a comment line, and after `#[cfg(test)]` `mod tests {`, pass.
- [ ] **Step 2: Run it.** Expected: it fails, since `scripts/check-layers.sh` does not
  exist.
- [ ] **Step 3: Write `scripts/check-layers.sh` and `scripts/layered-crates.txt`.**
- [ ] **Step 4: Run** `scripts/check-layers-test.sh` (expected: exit 0, one line a
  case) and `scripts/check-layers.sh` (expected: exit 0, nothing printed).
- [ ] **Step 5: Add both to CI** as two steps after `scripts/check-platform.sh`, with
  the same `if: runner.os == 'Linux'`.
- [ ] **Step 6: Commit.**

### Task 2: The recordings script

**Files:**
- Create: `scripts/record-answers.sh`

**Interfaces:**
- Produces: `scripts/record-answers.sh PROGRAM CORPORA OUT [--with-indexer]`. PROGRAM
  is a built `leyline`; CORPORA holds the clones `httpx`, `olifant` and `django` as
  `scripts/fetch-corpora.sh` and the corpus tests name them; OUT is a new folder. For
  each entry of a fixed list it writes `OUT/NNN-name.stdout`, `.stderr` and `.exit`.
  Two OUT folders made from two programs are compared with `diff -r`.

The list:
- every command but `setup`, `doctor` and `city --watch`: `defs`, `show`, `index`,
  `lineage`, `diff`, `dupes`, `changed`, `changes`, `origin`, `copies`, `city`,
  `rename --dry-run`, each in text and with `--json` where it has both, on each corpus
  that has what it asks for, with targets and revisions taken from the corpus tests
  under `crates/leyline-cli/tests` and their expected files;
- the same commands' failures: a target that is not there, a revision that is not
  there, a path outside the repository, a store that is a file of another kind;
- only with `--with-indexer`: `users`, `uses`, `reach`, `diff` and `city` with the
  dependency half, on httpx. A builder never passes that flag.

Rules: nothing is written into a corpus clone (every `--store` and every written page
is under OUT); a recorded line that holds OUT's own path has it replaced by `<OUT>`; a
line that holds a time is dropped, and the script lists, in a comment at its top, each
such line and the command that writes it. The script names no personal path.

- [ ] **Step 1: Write the script.**
- [ ] **Step 2: Prove it compares.** Build the program
  (`cargo build --offline --release -p sorcerer-leyline`), record twice into two
  folders under the main checkout's `target/`, without `--with-indexer`.
  `diff -r` of the two prints nothing. Put the count of entries in the report.
- [ ] **Step 3: Prove it sees a change.** Change one recorded `.stdout` by a byte;
  `diff -r` names it.
- [ ] **Step 4: Commit.**

### Task 3: The git port, and history's use cases take it

**Files:**
- Create: `crates/leyline-history/src/ports/mod.rs`,
  `crates/leyline-history/src/ports/repository.rs`
- Modify: `crates/leyline-history/src/lib.rs` (`pub mod ports;`), `repo.rs` and
  `walk.rs` (the implementation for `Repo`), `diff.rs`, `syntactic.rs`,
  `lineage/index.rs`, `lineage/commit.rs`, `lineage/merge.rs`, `lineage/copies.rs`,
  `lineage/lookup.rs`

**Interfaces:**
- Produces, in `ports/repository.rs`:

```rust
/// A git repository as the use cases read it, shared between threads.
pub trait Repository: Sync {
    /// One thread's handle for its reads.
    type Reader<'a>: Reader where Self: 'a;
    fn reader(&self) -> Self::Reader<'_>;
    // and each method a use case calls, with the name and signature `Repo` has for it
    // today: folder, folder_of, resolve, files_at, changed_paths, tree_id, blob_at,
    // read_blob, within_limit, has_all_parents, walk, export_tree.
}

/// What one thread reads through its handle.
pub trait Reader {
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error>;
}
```

- `impl Repository for Repo` calls `Repo`'s own methods (`Repo::resolve(self, rev)`),
  which stay as they are, with their visibility. `Repo::Reader<'a>` is the per-thread
  handle `repo.rs` has today.
- Every function of the seven files above that takes `&Repo` takes `&R` with
  `R: Repository` instead. A method is on the trait only if one of them, `gather.rs`
  of dupes or `tree.rs` of deps calls it.
- No file moves in this task, and `gix` is still named only in `repo.rs`, `walk.rs` and
  `folder.rs`.

- [ ] **Step 1: Write the failing test,** a new file
  `crates/leyline-history/tests/repository_port.rs`:
  - `index_history_runs_over_a_repository_that_is_not_repo`: a type of the test's own
    that wraps a `Repo`, implements `Repository` by calling it, and counts the calls of
    `reader()` and the blobs read through the readers it handed out; `index_history`
    over it on a small repository made with the testkit gives the same summary as over
    the `Repo` itself.
  - `the_parallel_parse_reads_through_the_readers`: on a repository of 40 files in a
    fresh store, at least one reader is taken, and the blobs read through readers are
    at least 40.
- [ ] **Step 2: Run it.** Expected: it does not compile; `Repository` does not exist.
- [ ] **Step 3: Write the port and the implementation; make the seven files generic.**
- [ ] **Step 4: Run** the two tests (pass), then the gates and the whole suite
  (2,272 passed and these 2). The place that makes a reader stays where it is today:
  once in the `init` of each `map_init`, never inside the closure that does a file.
- [ ] **Step 5: Commit.**

### Task 4: lang

**Files:**
- Move into `crates/leyline-lang/src/domain/`: `address.rs`, `attach.rs`, `config.rs`,
  `extract.rs`, `hash.rs`, `members.rs`, `names.rs`, `normalize.rs`, `parsed.rs`,
  `registry.rs`, `renames.rs`, `rules.rs`, `similarity.rs`
- Stays: `src/budget.rs`, `src/lib.rs`
- Create: `src/domain/mod.rs`
- Modify: `scripts/check-language-neutral.sh` (the one file that may name a language is
  now `crates/leyline-lang/src/domain/registry.rs`), `scripts/layered-crates.txt`

**Interfaces:**
- Produces: `sorcerer_leyline_lang::domain::…` and `sorcerer_leyline_lang::budget::…`
  as public paths; every root name as today.

A file read from disk at compile time by a path relative to the moved file
(`include_str!`, `include_bytes!`, a grammar's data) is one directory deeper now.

- [ ] **Step 1: Say `layered leyline-lang` in the list and run the check.** Expected:
  it refuses the thirteen files at `src/`.
- [ ] **Step 2: Move the files** (`git mv`), write `domain/mod.rs`, fix the paths.
  `lib.rs` becomes `pub mod budget; pub mod domain;` and the re-exports.
- [ ] **Step 3: Compare the exported names** with `main`'s `lib.rs` (the same set).
- [ ] **Step 4: Run** the check (nothing refused), the gates, the whole suite.
- [ ] **Step 5: Commit,** as two commits: the move; then the list and the script.

### Task 5: store

**Files:**
- Create: `src/domain/mod.rs`, `src/ports/mod.rs`, `src/adapters/mod.rs`,
  `src/error.rs` (`StoreError`)
- Move and split: `oid.rs` → `domain/oid.rs`; the data of `lineage.rs`
  (`CommitRecord`, `Event`, `EventKind`, `FileState`, `LineageId`) → `domain/lineage.rs`
  and its trait → `ports/lineage_store.rs`; `DepsKey` and `DEPS_SCHEMA_VERSION` of
  `deps.rs` → `domain/deps.rs` and its trait → `ports/deps_store.rs`; from `lib.rs`:
  `StoreState`, `SCHEMA_VERSION`, `Language` → `domain/state.rs`, the `Store` trait →
  `ports/store.rs`, whatever else it holds to the layer it fits; `sqlite.rs`,
  `sqlite_deps.rs`, `sqlite_lineage.rs` → `adapters/`
- Modify: `scripts/layered-crates.txt`

**Interfaces:**
- Consumes: `sorcerer_leyline_lang::domain::…` (Task 4).
- Produces: `sorcerer_leyline_store::domain::…`, `::ports::…`, `::error::StoreError`;
  every root name as today.

- [ ] **Step 1: Say `layered leyline-store` and run the check.** Expected: refusals.
- [ ] **Step 2: Move the three SQLite files and `oid.rs`** (a move commit).
- [ ] **Step 3: Split `lineage.rs`, `deps.rs` and `lib.rs`** as above.
- [ ] **Step 4: Compare the exported names. Run** the check, the gates, the suite.
- [ ] **Step 5: Commit.**

### Task 6: city

**Files:**
- Move into `crates/leyline-city/src/domain/`: `code.rs`, `compare.rs`, `describe.rs`,
  `folds.rs`, `notes.rs`, `pack.rs`, `page.rs`, `renames.rs`, `sentences.rs`, `tree.rs`
- Create: `src/domain/mod.rs`, and `src/domain/layout.rs` for what `lib.rs` holds today
  beyond declarations (its types and its top function)
- Modify: `scripts/layered-crates.txt`

**Interfaces:**
- Produces: `sorcerer_leyline_city::domain::…`; every root name as today.

- [ ] **Step 1: Say `layered leyline-city` and run the check.** Expected: refusals.
- [ ] **Step 2: Move the ten files; move `lib.rs`'s content to `domain/layout.rs`.**
- [ ] **Step 3: Compare the exported names. Run** the check, the gates, the suite.
- [ ] **Step 4: Commit.**

### Task 7: history, the domain

**Files:**
- Move into `crates/leyline-history/src/domain/`: `matching/` (all thirteen files),
  `ignore.rs`, `params.rs`, `lineage/summary.rs`, `lineage/counters.rs`
- Create: `src/domain/mod.rs`; `src/error.rs` (`Error`, `MatchError`, `git_err`, moved
  from where they are); `src/tuning.rs` (below); `src/domain/git.rs` for the data of
  the git files (`CommitId`, `BlobId`, `Change`, `TreeFile`, `TreeListing`,
  `ExportLimits`, `CommitInfo`); `src/domain/folder.rs` for `Folder` as data with the
  methods that only read it, and `Unread`; `src/domain/options.rs` for `Options`,
  `MAX_FILE_BYTES` and whatever else of `lib.rs` is data; `DefAt` and the other data
  of `syntactic.rs`, `diff.rs` and `lineage/` that a domain file names, each to a
  domain file named for it

**Interfaces:**
- Consumes: the layer paths of lang and store.
- Produces: `sorcerer_leyline_history::domain::…`, `::error::…`. `Folder::read` and
  everything that names `gix` or the disk stay where they are until Task 8, as `impl`
  blocks on the moved types.
- `src/tuning.rs`: the function `tuned` of `params.rs`, moved as it is, compiled under
  `#[cfg(feature = "tuning")]`, called by the two constants it can replace. With the
  feature off, `domain/params.rs` names no environment.

- [ ] **Step 1: Write the tuning test,** in `src/tuning.rs`'s own test module, compiled
  under the feature: `tuned` of a variable name no one sets returns the default handed
  to it. Run it with `cargo test --offline -p sorcerer-leyline-history --features tuning`
  after Step 3.
- [ ] **Step 2: Move the pure files** (a move commit).
- [ ] **Step 3: Split out the data and the root files.**
- [ ] **Step 4: Run** the gates and the suite; run the check with history set to
  `layered` for this run only and put the files it still refuses in the report (the
  list keeps `pending` in the commit).
- [ ] **Step 5: Commit.**

### Task 8: history, the adapters

**Files:**
- Move into `crates/leyline-history/src/adapters/`: `repo.rs`, `walk.rs` (less the
  data Task 7 took), and the read of the working folder out of `folder.rs`
  (`Folder::read`, what it calls, and any other part of `folder.rs` that names `gix`,
  the disk or the platform crate), as `impl` blocks and functions in
  `adapters/folder.rs`
- Move: `ports/repository.rs` now names `crate::domain::…` and `crate::error::…` only
- Create: `src/adapters/mod.rs`

**Interfaces:**
- Produces: `Repo` at `sorcerer_leyline_history::adapters::…` and at the root as today.
  `gix` is named only under `adapters/`.

- [ ] **Step 1: Move and split.** `Repo`'s own methods and their visibility do not
  change; a `pub(crate)` item that a use case reached directly (`repo::read_blob`,
  `Skipped`) is reached through the port or stays inside `adapters/`.
- [ ] **Step 2: Run** the gates and the suite, and the tuning test of Task 7.
- [ ] **Step 3: Commit.**

### Task 9: history, the use cases, and on the list

**Files:**
- Move into `crates/leyline-history/src/usecases/`: `lineage/index.rs`,
  `lineage/commit.rs`, `lineage/merge.rs`, `lineage/copies.rs` (as
  `usecases/index_history/`), `lineage/lookup.rs`, `diff.rs`, `syntactic.rs`
- Create: `src/usecases/mod.rs`, `src/usecases/index_history/mod.rs`
- Modify: `src/lib.rs` (declarations and re-exports only), `scripts/layered-crates.txt`

**Interfaces:**
- Consumes: `Repository`, `Reader` (Task 3); the domain and error paths (Task 7).
- Produces: `sorcerer_leyline_history::usecases::…` as public paths, among them
  `index_history`, `lineages_at`, `language_files`, `defs_at`, `index_tree` and the
  semantic diff, each generic over `R: Repository`; `sorcerer_leyline_history::params`
  and every other root name as today.

- [ ] **Step 1: Say `layered leyline-history` and run the check.** Expected: refusals.
- [ ] **Step 2: Move the seven files** (a move commit).
- [ ] **Step 3: Clear what the check refuses.** A rule over data that a use-case file
  holds and a domain file needs moves to the domain. A use-case file that names
  `Budget::seconds` is fine: `budget` is a root file of lang.
- [ ] **Step 4: Compare the exported names. Run** the check, the gates, the suite, and
  history's tests three times.
- [ ] **Step 5: Commit.**

### Task 10: dupes

**Files:**
- Move into `crates/leyline-dupes/src/domain/`: `alike.rs`, `exact.rs`, `report.rs`;
  create `domain/def.rs` (or files named for what they hold) for what `lib.rs` holds
  beyond declarations
- Move into `src/usecases/`: `gather.rs`
- Create: `src/domain/mod.rs`, `src/usecases/mod.rs`, `src/error.rs` if `GatherError`
  is named outside `gather.rs`
- Modify: `scripts/layered-crates.txt`

**Interfaces:**
- Consumes: `sorcerer_leyline_history::ports::…::Repository`,
  `sorcerer_leyline_history::usecases::…` (`lineages_at`), history's and store's domain
  paths.
- Produces: `gather`'s public functions generic over `R: Repository`, with today's
  arguments; every root name as today.

- [ ] **Step 1: Say `layered leyline-dupes` and run the check.** Expected: refusals.
- [ ] **Step 2: Move, make `gather.rs` generic over the port, fix the paths.**
- [ ] **Step 3: Compare the exported names. Run** the check, the gates, the suite.
- [ ] **Step 4: Commit.**

### Task 11: deps, the domain

**Files:**
- Move into `crates/leyline-deps/src/domain/`: `back.rs`, `config.rs`, `entry.rs`,
  `exports.rs`, `graph.rs`, `index.rs`, `lists.rs`, `meaning.rs`, `modules.rs`,
  `places.rs`, `positions.rs`, `through.rs`
- Create: `src/domain/mod.rs`; `src/domain/unavailable.rs` for the data of `runner.rs`
  that a domain file names (`Unavailable`, `RunFailure`, `Named`, `Found`, `FoundBy`,
  `reason_line` if it is pure); `src/domain/tree.rs` for the data and the pure
  functions of `tree.rs` (`TreeDeps`, `NotCovered`, `IndexerId`, `Kept`, `TreePlaces`,
  `TreePositions`, `Edited`, `MAX_NOT_COVERED`, `key_config`, `key_config_without`,
  `errors_file_name`, `made_for_a_tree`); `src/error.rs` if the crate's error types are
  named across layers

**Interfaces:**
- Consumes: the layer paths of lang, store and history (`through.rs` names history's
  `SemanticDiff`, which Task 7 or 9 put in history's domain).
- Produces: `sorcerer_leyline_deps::domain::…`. `runner.rs`, `setup.rs`, `home.rs`,
  `testing.rs` and the rest of `tree.rs` stay where they are until Tasks 12 and 13.

- [ ] **Step 1: Move the twelve files** (a move commit).
- [ ] **Step 2: Split the data out of `runner.rs` and `tree.rs`.**
- [ ] **Step 3: Run** the gates and the suite; run the check with deps set to `layered`
  for this run only and put what it still refuses in the report.
- [ ] **Step 4: Commit.**

### Task 12: deps, the workplace port and the use case

**Files:**
- Create: `crates/leyline-deps/src/ports/mod.rs`, `ports/workplace.rs`;
  `src/usecases/mod.rs`, `usecases/deps_of_tree/` (a `mod.rs` and files named for the
  steps); `src/adapters/mod.rs`, `adapters/scratch_workplace.rs`,
  `adapters/tree.rs` (the public functions with today's signatures)
- Modify: `src/tree.rs` is emptied into those and removed

**Interfaces:**
- Produces, in `ports/workplace.rs`: a trait `Workplace`, the indexer's workplace for
  one tree, with three things and no more:
  - `lock(&self, tree: &Oid) -> Result<Self::Lock, Unavailable>`: the tree's lock, held
    until the value is dropped (today's `lock_tree`);
  - one run (today's `run_once`, whole): given the commit, the language's `DepsConfig`,
    the `Found` indexer, the paths left out by request, the files earlier runs named,
    a rename's edits and the time allowed, it removes what an earlier run left, exports
    the tree, lays the edits over it, writes the data file's files, runs the program
    and removes the folders; it returns what `Ran` holds today, as a domain type, with
    a file the indexer named already given as a path within the export (today's
    `within` and its spellings are the adapter's);
  - keeping a failed run's error output for the tree, or removing the last one when the
    run wrote none (today's write of `errors_file_name`).
- Produces, in `usecases/deps_of_tree/`: the functions that are `deps_at`,
  `positions_at`, `places_at` and `edited_tree` without the scratch folder: each takes
  `&R` with `R: Repository`, the `DepsStore`, `&W` with `W: Workplace`, and the rest of
  today's arguments. `Ask` is their request type and keeps its fields.
- Produces, in `adapters/tree.rs`: `deps_at`, `positions_at`, `places_at`,
  `edited_tree` with exactly today's signatures; each makes a `ScratchWorkplace` from
  its `dir` and the repository and calls the use case.

The order of the use case is today's, step for step, and is the thing a reviewer
checks first: find the indexer; make the key; read the cache; read the remembered
failure; take the lock; read both again under the lock; call `on_run`; run; on a named
file run again without it, calling `on_again`, up to `MAX_NOT_COVERED`; keep the
result or remember the failure; the lock is released after that.

- [ ] **Step 1: Write the failing test,** a new file
  `crates/leyline-deps/tests/workplace.rs`:
  - `two_askers_of_one_tree_run_the_indexer_once`: two threads call `deps_at` for the
    same commit, each with an `Ask` whose `on_run` adds one to a shared count, and with
    the stand-in indexer told to take a moment (the testkit's stand-in, as
    `tests/stop.rs` uses it); both get the same `TreeDeps` and the count is 1.
  - `the_use_case_runs_over_a_workplace_that_is_not_the_disk`: a `Workplace` of the
    test's own whose run hands back the bytes of an index made with
    `sorcerer_leyline_deps::testing`, and counts its calls; the use case gives the
    `TreeDeps` that `deps_at` gives for the same sources, takes the lock once before
    its one run, and on a second ask runs nothing.
- [ ] **Step 2: Run it.** Expected: the first passes already (it pins today's
  behaviour); the second does not compile.
- [ ] **Step 3: Write the port, split `tree.rs`.**
- [ ] **Step 4: Run** the two tests, the gates, the suite, and deps' tests three times
  (`cargo test --offline -p sorcerer-leyline-deps`), the interrupt tests among them.
- [ ] **Step 5: Commit.**

### Task 13: deps, the adapters, and on the list

**Files:**
- Move into `crates/leyline-deps/src/adapters/`: `runner.rs` (less its data),
  `setup.rs`, `home.rs`, `testing.rs` (it starts runs again, which is the adapter's)
- Modify: `src/lib.rs` (declarations and re-exports; `testing` stays public at
  `sorcerer_leyline_deps::testing` under its feature), `scripts/layered-crates.txt`

**Interfaces:**
- Produces: every root name as today, `stop_runs`, `end_runs`, `find`, `setup` among
  them.

- [ ] **Step 1: Say `layered leyline-deps` and run the check.** Expected: refusals.
- [ ] **Step 2: Move the four files; clear what the check refuses.**
- [ ] **Step 3: Compare the exported names. Run** the check, the gates, the suite.
- [ ] **Step 4: Commit.**

### Task 14: The documents

**Files:**
- Create: `docs/layers.md`
- Modify: `README.md`, `docs/store.md` (paths that moved)

`docs/layers.md` says, in plain words and as it is after this stage: the rule and its
table; for each of the six crates what is in each layer, naming the files a reader
would open; the two ports, what each gives and what implements it; the files outside
the layers and why each is there; what the check refuses and how to run it and its
test; that the command-line crate is `pending` until stage B. It is written so that
it can become a chapter of the book in part 5.

- [ ] **Step 1: Write `docs/layers.md`; correct the two documents.**
- [ ] **Step 2: Check every path it names exists** (`ls` each; put the count in the
  report).
- [ ] **Step 3: Run** the gates.
- [ ] **Step 4: Commit.**
