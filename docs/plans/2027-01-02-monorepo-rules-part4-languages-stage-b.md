# Part 4, stage B: the platform functions from the monorepo's core. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

Status: approved by the owner on 2 January 2027, without the trial. Task 4 is not
built: `process::start` with `Running` stays Leyline's own, on what was read of the
core's code and written below. Tasks 1, 2, 3 and 5 are built.

**Goal:** Leyline's platform crate takes from `sorcerer-core` the functions the two
share, and on macOS the user's cache folder moves to where the core puts it.

**Architecture:** The platform crate keeps its public names and hands them on from
`sorcerer_core::adapters::platform`, so no caller changes. Two functions are the core's
as they are. The cache folder is the core's answer to the values Leyline lets through.
Starting a program stays Leyline's own: the design's trial of the core's code in CI was
dropped on the owner's word, since reading shows two of Leyline's promises the core's
code does not keep on Windows.

**Tech Stack:** Rust 1.98.1, edition 2024; `sorcerer-core` `=0.17.1`, which brings
`process-wrap` 10.0.2 and `dunce` 1.0.5 (both already in `Cargo.lock`).

**Spec:** `docs/design/2026-12-31-monorepo-rules-part4-languages.md`, "Stage B: the
platform functions".

## What was read before this plan

The four functions were read in both places: Leyline at `main` `2440b4f`, the core as
published (0.17.1, with `process-wrap` 10.0.2 as locked).

- **`paths::canonical`** and **`paths::set_directory_modified`** are the same code in
  both, line for line.
- **`dirs::user_cache_dir`** differs in four ways. The core takes its own `Env` (text
  values, an empty one unset); Leyline takes a closure of any values. The core takes a
  relative value as it is; Leyline lets it tell nothing. The core cannot be given a value
  that is not UTF-8. On macOS the core answers `XDG_CACHE_HOME`, else `.cache` under the
  home; Leyline answers `Library/Caches` under the home.
- **`process::start` with `Running`** differs on Windows in two ways that Leyline's own
  comments promise otherwise.
  1. The core's start sets the creation flags to "suspended" alone, and whatever flags
     the command carried are overwritten. Leyline's also makes the program the leader of
     a new console group with Ctrl-C turned off, so that an interrupt of Leyline does
     not reach an indexer before Leyline's own stop does.
  2. The core's `try_wait` answers "still running" until the whole job is empty, and its
     wait for the job has no limit. Leyline's answers the program's own exit, and waits
     for the job five seconds at most.

  On Unix both start a process group. The core's `stop_group` signals the group also
  after the program was waited for; Leyline's does not, and its one caller never asks.
- **Callers.** `start`: one, `crates/leyline-deps/src/adapters/runner.rs`.
  `user_cache_dir`: one, `crates/leyline-deps/src/adapters/home.rs`. `canonical`: seven
  files, all under an `adapters/` folder, and about fifteen test files.
  `set_directory_modified`: one test file.
- `testing::start_in_group` and `testing::stop_group_of` are built on the platform
  crate's own `group` module and hand out a `std::process::Child`. They are used by the
  crate's tests and by `crates/leyline-cli/tests/rename_corpus.rs`. The core's `Running`
  does not give its child away, so that module stays whatever the trial says.
- The recordings set `LEYLINE_HOME`, so the cache folder's move changes no recorded
  answer.

## Global Constraints

- No file under `crates/*/src` outside `crates/leyline-platform/` changes, except the
  comment at the top of `home` in `crates/leyline-deps/src/adapters/home.rs`. No caller
  changes.
- `crates/leyline-platform/src/files.rs`, `stand_in_needs.rs` and
  `process/signals.rs` are not touched.
- No hash, recorded answer or expected file changes.
- `sorcerer_core` is named only where it is today and in
  `crates/leyline-platform/src/paths.rs`, `dirs.rs` and `process.rs`.
