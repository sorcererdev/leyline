# Meeting the monorepo's rules, part 1: the small rules. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** No function over 100 lines and no code in a `mod.rs`, each held by a gate; the repository under Apache-2.0; and not one answer of the engine changed.

**Architecture:** Nothing is redesigned. Each long function keeps the list of its steps and each step becomes a private function below it. The code of each `mod.rs` moves to named files and the `mod.rs` re-exports it, so no caller changes. The length lint is turned on last, when nothing is over the line, so every commit on the way passes the gates.

**Tech Stack:** Rust 2024 (the pinned toolchain), clippy's `too_many_lines`, one shell script with perl for the `mod.rs` rule, the suite and CI's corpus job as the proof.

**Spec:** `docs/design/2026-12-17-monorepo-rules-part1-small-rules.md` (approved by the owner, 17 December 2026).

## Global Constraints

Every task's requirements include these.

1. **No answer of the engine differs by one byte.** No output, message, exit code, order of output or stored value changes. No expected file under any `tests/` directory and no snapshot changes, is added, or is removed.
2. **No test asserts less than it did.** For every test file a task touches, the number of lines holding `assert` is not lower after than before (`/usr/bin/grep -c 'assert' FILE`, both numbers in the report). A test's name changes only when one test becomes two; both names go in the report.
3. **How a long function is split:** the function keeps the list of its steps; each step becomes a private function directly below it, named for what the step does. Comments move with their code.
4. **Not a split:** a part named for its position (`part_one`, `first_half`, `run_inner`); a body moved into a closure or a macro; lines joined, blank lines or comments removed, or `#[rustfmt::skip]`, to get under the line; a new parameter struct whose only reason is to carry a dozen locals to the next half. If a function cannot be split into named steps, stop and say so.
5. **An exception** (`#[expect(clippy::too_many_lines, reason = "...")]`) is allowed only where the body is one table of data and nothing else. Each is listed in the report with its reason. `#[allow]` is never used for this lint.
6. **No new recursion.** A step is called from its function, not from itself, unless the code it came from already recursed.
7. **Nothing becomes more public than it needs.** A moved or new item is private, or `pub(super)` where a sibling file needs it. No item gains `pub` or `pub(crate)` that did not have it, except through a `pub use` or `pub(crate) use` in a `mod.rs` that keeps a path a caller already writes.
8. **No caller changes** because of a `mod.rs` move: every path written today still resolves.
9. **No dependency is added or changed:** `Cargo.lock` does not change.
10. No programming language's name, and no literal standing for one language's convention, in any file under `crates/*/src` except the lang crate's `registry.rs` (`scripts/check-language-neutral.sh`).
11. Every commit is signed off (`git commit -s`) and ends with the co-author line the builder's session specifies.
12. No builder runs an installer, the command `setup`, or a real indexer. A builder runs an ignored test only where its task names it; the rest of the ignored tests are the controller's.
13. Cargo runs with `CARGO_TARGET_DIR=<repo>/target` and `--offline`. The target directory is shared between worktrees and a build can be judged fresh against another worktree's files: before a run that is relied on, `cargo clean --offline -p <each crate the task changed>` (with `--release` for a release run), and the run shows `Compiling` lines for those crates.
14. No home path, no person's name and no private project's name in any committed file.

**The gates**, run from the worktree before every commit:

```bash
cargo fmt --all --check
cargo clippy --offline --workspace --all-targets -- -D warnings
scripts/check-language-neutral.sh
scripts/check-mod-rs.sh          # from Task 2 on
LEYLINE_REQUIRE_TOOLS=1 cargo test --offline --workspace --no-fail-fast
```

The suite today: 1,946 passed, 0 failed, 62 ignored.

**The length check for one crate**, until Task 12 turns the lint on for all (the threshold file is in place from Task 1):

```bash
cargo clippy --offline -p CRATE --all-targets --no-deps -- -D warnings -D clippy::too_many_lines
```

`--no-deps` keeps the check to the crate named: without it clippy also reports the crates it depends on.

## Review Focus

What the design implies and no existing test is sure to catch, most likely first. Each has its check in the task that owns the code.