- `Cargo.lock`: no package is added or removed and none changes its version.
- No test and no builder touches the network. A builder never runs
  `scripts/test-grammars.sh`, `scripts/fetch-corpora.sh`, `npm`, the real indexer, or
  `leyline setup`.
- Every cargo command runs with `CARGO_TARGET_DIR` set to the shared target folder the
  controller names, never into the worktree's own `target/`, and with `LEYLINE_GRAMMARS`
  set to `<shared target folder>/test-grammars`. Nothing runs with that variable unset
  or empty.
- A run counts only when it compiled this worktree's code: clean the ten crates in that
  profile first (`cargo clean -p sorcerer-leyline -p sorcerer-leyline-city
  -p sorcerer-leyline-history -p sorcerer-leyline-deps -p sorcerer-leyline-store
  -p sorcerer-leyline-lang -p sorcerer-leyline-dupes -p sorcerer-leyline-testkit
  -p sorcerer-leyline-platform -p sorcerer-leyline-record`).
- The five checks pass at every commit: `scripts/check-language-neutral.sh`,
  `check-mod-rs.sh`, `check-platform.sh`, `check-layers.sh`, `check-layers-test.sh`. So do
  `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
- A builder has one system, the development machine's (macOS). What a task changes for
  Linux or Windows is written so that it compiles there by reading, and CI is its proof.
- Every commit is signed off by hand: a `Signed-off-by:` line with the configured name
  and email, then the builder's own co-author line. No `-s`.
- Never: `git stash`, `reset`, `checkout`, `switch`, `restore`, `clean`, `rebase`,
  `revert`, `push`, or an amended commit.
- No personal name and no home path with an account name in any committed file.

## Review Focus

1. **A cache variable whose value is not UTF-8.** It tells nothing, as an empty one
   does, and a valid one beside it is still read. Test in task 2.
2. **An empty or a relative value,** now on macOS too. Tests in task 2 (the tables).
3. **A Mac that has the old folder.** With `Library/Caches/leyline` under the home
   holding an installed copy, the user's folder is not there, and nothing in the old
   folder is read, moved or removed. Test in task 2.
4. **A developer's own `XDG_CACHE_HOME`.** On macOS the variable is now read. With it
   set where the suite runs, no test writes into it. The controller's run, in the final
   proofs.
5. **A program that ends while something it started still runs.** `try_wait` answers
   the program's exit at once. Test in task 3, on Leyline's own code. It is one of the
   two promises the core's code does not keep on Windows, so whoever replaces `start`
   at the move meets it.

---

### Task 1: `canonical` and `set_directory_modified` are the core's

**Files:**
- Modify: `crates/leyline-platform/Cargo.toml`, `crates/leyline-platform/src/paths.rs`,
  `Cargo.lock`

**Interfaces:**
- Produces: the same two public paths as today,
  `sorcerer_leyline_platform::paths::canonical(path: &Path) -> io::Result<PathBuf>` and
  `sorcerer_leyline_platform::paths::set_directory_modified(dir: &Path, time: SystemTime) -> io::Result<()>`,
  now by `pub use sorcerer_core::adapters::platform::paths::{canonical, set_directory_modified};`.

- [ ] **Step 1:** `Cargo.toml`: add `sorcerer-core = "=0.17.1"` with a comment saying
  which functions come from it. Remove `dunce` and its comment (nothing else in the crate
  uses it).
- [ ] **Step 2:** `paths.rs`: the `pub use` above replaces both functions and
  `open_directory_for_times`. The module's comment says the two are the core's, and keeps
  what Leyline's own comment said of Windows paths that keep the `\\?\` prefix. The five
  tests stay as they are.
- [ ] **Step 3:** Run the platform crate's tests, then the suite. `git diff Cargo.lock`
  shows no `[[package]]` added, removed or at another version. Commit.

### Task 2: the cache folder is the core's, and moves on macOS

**Files:**
- Modify: `crates/leyline-platform/src/dirs.rs`, `crates/leyline-platform/src/testing.rs`
  (`user_cache_vars` and its comment), `crates/leyline-deps/src/adapters/home.rs` (the
  comment only)
- Test: `crates/leyline-platform/src/dirs.rs` (its tables),
  `crates/leyline-deps/tests/runner.rs` (beside `home_without_the_variable`)

**Interfaces:**
- Consumes: `sorcerer_core::adapters::platform::dirs::user_cache_dir(env: &dyn Env) -> Option<PathBuf>`
  and `sorcerer_core::adapters::env::MapEnv` (`MapEnv::default().var_set(name, value)`).
- Produces: `dirs::user_cache_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>`,
  the signature unchanged. Each of `XDG_CACHE_HOME`, `HOME` and `LOCALAPPDATA` is passed
  to the core only when it is set, not empty, UTF-8 and an absolute path; the answer is
  the core's for those. The three private `cache_dir` functions are deleted.
- `testing::user_cache_vars()` answers `XDG_CACHE_HOME` and `HOME` on every Unix system,
  macOS included, and `LOCALAPPDATA` on Windows.
- `dirs::user_data_dir` answers as today on every system. On Windows it reads
  `LOCALAPPDATA` itself (set, not empty, absolute), no longer through the cache's
  function.

- [ ] **Step 1: the tables.** In `dirs.rs`: delete the macOS table of
  `user_cache_dir`; the other Unix table is gated `#[cfg(not(windows))]` and is otherwise
  as it is. Add to it and to the Windows table, with `crate::testing::name_not_utf8()`
  as the last part of an absolute path:

  ```rust
  // Unix: a home that is not UTF-8 tells nothing; a valid XDG_CACHE_HOME beside it is read.
  assert_eq!(user_cache_dir(&os_vars(&[("HOME", odd.as_os_str())])), None);
  assert_eq!(
      user_cache_dir(&os_vars(&[("HOME", odd.as_os_str()), ("XDG_CACHE_HOME", OsStr::new("/x"))])),
      p("/x")
  );
  // Windows: the same for LOCALAPPDATA.
  assert_eq!(user_cache_dir(&os_vars(&[("LOCALAPPDATA", odd.as_os_str())])), None);
  ```

  `os_vars` is the tests' `vars` for values that are not text; its form is the
  builder's. The tables of `user_data_dir`, `user_home` and `git_config_home` do not
  change.