1. **Two faults at once.** A function that checks several things in turn reports the first fault. A split that reorders the checks reports another. A person who mistypes two things sees a different message than before. Pinned in Tasks 9 and 10 by a test written before the split.
2. **The order of what is written.** Where one loop becomes two passes, or a map is walked where a list was, output can come in another order and still pass a test that sorts. Pinned by the corpus steps that compare bytes (twice, and with one thread): the controller's check after Tasks 4, 5, 6, 8 and 10.
3. **Speed in the hot loops.** `extract`, `visit`, `score_definitions`, `link_by_class` and the graph's `build` run once for every definition or every pair. A step that clones what the whole function borrowed, or allocates what was reused, is slower and passes every test. The controller's timing after Tasks 3, 4 and 6.
4. **A test that asserts less.** A long test split into helpers can lose an assertion between two steps, or a helper can be written and never called. Constraint 2's count, in every task that touches tests, and a compiler warning for an unused function (the gate denies warnings).
5. **A path that no longer resolves, or a helper that became public.** A `mod.rs` item that its child modules reached as `super::name` is, after the move, in a sibling file. Pinned in Task 2 by the build of every target and by the reviewer reading each visibility that changed.

A sixth is already pinned and is named in Task 3: the walks over deeply nested code must not overflow the stack (`deep_nesting_does_not_overflow_the_stack`, `deeply_nested_functions_are_analysed_quickly`, `deeply_nested_lets_are_analysed_quickly`).

## The 46 functions

Measured on `main` at `5f06289` with the monorepo's threshold. `F (n)` is a function and its length.

| Crate | In code | In tests |
|---|---|---|
| `leyline-lang` | `extract.rs`: `extract` (123). `normalize.rs`: `visit` (110) | |
| `leyline-dupes` | `report.rs`: `report` (118) | |
| `leyline-deps` | `graph.rs`: `build` (190), `classify` (115). `places.rs`: `places` (135). `tree.rs`: `edited_tree` (102) | `runner.rs`: `config_parses_pythons_file` (124) |
| `leyline-history` | `lineage/commit.rs`: `descendant` (235), `merge_takes` (135). `lineage/copies.rs`: `fill` (134). `matching/classes.rs`: `link_by_class` (194). `matching/passes.rs`: `same_shape_after_renames` (142). `matching/similar.rs`: `score_definitions` (115). `diff.rs`: `semantic_diff` (152) | `generated_histories.rs`: `step` (163), `merge` (128), `generate` (104). `history_corpora.rs`: `measure` (114). `lineage.rs`: `a_deepened_shallow_clone_is_rebuilt` (106). `matching.rs`: `pairs_at_the_floor_are_linked_in_candidate_order` (110) |
| `leyline-city` | `describe.rs`: `describe` (174). `tree.rs`: `tree` (123). `pack.rs`: `place` (120) | `page_script.rs`: `check` (185). `common/mod.rs`: `fixtures` (113) |
| `leyline-cli` | `rename.rs`: `run` (183). `rename/edits.rs`: `message` (163). `rename/check.rs`: `read_back` (143), `resolved_again` (140). `rename/family.rs`: `family` (115). `main.rs`: `run` (143). `deps.rs`: `each_reason_has_its_advice` (120). `history_questions.rs`: `changed_between` (110). `question.rs`: `users_of` (109) | `folder_reach_corpus.rs`: `the_folder_lists_what_the_commit_lists_on_httpx` (171). `questions.rs`: `origin_gives_the_first_event_and_each_move` (153), `changes_is_by_commit_with_its_kinds` (111). `deps_corpus.rs`: `report_dependency_timings` (147). `corpus.rs`: `fresh_facts_are_well_formed` (127), `labelled_facts_hold` (108). `city_corpus.rs`: `expected_sentences` (119). `history.rs`: `dupes_json_matches_the_contract` (118), `a_shallow_clone_says_so` (104), `diff_json_matches_the_contract` (102). `deps.rs`: `doctor_reports_the_setup_copy_and_the_helpers` (102) |

A task's builder measures its crate again before starting; a function this table does not hold is split as well and named in the report.

## Before Task 1: the controller

- [ ] The worktree `target/wt-rules1` (branch `rules-part1`) has `target/corpora/` with the four links the other worktrees have (`httpx`, `olifant`, `django`, and this repository's history).
- [ ] **The baseline of speed,** on the branch before any change, release profile, each three times, the middle kept in the ledger: `report_timings` and `report_history_timings` (`-p sorcerer-leyline --test corpus -- --ignored --exact NAME --nocapture`), and `report_dependency_timings` (`--test deps_corpus`, with the real indexer).
- [ ] The baseline of CI's corpus job: every step of `.github/workflows/ci.yml`'s `corpus` job run once locally, all passing, the counts they print kept in the ledger.

## The controller's checks between tasks

| After task | Run (release, real build) | Refused when |
|---|---|---|
| 3 | the `corpus` step; the speed reports | a fact or expected file differs; a report more than one tenth slower |
| 4 | the `deps_corpus` step; `report_dependency_timings` | a pinned count differs; more than one tenth slower |
| 5 and 6 | the `corpus` step; the `history_corpora` and `diff_corpora` step; the `properties` step; after 6 the speed reports | any difference; more than one tenth slower |
| 7 | the `history_corpora` and `diff_corpora` step | any failure |
| 8 | the `city_corpus` tests, all five | any difference |
| 9 | `rename_corpus`'s ignored tests | any difference |
| 10 | the `folder_corpus` step; the `corpus` step | any difference |
| 11 | every step of the corpus job | any failure |

A report more than one tenth slower goes back to the task's builder with the function that changed.

---

### Task 1: The licence, and the threshold file

**Files:**
- Create: `LICENSE`, `NOTICE`, `clippy.toml`
- Modify: `Cargo.toml` (the workspace's), every `crates/*/Cargo.toml`, `README.md`

**Interfaces:**
- Produces: `clippy.toml` holding `too-many-lines-threshold = 100`, which the length check of Tasks 3 to 11 reads. The lint itself stays off until Task 12.

- [ ] **Step 1: `LICENSE`.** The Apache-2.0 text as the monorepo has it: 176 lines, 9,723 bytes, sha256 `62c7a1e35f56406896d7aa7ca52d0cc0d272ac022b5d2796e7d6905db8a3636a`. The same bytes are in the cargo registry as `serde`'s `LICENSE-APACHE` (`$CARGO_HOME/registry/src/*/serde-1.*/LICENSE-APACHE`); copy them and check the sum with `shasum -a 256 LICENSE`.
- [ ] **Step 2: `NOTICE`.** Exactly these lines, after checking each against `languages/*/SOURCES`, the two licence files in `languages/python/`, and the `LICENSE` and `Cargo.toml` of each grammar crate in the cargo registry. A line those files do not bear out is reported, not written.

  ```text
  Leyline
  Copyright 2026 The sorcerer authors

  Shipped language grammars and queries (languages/*/SOURCES):
  - tree-sitter-python: MIT, Copyright Max Brunsfeld
  - nvim-treesitter: Apache-2.0
  - tree-sitter-haskell: MIT, Copyright Max Brunsfeld
  - tree-sitter-rust: MIT, Copyright Maxim Sokolov
  - Olifant (the Haskell query): Apache-2.0
  ```
- [ ] **Step 3: the package table.** `[workspace.package]` gains `license = "Apache-2.0"`; every crate's `[package]` gains `license.workspace = true`. Check: `cargo metadata --offline --no-deps --format-version 1 | python3 -c "import json,sys; print({p['name']: p['license'] for p in json.load(sys.stdin)['packages']})"` shows `Apache-2.0` for all eight.
- [ ] **Step 4: `clippy.toml`** with the one line `too-many-lines-threshold = 100`. Check: `cargo clippy --offline -p sorcerer-leyline-dupes --all-targets --no-deps -- -D clippy::too_many_lines` fails and names `report` with `(118/100)`.
- [ ] **Step 5: `README.md`** gains one line saying the code is under Apache-2.0, pointing at `LICENSE` and `NOTICE`.
- [ ] **Step 6:** the gates pass (suite 1,946 passed, 0 failed, 62 ignored; `Cargo.lock` unchanged). Commit: `Apache-2.0, with the notice; the threshold for long functions`.

### Task 2: No code in a `mod.rs`, and its gate

**Files:**
- Create: `scripts/check-mod-rs.sh`; the named files that take the code, beside each `mod.rs`
- Modify: `crates/leyline-history/src/matching/mod.rs`, `crates/leyline-history/src/lineage/mod.rs`, `crates/leyline-city/tests/common/mod.rs`, `crates/leyline-cli/tests/common/mod.rs`, `crates/leyline-deps/tests/common/mod.rs`, `crates/leyline-history/tests/common/mod.rs`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces: `scripts/check-mod-rs.sh [ROOT]`, exit 0 when every `mod.rs` under ROOT (default: the repository) holds only declarations, else exit 1 after printing, for the first offending line of each file, `FILE:LINE: a mod.rs holds only mod and use lines; move this to a named file: THE LINE`.

- [ ] **Step 1: the script.** The monorepo's rule, as its own script has it (the controller gives its text with the task): a `mod.rs` may hold blank lines, comments (`//` and block comments), attributes that fill a line (`#[...]`, `#![...]`), `mod NAME;` and `use ...;` with or without `pub` or `pub(...)`, a `use` over several lines. Directories named `target`, `.git`, `node_modules` and `corpus` are not searched. Files are taken in sorted order.
- [ ] **Step 2: see it fail.** `scripts/check-mod-rs.sh` exits 1 and names all six files. Then, in a directory made with `mktemp -d`, plant one `mod.rs` for each allowed form and one for each of a function, a struct, an `impl`, a `const` and a `#[cfg(test)] mod tests { ... }` block; the first passes and each of the others is named. Put the commands and what they printed in the report.
- [ ] **Step 3: move the code.** For each of the six files, the code goes to files named for what they hold, and the `mod.rs` keeps `mod` lines and the `use` lines that keep every path resolving (`pub use NAME::*;` in a test's `common`, the narrowest `use` in `src`). No file outside the six directories changes. Constraint 7 holds: list in the report every item whose visibility changed, with the sibling that needs it.
- [ ] **Step 4:** `scripts/check-mod-rs.sh` exits 0. `cargo build --offline --workspace --all-targets` shows no warning. `git diff --stat` shows changes only in the six directories, `scripts/` and the workflow.
- [ ] **Step 5: CI.** The `check` job gains `- run: scripts/check-mod-rs.sh` beside the other script.
- [ ] **Step 6:** the gates pass with the same counts. The assertion counts of constraint 2, for each `common` directory as a whole, are in the report. Commit: `no code in a mod.rs, and the check for it`.

### Task 3: `leyline-lang` and `leyline-dupes`

**Files:**
- Modify: `crates/leyline-lang/src/extract.rs` (`extract`), `crates/leyline-lang/src/normalize.rs` (`visit`), `crates/leyline-dupes/src/report.rs` (`report`)

- [ ] **Step 1:** the length check for the two crates lists exactly these three. Keep the output.
- [ ] **Step 2:** split each (constraints 3 to 6). `visit` and `extract` run once for every node or definition of every file: a step borrows what its function borrowed, and nothing is cloned or collected that was not before.
- [ ] **Step 3:** the length check passes for both crates.
- [ ] **Step 4:** `cargo test --offline -p sorcerer-leyline-lang -p sorcerer-leyline-dupes` passes in the debug profile, with `deep_nesting_does_not_overflow_the_stack`, `deeply_nested_functions_are_analysed_quickly` and `deeply_nested_lets_are_analysed_quickly` among those run.
- [ ] **Step 5:** the gates pass with the same counts. Commit: `lang, dupes: no function over 100 lines`.

### Task 4: `leyline-deps`

**Files:**
- Modify: `crates/leyline-deps/src/graph.rs` (`build`, `classify`), `crates/leyline-deps/src/places.rs` (`places`), `crates/leyline-deps/src/tree.rs` (`edited_tree`), `crates/leyline-deps/tests/runner.rs` (`config_parses_pythons_file`)

- [ ] **Step 1:** the length check for the crate lists exactly these five.
- [ ] **Step 2:** split each. In `build`, the order in which nodes and edges are made is the order they are written in: a step that fills a map does not replace a step that pushed to a list.
- [ ] **Step 3:** `config_parses_pythons_file` becomes helpers or two tests; the count of constraint 2 for `runner.rs` is in the report.
- [ ] **Step 4:** the length check passes; `cargo test --offline -p sorcerer-leyline-deps` passes.
- [ ] **Step 5:** the gates pass. Commit: `deps: no function over 100 lines`.

### Task 5: `leyline-history`, the lineage

**Files:**
- Modify: `crates/leyline-history/src/lineage/commit.rs` (`descendant`, `merge_takes`), `crates/leyline-history/src/lineage/copies.rs` (`fill`)

- [ ] **Step 1:** the length check for the crate lists these three among the crate's thirteen.
- [ ] **Step 2:** split each. `descendant` is 235 lines: its steps are the cases it tells apart, and each case becomes a function named for the case.
- [ ] **Step 3:** the length check no longer lists them. `cargo test --offline -p sorcerer-leyline-history` passes, the generated histories among it.
- [ ] **Step 4:** the gates pass. Commit: `history: the lineage's long functions split`.

### Task 6: `leyline-history`, matching and the diff

**Files:**
- Modify: `crates/leyline-history/src/matching/classes.rs` (`link_by_class`), `crates/leyline-history/src/matching/passes.rs` (`same_shape_after_renames`), `crates/leyline-history/src/matching/similar.rs` (`score_definitions`), `crates/leyline-history/src/diff.rs` (`semantic_diff`)

- [ ] **Step 1:** the length check lists these four among the crate's ten.
- [ ] **Step 2:** split each. `score_definitions` and `link_by_class` run for every candidate pair: as in Task 3, nothing new is cloned or collected. The counters of `MatchWork` count what they counted.
- [ ] **Step 3:** the length check lists only the six in tests. `cargo test --offline -p sorcerer-leyline-history` passes; `class_timings` and `reorganisation_timings` are the controller's.
- [ ] **Step 4:** the gates pass. Commit: `history: matching and the diff, no function over 100 lines`.

### Task 7: `leyline-history`, the tests

**Files:**
- Modify: `crates/leyline-history/tests/generated_histories.rs` (`step`, `merge`, `generate`), `crates/leyline-history/tests/history_corpora.rs` (`measure`), `crates/leyline-history/tests/lineage.rs` (`a_deepened_shallow_clone_is_rebuilt`), `crates/leyline-history/tests/matching.rs` (`pairs_at_the_floor_are_linked_in_candidate_order`)

- [ ] **Step 1:** the counts of constraint 2 for the four files, before.
- [ ] **Step 2:** split each. `step`, `merge` and `generate` make random histories from a seed: the generator draws the same random numbers in the same order, so the same seed makes the same history. Check it: `generate(seed)` returns the history and its shape; before the split, print for three seeds a value that stands for all of both (their `Debug` text hashed, in a throwaway line that is not committed); after, the same three values.
- [ ] **Step 3:** `measure` is used only by ignored tests: `cargo test --offline -p sorcerer-leyline-history --no-run` compiles it; the controller runs it.
- [ ] **Step 4:** the length check passes for the whole crate. `cargo test --offline -p sorcerer-leyline-history` passes. The counts after are in the report.
- [ ] **Step 5:** the gates pass. Commit: `history: its tests, no function over 100 lines`.

### Task 8: `leyline-city`

**Files:**
- Modify: `crates/leyline-city/src/describe.rs` (`describe`), `crates/leyline-city/src/tree.rs` (`tree`), `crates/leyline-city/src/pack.rs` (`place`), `crates/leyline-city/tests/page_script.rs` (`check`), and the file of `tests/common/` that holds `fixtures` after Task 2

- [ ] **Step 1:** the length check for the crate lists exactly these five; the counts of constraint 2 for the two test files, before.
- [ ] **Step 2:** split the three in code. `describe`'s documented panics stay as they are, with their messages. The description's bytes are the proof: `cargo test --offline -p sorcerer-leyline-city` passes, the tests of the same bytes twice among it.
- [ ] **Step 3:** `check` becomes one function for each step of the page it checks, called in the order they ran; `fixtures` becomes one function for each fixture or group. Every call `check` made is still made: the count of constraint 2 for `page_script.rs` is not lower.
- [ ] **Step 4:** the length check passes for the crate. The gates pass. Commit: `city: no function over 100 lines`.

### Task 9: `leyline-cli`, the command `rename`

**Files:**
- Modify: `crates/leyline-cli/src/rename.rs` (`run`), `crates/leyline-cli/src/rename/edits.rs` (`message`), `crates/leyline-cli/src/rename/check.rs` (`read_back`, `resolved_again`), `crates/leyline-cli/src/rename/family.rs` (`family`)
- Test: `crates/leyline-cli/tests/rename.rs`

- [ ] **Step 1: the test of two faults, first.** Read `run` and write down, in the report, the faults it can report in the order it checks them. For the first two that one command line can hold at once, add `rename_reports_the_first_of_two_faults` to `tests/rename.rs`: it pins the whole of stderr and the exit code as they are today. It passes before the split. If `run`'s early returns allow more than one such pair, pin two.
- [ ] **Step 2:** split the five. `message` builds what the person reads: its text is pinned by the existing tests of `rename`, and no word of it changes.
- [ ] **Step 3:** the length check for the crate no longer lists them (it lists the four of Task 10 and the eleven of Task 11). `cargo test --offline -p sorcerer-leyline --test rename` passes, the new test among it.
- [ ] **Step 4:** the gates pass, the suite one test higher (1,947 passed if one was added). Commit: `rename: no function over 100 lines`.

### Task 10: `leyline-cli`, the rest of its code

**Files:**
- Modify: `crates/leyline-cli/src/main.rs` (`run`), `crates/leyline-cli/src/deps.rs` (`each_reason_has_its_advice`), `crates/leyline-cli/src/history_questions.rs` (`changed_between`), `crates/leyline-cli/src/question.rs` (`users_of`)
- Test: `crates/leyline-cli/tests/cli.rs`

- [ ] **Step 1: the test of two faults, first.** As in Task 9, for `main.rs`'s `run`: `the_first_of_two_faults_is_reported` in `tests/cli.rs` pins stderr and the exit code for a command line with the first two faults `run` checks that can be given together. It passes before the split.
- [ ] **Step 2:** split the four. `each_reason_has_its_advice` is a test inside the code (the file's `#[cfg(test)]` part): if its body is one table of reasons and advice and nothing else, it is the one place constraint 5 may apply; if it is a table and then assertions, the table becomes a function that returns it.
- [ ] **Step 3:** the length check lists only the eleven in tests. `cargo test --offline -p sorcerer-leyline` passes.
- [ ] **Step 4:** the gates pass. Commit: `cli: its code, no function over 100 lines`.

### Task 11: `leyline-cli`, the tests

**Files:**
- Modify: `crates/leyline-cli/tests/folder_reach_corpus.rs`, `questions.rs`, `deps_corpus.rs`, `corpus.rs`, `city_corpus.rs`, `history.rs`, `deps.rs` (the eleven functions of the table)

- [ ] **Step 1:** the counts of constraint 2 for the seven files, before.
- [ ] **Step 2:** split each of the eleven. Five are used only by ignored tests (`the_folder_lists_what_the_commit_lists_on_httpx`, `report_dependency_timings`, `fresh_facts_are_well_formed`, `labelled_facts_hold`, `expected_sentences`): the builder compiles them (`cargo test --offline -p sorcerer-leyline --no-run`) and the controller runs them. `expected_sentences` counts the sentences again from `changed`'s answer: it stays one independent count, not a call into the engine's code.
- [ ] **Step 3:** the length check passes for the crate. `cargo test --offline -p sorcerer-leyline` passes. The counts after are in the report.
- [ ] **Step 4:** the gates pass. Commit: `cli: its tests, no function over 100 lines`.

### Task 12: The lint, on for the workspace

**Files:**
- Modify: `Cargo.toml` (the workspace's), every `crates/*/Cargo.toml`
- Modify: `docs/decisions.md`

**Interfaces:**
- Consumes: `clippy.toml` (Task 1); a workspace where the length check passes for every crate (Tasks 3 to 11).

- [ ] **Step 1: see that nothing is over the line.** `cargo clippy --offline --workspace --all-targets -- -D warnings -D clippy::too_many_lines` passes. If it does not, stop and report the functions it names.
- [ ] **Step 2: the three settings the monorepo has.** The workspace's `Cargo.toml` gains

  ```toml
  [workspace.lints.clippy]
  too_many_lines = "warn"
  ```

  and every crate's `Cargo.toml` gains

  ```toml
  [lints]
  workspace = true
  ```
- [ ] **Step 3: see the gate refuse.** Add to any crate a function of 101 lines of code (a throwaway, not committed): `cargo clippy --offline --workspace --all-targets -- -D warnings` fails and names it with `(101/100)`. Remove it; the gate passes. The commands and their output are in the report.
- [ ] **Step 4:** list every `#[expect(clippy::too_many_lines` in the workspace (`/usr/bin/grep -rn 'too_many_lines' crates`) in the report, each with its reason.
- [ ] **Step 5: `docs/decisions.md`** gains a section for this part: the two rules and their gates, the licence, and the sign-off.
- [ ] **Step 6:** the gates pass. Commit: `the length lint, on for every crate`.

## After Task 12: the controller

- [ ] Every step of CI's corpus job, run locally on a real release build, passes with the counts of the baseline.
- [ ] The three speed reports, three times each, the middle beside the baseline's. More than one tenth slower goes back to the builder of the function that changed.
- [ ] The whole-branch review, on the most capable model, with the design's four failures as its questions.
- [ ] The outcome, `docs/plans/2026-12-17-monorepo-rules-part1-small-rules-outcome.md`: the counts before and after, each test split in two, each exception with its reason, the speed table, the rulings made in the build.
- [ ] The owner is asked before the merge into `main` and before the push.