- [ ] **Step 2: the old folder.** In `crates/leyline-deps/tests/runner.rs`:

  ```rust
  #[test]
  fn the_old_folder_on_a_mac_is_not_the_users_folder_and_is_left_alone() {
      // <h>/Library/Caches/leyline/indexers/python/scip-python-0.6.8/marker holds "x".
      // let env = with_home(&h, &[]);
      // home(&env) is Some wherever user_cache_dir(&env) is (not on a system that reads
      // the cache folder from another variable), and when it is Some it does not start
      // with <h>/Library.
      // The marker still holds "x" afterwards.
  }
  ```

- [ ] **Step 3:** Run both. On macOS the second test fails (the folder is under
  `Library/Caches`), and the Unix table fails where it reads `XDG_CACHE_HOME`.
- [ ] **Step 4:** Implement as the Interfaces say. Bring the comments of
  `user_cache_dir`, `user_cache_vars` and `home` up to date: each says the folder on
  each system, and `user_cache_dir`'s says which of its rules are Leyline's (empty,
  relative) and which are the core's (where the folder is; text only).
- [ ] **Step 5:** Run the suite. Find every test that gives a child a home and no
  `LEYLINE_HOME`, and check by reading that none relies on the cache folder being under
  `Library`. Read `.github/workflows/ci.yml` for a step that names the macOS folder; the
  report says what was found. Commit.

### Task 3: a test holds what `try_wait` promises

**Files:**
- Test: `crates/leyline-platform/src/process.rs` (its test module only)

**Interfaces:**
- Consumes: the test module's own `this_binary_playing`, `ids_written_to`, `ended`,
  `is_running`, `PIDS`.
- Produces: a new part of `a_part_played_by_a_started_program`, named
  `starts a child and exits with 3`: it starts this binary again playing `waits`, writes
  its own id and the child's to the file `PIDS` names as the part `starts a child` does,
  then exits with the code 3 without waiting for the child. And the test:

  ```rust
  #[test]
  fn a_program_that_ends_while_its_child_runs_is_seen_to_have_ended() {
      // start() the part; read both ids; ended(&mut running) answers a status whose code
      // is 3 while is_running(child) is still true.
  }
  ```

- [ ] **Step 1:** Write the part and the test. The test leaves no process behind on any
  system, also when it fails: the child is ended by the test's own means, as
  `an_interrupt_of_a_program_does_not_reach_the_child_it_started` ends its child.
- [ ] **Step 2:** Run it twenty times in a row on the development machine; it passes
  each time. Run the suite. Commit. No product code changes in this task.

### Task 4: the trial of `start` and `Running` from the core

**Not built.** The owner dropped the trial on 2 January 2027 ("Approve, no trial").
`start` and `Running` stay Leyline's own. The task is kept here as it was written, for
the record.

**Files:**
- Modify: `crates/leyline-platform/src/process.rs`

**Interfaces:**
- Produces: `sorcerer_leyline_platform::process::{start, Running}` by
  `pub use sorcerer_core::adapters::platform::process::{Running, start};`. Leyline's own
  `Running`, its `impl` and its `start` are deleted. The `group` module stays whole: the
  test helpers start and end a group through it, and `ended_by_signal` and
  `base_environment` are answered by it. `ended_by_signal`, `base_environment`,
  `on_stop_signal` and `signals` are not changed.

- [ ] **Step 1:** Make the change. No test changes. The module's comment says that
  `start` and `Running` are the core's, and says nothing the core's code does not do.
- [ ] **Step 2:** Run the platform crate's tests and the suite on the development
  machine. A test that fails here is reported, not repaired. Commit, whatever the
  result, with the result in the message.
- [ ] **Step 3 (the controller's):** push, and read CI once. When a test failed on the
  development machine, the trial has its answer and this step is skipped.
- [ ] **Step 4:** By the result:
  - **Every test that passed after task 3 passes on the three systems:** the change
    stays. The comment of `group` says it is kept for the test helpers.
  - **Any such test fails on any system:** `start` and `Running` stay Leyline's. The
    file is put back as task 3 left it
    (`git show <task 3's commit>:crates/leyline-platform/src/process.rs`, written over the
    file), the suite is run, and a new commit says which tests failed and where. The
    report names each failed test, its system, and what the core's code does there.

  Reading expects the second: on Windows,
  `an_interrupt_of_a_program_does_not_reach_the_child_it_started` (no console group of
  its own) and `a_program_that_ends_while_its_child_runs_is_seen_to_have_ended` (the job
  is waited for).

### Task 5: the documents

**Files:**
- Modify: `README.md`, `docs/decisions.md`, `docs/layers.md`, `scripts/layered-crates.txt`

- [ ] **Step 1:** `README.md`: where the user's folder is on macOS
  (`$XDG_CACHE_HOME/leyline` when that is an absolute path, else `~/.cache/leyline`), and
  one sentence for a Mac that ran `setup` before: run it once more; the old folder
  `~/Library/Caches/leyline` is not read and can be removed by hand.
- [ ] **Step 2:** `docs/decisions.md`, a section dated the day it is written: the
  functions taken from the core and how (the crate's names kept); the rules of the cache
  folder that are Leyline's and the ones that are the core's; the move on macOS and that
  nothing looks at the old folder; that `start` with `Running` stays Leyline's, the two
  differences read in the core's code on Windows (under "What was read before this
  plan"), and that the owner dropped the trial in CI on 2 January 2027. The
  calls listed at the end of this plan go under "not confirmed by the owner" unless the
  controller says the owner has confirmed them.
- [ ] **Step 3:** `docs/layers.md`: the platform crate's paragraph says what is the
  core's. `scripts/layered-crates.txt`: the reason on the platform crate's line says that
  part of it is the core's and the rest waits for the core to have it.
- [ ] **Step 4:** The five checks and the suite. Commit.

---

## For the one who runs the build

- **Where.** Branch `languages`, worktree `target/wt-languages`, brought to `main` by a
  fast-forward before this plan was committed there. Fetch and compare before each push.
- **The base** is `main` at `2440b4f`: the suite is 2,882 passed, 0 failed, 79 ignored.
  The reference recordings are `target/recordings/lines-acf9e2e` and
  `lines-acf9e2e-indexer` in the main checkout, made from the tree one document commit
  before the base. If `main` has taken code since, both are recorded again at the new
  base before task 1.
- **CI** is read at the head, with one watcher and one read, after the branch has
  taken `main` in. Builders never push.
- **Before the end** the branch takes `main` in, and the proofs run on the result:
  1. The suite: every test of the base passes, plus the tests this stage adds, each
     named in the outcome.
  2. Both recordings (`scripts/record-answers.sh`, with and without the real indexer)
     equal the reference byte for byte, the `city` answers and pages included.
  3. A release build of the workspace, all targets, has no warning.
  4. The five checks, `fmt` and `clippy`.
  5. `Cargo.lock` against the base: no package added, removed or changed.
  6. The suite once more with `XDG_CACHE_HOME` naming a new empty folder under the
     shared target folder: it passes, and the folder is empty afterwards.
  7. httpx `city --deps`, first run and a repeat, against the base's program, with the
     load read before and after. Nothing on that path changes; a figure more than a
     tenth slower is repeated on a quiet machine before it is believed.
  8. CI at the head is green on the six jobs. On macOS the job that runs `setup` shows
     the copy under `.cache/leyline`.
- **The outcome** is `docs/plans/2027-01-02-monorepo-rules-part4-languages-stage-b-outcome.md`.
  Beside the usual parts it lists, for the move, every public item of the platform crate
  against the core's platform module: the core has it as it is; the core has it and
  differs (how); the core lacks it.

## Calls made in this plan, for the owner to check

1. The platform crate keeps its names and hands the core's functions on, so no caller
   changes. The other way, each caller naming the core, is left to the move.
2. `user_cache_dir` keeps Leyline's rule that an empty or a relative value tells
   nothing, by what it passes to the core.
3. A value that is not UTF-8 now tells nothing for the cache folder. Today such a home
   gives a folder. `LEYLINE_HOME` still takes any path.
4. On macOS `XDG_CACHE_HOME` is read, as the core reads it.
5. On Windows the data folder reads `LOCALAPPDATA` itself, so nothing but the cache
   folder changes in this stage.
6. Nothing looks at the old folder on a Mac: `doctor` says what it says on a new
   machine, and the README says to run `setup` once more.
7. Decided by the owner on 2 January 2027: the trial is not run, and `start` stays
   Leyline's on what was read.
8. The test of task 3 is kept without the trial: it holds a promise of `try_wait` that
   no test held, and that the core's code does not keep on Windows.
9. Stage B is built on the branch `languages`, as the design names one branch for both
   stages.

## What needs the owner's word before it happens

1. Pushing the branch `languages` and reading its CI runs. The leave given with the
   design on 31 December 2026 named this branch; it is read here as covering this stage.
   If it does not, nothing is pushed until the owner says so.
2. The merge into `main` and the push of `main`.
3. Any deletion: branches, worktrees, scratch folders, recordings.
