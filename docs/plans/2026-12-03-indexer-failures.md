# A File the Indexer Cannot Analyse: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When the indexer fails on one file of a tree, the engine leaves that file out, runs again, stores the result with the files not covered, says so in every answer, and remembers a failure that remains.

**Architecture:** The runner reports what a failed run named. `deps_at` loops over runs, leaving out what was named, and stores the files not covered with what the index says; a failure is stored under the same key. Files left out by request (the ignore set, or a `diff` evening its two revisions) join the key. The command line prints the note and the per-definition marks.

**Tech Stack:** Rust, the existing crates; the `regex` crate (new, in `montjoie-deps`); SQLite through `rusqlite` as today.

**Spec:** `docs/design/2026-12-03-indexer-failures.md` ("the design"). Section numbers below are its.

## Global Constraints

- Frozen: everything under `crates/montjoie-history/src/matching/`, `params.rs`, `EVENTS_VERSION`, `languages/*/language.toml`, `tags.scm`, `likeness.toml`, `tests.toml`. No existing hash moves (`crates/montjoie-lang/tests/pinned_hashes.rs`).
- `languages/python/deps.toml` changes by the `[failure]` table of Task 1 and by nothing else.
- No language's or indexer's name in any file under `crates/*/src` except `crates/montjoie-lang/src/registry.rs` (`scripts/check-language-neutral.sh` must pass). Messages name the indexer through `DepsConfig::indexer`.
- No test and no builder runs the real indexer, `npm`, `npx` or any installer. Tests use stand-in scripts, which run only programs by absolute path (`/bin/cp`, `/bin/sh`).
- Unix only, as today, for anything that runs an indexer.
- An output never holds an absolute path: a file of the tree is named from the tree's root, a file of the dependency directory by its name.
- A tree the indexer analyses whole, in a project with no ignore file, gets the answers it gets today: text outputs byte for byte, JSON the same but for the new fields.
- `MAX_NOT_COVERED` = 5. The error output kept is at most 64 KiB (`ERROR_TAIL`).
- Each task ends with `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean, `scripts/check-language-neutral.sh` passing and `cargo test --workspace` passing (run it in the background; it takes several minutes).
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **A named path that does not come back as a file of the export** (a quote in it, bytes that are not UTF-8, `..`, a path outside the export, the engine's own written configuration file, a file already left out): the half fails with the "not a file of the export" reason; no panic, no further run. Test in Task 3.
2. **Two processes on one tree, the first of which fails:** the second, once it has the lock, finds the remembered failure and runs nothing. Test in Task 3.
3. **A file the indexer names that the engine does not read** (over the size limit, so exported and not parsed): it is left out and the run repeated, and it is not in `TreeDeps::not_covered` nor in the note. Test in Task 3.
4. **An error output of many megabytes:** only its end is read; the kept file is at most 64 KiB; the pattern is still found at the end. Test in Task 1.
5. **A remembered run over budget, asked again with a larger budget:** the indexer runs; with the same or a smaller one it does not. Test in Task 3.

---

### Task 1: The runner says what a failed run named

**Files:**
- Modify: `languages/python/deps.toml`, `crates/montjoie-deps/src/config.rs`, `crates/montjoie-deps/src/runner.rs`, `crates/montjoie-deps/src/setup.rs` and `tree.rs` (callers of `run`), `crates/montjoie-deps/src/lib.rs`, `crates/montjoie-deps/Cargo.toml` (`regex`)
- Test: `crates/montjoie-deps/tests/runner.rs`; fixture `crates/montjoie-deps/tests/data/fatal-error-output.txt` (already in the repository: the indexer's real error output on Django 5.1, with `{export}` where the export's directory was)

**Interfaces:**
- Produces, in `config.rs`: `DepsConfig::failure: Option<FailurePattern>`; `pub struct FailurePattern` holding the compiled expression, with `pub fn find(&self, error_output: &str) -> Option<Named>`: the **last** match, its group `path` and its group `why` (empty when the expression has none or it did not take part), `why` trimmed and cut to `MAX_REASON` characters. Loading a `deps.toml` whose expression does not compile or has no group `path` is the config error other bad keys are. `DepsConfig` must stay `PartialEq`: two patterns are equal when their texts are.
- Produces, in `runner.rs`: `pub struct Named { pub path: String, pub why: String }`; `pub struct RunFailure { pub why: Unavailable, pub named: Option<Named>, pub tail: Vec<u8>, pub signalled: bool }`; `pub fn run(...) -> Result<Vec<u8>, RunFailure>` with today's arguments. `tail` is the last `ERROR_TAIL` bytes of the error output (empty when there was none); `signalled` is true when the child was ended by a signal other than the runner's own kill for the budget; `named` is `config.failure`'s find over `tail` read as UTF-8 lossily, only for a run that ended with a failure status.
- `last_line` returns the last line that holds a letter or a digit (so never `}`), cleaned and cut as today.

The `deps.toml` addition, after the `[[write]]` table and before `[modules]`:

```toml
# How the indexer says which file it could not analyse, in its error output: a regular
# expression with a group `path`, the file, and a group `why`, one line of reason. The
# last match in the output is the one used. The engine leaves that file out of the
# export and runs the indexer again (indexer-failures design, 6.1).
[failure]
file = "currentFilepath: '(?<path>[^'\\n]+)',\\s+error: (?<why>[^\\n]+)"
```

- [ ] **Step 1: Write the failing tests** in `tests/runner.rs`:
  - `the_real_fatal_error_names_its_file`: `config_of(python).failure` finds, in the fixture with `{export}` replaced by `/x/export-ab`, path `/x/export-ab/tests/model_enums/tests.py` and why `Error: Debug Failure. False expression.`
  - `the_last_match_is_the_one_used`: two matches in one text, the second returned.
  - `a_pattern_without_a_path_group_is_refused` and `a_pattern_that_does_not_compile_is_refused`: `DepsConfig::parse` (the function the other config tests call) fails on each.
  - `a_failed_run_carries_what_it_named_and_its_tail`: a script that prints the fixture to stderr and exits 1: `named` as above, `tail` equals the fixture's bytes, `signalled` false, `why` is `Failed` with a reason that is not `}` and holds a letter.
  - `a_run_ended_by_a_signal_says_so`: a script that runs `kill -9 $$`: `signalled` true.
  - `only_the_end_of_a_long_error_output_is_read`: a script that prints 3 MiB of filler and then the two lines of the pattern: `named` is found and `tail.len()` is `64 * 1024`.
  - `a_run_over_its_budget_is_not_signalled`: `why` is `OverBudget`, `signalled` false, `named` none.
- [ ] **Step 2: Run them; they fail** (`cargo test -p montjoie-deps --test runner`).
- [ ] **Step 3: Implement.** Callers of `run` in `setup.rs` and `tree.rs` take `.why` of a failure for now and behave as today.
- [ ] **Step 4: Run the task's checks** (Global Constraints). The existing test that pins `scip-python failed: }`-like last lines, if any, is updated to the new rule.
- [ ] **Step 5: Commit** (`deps: the runner reports the file a failed run named`).

### Task 2: The dependency file holds failures

**Files:**
- Modify: `crates/montjoie-store/src/deps.rs`, `sqlite_deps.rs`, every other `impl DepsStore` in the workspace (search for it), `docs/store.md`
- Test: the store crate's dependency-file tests

**Interfaces:**
- `DEPS_SCHEMA_VERSION` is 2.
- `DepsStore` gains:
  - `fn failure(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError>`
  - `fn put_failure(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError>`: the last one written for a key is kept.
  - `fn forget_failures(&mut self, tree: &Oid, language: &str) -> Result<u64, StoreError>`: removes every failure of that tree and language, whatever the rest of its key; returns how many.
- A second table `failures` with the columns and primary key of `positions`. `put_positions` for a key also removes that key's failure, in one transaction.

- [ ] **Step 1: Failing tests:** a failure round-trips; a second `put_failure` replaces the first; `forget_failures` removes the failures of every key of the tree and language and leaves another tree's and another language's; `put_positions` removes the key's failure; a file of version 1 is deleted and made again on `open` (the existing test of that rule, at the new number).
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`store: the dependency file remembers failed runs`).

### Task 3: Running again without the file, and remembering

**Files:**
- Modify: `crates/montjoie-deps/src/tree.rs`, `runner.rs` (`Unavailable`), `lib.rs`
- Test: `crates/montjoie-deps/tests/tree.rs`

**Interfaces:**
- Consumes: Task 1's `run`, `RunFailure`, `Named`; Task 2's store methods.
- Produces:
  - `pub const MAX_NOT_COVERED: usize = 5;`
  - `pub struct NotCovered { pub path: String, pub why: String }`
  - `TreeDeps::not_covered: Vec<NotCovered>`: of the stored list, those whose path is among `TreeDeps::files`, in the stored order. `TreeDeps::empty` has none.
  - `Ask::on_again: &'a dyn Fn(&str)`, called with the path just before each further run of 6.1.
  - `Unavailable::CannotAnalyse { indexer: String, files: Vec<String>, outside: bool }`: `outside` false, the indexer named a sixth file, `files` being all six in the order named, reason `{indexer} could not analyse more than 5 files (a.py, b.py, …)`; `outside` true, it named what is not a file of the export, `files` holding that one name as written and cleaned, reason `{indexer} could not analyse {name}, which is not a file of the export`.
  - `Unavailable::Remembered { indexer: String, detail: String, over_budget: Option<u64> }`: reason `{indexer} failed when it last ran on this tree: {detail}` or, with `over_budget: Some(s)`, `{indexer} took longer than {s} s when it last ran on this tree (--indexer-budget)`. `detail` is the remembered failure's reason without its leading `{indexer} failed: ` or `{indexer} `, with `it ` put before `could not analyse`. `status()` is `unavailable` for both new variants.

**What `deps_at` does now**, where today it runs once (the lock, the export limits, the written files and the removal of both directories are unchanged):

1. Stored for the key: use it, as today. The stored bytes are now an envelope the builder defines in `tree.rs`: the files not covered, then `Positions::encode`'s bytes, behind a version byte. An entry that does not decode is today's `CorruptDeps` error.
2. Else, when not asked to run: `NotStored`, as today, whatever is remembered.
3. Else, a failure remembered for the key: `Remembered`, without running; except a remembered run over budget when `ask.budget` is larger than the budget remembered, which is run again. The same look is made again once the lock is held.
4. Else run. A run that fails with `named`, after the absolute export directory and one `/` are taken off its front when it starts with them, must be exactly the path of a file this run exported (not a written file, not one already left out); then, if five are already left out, `CannotAnalyse { outside: false }`; else the file is left out, `ask.on_again(path)` is called, and the indexer runs again on an export without it. A name that is not such a file is `CannotAnalyse { outside: true }`.
5. Every failing run's `tail`, when not empty, is written as `errors-<tree hex>.txt` in `dir`, replacing the last.
6. A success stores the envelope. A failure is remembered (`put_failure`) when it is `Failed`, `OverBudget` or `CannotAnalyse` and the run was not `signalled`; `Local`, `Store` and a signalled run are not. What is remembered holds the kind, the reason, the budget of the call and the files, in an encoding the builder defines.

- [ ] **Step 1: Failing tests** in `tests/tree.rs`, with shell stand-ins made like the file's `script`/`copier` helpers. `fails_on(name)` is a stand-in that, while a file `name` is in its working directory, prints `currentFilepath: '$PWD/name',` and `  error: Error: boom` to stderr and exits 1, and otherwise copies its index:
  - `a_file_the_indexer_names_is_left_out_and_the_run_repeated`: two runs; `not_covered == [NotCovered { path: "bad.py", why: "Error: boom" }]`; `on_again` called once with `bad.py`; the edges between the other files are those of the index; a second call runs nothing and gives the same `TreeDeps`.
  - `the_second_export_does_not_hold_the_file` (with a `seen_by_the_indexer`-style stand-in).
  - `six_named_files_are_a_failure_that_is_remembered`: `CannotAnalyse { outside: false }` listing six; six runs; the next call is `Remembered` with no run.
  - `a_name_outside_the_export_is_a_failure`, table-driven over: `/etc/passwd`, `../x.py`, the written configuration file's name, a name with a quote, the file already left out (a stand-in that names the same file twice): each `CannotAnalyse { outside: true }`, one run more at most, no panic.
  - `a_plain_failure_is_remembered_and_not_run_again`; `a_signalled_run_is_not_remembered`; `a_local_failure_is_not_remembered` (the existing lock test, extended).
  - `a_remembered_run_over_budget_runs_again_only_with_a_larger_budget`.
  - `two_processes_on_one_failing_tree_run_the_indexer_once` (beside the existing two-process test).
  - `the_error_output_is_kept_beside_the_dependency_file`: `errors-<tree>.txt` holds the stand-in's stderr, after a failure and after a run that left a file out.
  - `not_asked_to_run_says_not_stored_whatever_is_remembered`.
  - `a_named_file_the_engine_does_not_read_is_left_out_and_not_listed`: the named file is over the size limit (as the existing over-the-limit test makes one): two runs, `not_covered` empty.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: The task's checks.** Existing tests that pin `a_failed_run_stores_nothing` now expect the failure remembered and still no positions.
- [ ] **Step 5: Commit** (`deps: leave out a file the indexer cannot analyse, and remember a failed run`).

### Task 4: Files left out by request

**Files:**
- Modify: `crates/montjoie-deps/src/tree.rs`
- Test: `crates/montjoie-deps/tests/tree.rs`

**Interfaces:**
- `Ask::leave_out: &'a [(String, String)]`: paths a caller asks to have left out, each with the why to record.
- `pub fn key_config_without(config: [u8; 32], left_out: &[String]) -> [u8; 32]`: `config` itself when `left_out` is empty; else a hash of `config` and the paths, sorted and without duplicates, each length-prefixed, under a domain tag of its own.
- **Left out by request**, for one call: the files of the tree that the export globs match and that `options.ignore` matches or `ask.leave_out` names. They are not exported, and the key's `config` is `key_config_without(key_config(..), those paths)`.
- Files of `ask.leave_out` that are left out are recorded in the stored entry as not covered, with their why, before the files of 6.1. Ignored files are not recorded: the engine does not read them.
- `MAX_NOT_COVERED` counts only the files of 6.1.

- [ ] **Step 1: Failing tests:**
  - `an_ignored_file_is_not_exported`: with an ignore set matching `vendor/`, the stand-in does not see `vendor/x.py`.
  - `the_key_is_today_s_when_nothing_is_left_out`: `key_config_without(c, &[]) == c`; and a call with an ignore set that matches no exported file reuses the entry of a call without one (no second run).
  - `changing_what_is_ignored_runs_again_and_keeps_both`: two ignore sets, two runs; each asked again, no run.
  - `a_file_asked_to_be_left_out_is_not_covered_with_its_why`, and is not exported.
  - `left_out_by_request_does_not_count_towards_five`: five files asked and five named, a success with ten not covered.
  - Update `an_ignored_target_is_text_and_costs_no_run` to what 6.7 now says: ignoring a file that is exported is another key and one more run.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`deps: files left out by request are kept from the indexer and join the key`).

### Task 5: The commands say what is not covered

**Files:**
- Modify: `crates/montjoie-cli/src/deps.rs`, `show.rs`, `index.rs`, `main.rs`, `render.rs`, `doctor.rs` if it matches on `Unavailable`; `crates/montjoie-testkit` (stand-ins); `docs/json.md`, `README.md` where they list these commands
- Test: `crates/montjoie-cli/tests/deps.rs`, `cli.rs`, `common/mod.rs`

**Interfaces:**
- Consumes: `TreeDeps::not_covered`, `Ask::on_again`, `Ask::leave_out` (empty here), the new `Unavailable` variants, `DepsStore::forget_failures`.
- Produces, in `deps.rs`: `pub fn note(revision: &str, deps: &TreeDeps) -> Option<String>`, the line of 6.3 with its newline, none when nothing is not covered; `language_half` gains a parameter for `leave_out` and for the line `on_run` prints (Task 6 uses both).
- `montjoie_testkit`: a stand-in, beside `fake_indexer`, that fails naming each file listed in the tree's `.fake-fails.pyi` (one path a line) that is still present, in order, and otherwise behaves as the fake indexer; and one that always fails with a given last line.

**Exact texts** (`{paths}` joined by `, `; `{n}` the count):

- The note: `Not covered by the dependency half at {revision as written}: {paths}. What their definitions use is not known, and uses of them may be missing.` It is the first line of stdout of `show` and of `index --deps`' report for that revision, in text output only, whenever the half shown has files not covered.
- The `Dependencies:` line: `; 1 file not covered` or `; {n} files not covered` before its full stop.
- JSON: `files_not_covered`, a list of `{"path", "why"}`, in every `ok` entry of a language, empty when none; in `show --json`, `covered`, a boolean, on the definition whenever the half is shown.
- `show`, a definition in a file not covered: `uses      incomplete: the file is not covered by the dependency half` and the same for `used by`, each followed by the entries found, aligned as today; with none found, the line stands alone (no `-`).
- stderr, before each further run: `{indexer} could not analyse {path}; running it again without that file…`
- stderr of `index --deps`, after a run that failed or left a file out: `The indexer's error output is in errors-{tree hex}.txt beside the dependency file.`
- Advice (second line of a failure):
  - `CannotAnalyse`: `Add them to .montjoie/ignore, or {the way to go without}.` (`Add it to` for one file).
  - `Remembered` with `over_budget`: `Raise --indexer-budget, or {…}.`
  - `Remembered` otherwise: ``Run `montjoie index --deps --retry {revision as written}` to run it again, or {…}.``
- `index --deps --retry`: before asking, `forget_failures` for the tree of each revision named and each language with an indexer. `--retry` without `--deps` is a usage error (exit 2, by `clap`'s `requires`).

- [ ] **Step 1: Failing tests** (stand-ins through `History`):
  - `show`, text and JSON, for a definition in the file not covered and for one elsewhere; the note first; `covered`.
  - `index --deps`, text and JSON: the note, the line's ending, `files_not_covered`; stderr's two lines; a second call prints the same stdout and runs nothing.
  - A tree covered whole: every output of the existing tests is unchanged but for `files_not_covered: []` and `covered: true` (update the shared expectations in `common/mod.rs` once).
  - Each new advice line, in `each_reason_has_its_advice`.
  - `a_remembered_failure_fails_at_once_and_retry_runs_again`: always-failing stand-in; second `show --deps` runs nothing and prints the remembered message; `index --deps --retry REV` runs it once more; `index --retry` exits 2.
  - `show` without `--deps` on a tree with a remembered failure: today's output.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement,** and bring `docs/json.md` and `README.md` up to date.
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`cli: say which files the dependency half does not cover; --retry`).

### Task 6: `diff` leaves the same files out at both revisions

**Files:**
- Modify: `crates/montjoie-cli/src/diff.rs`, `deps.rs`, `render.rs`; `docs/json.md`
- Test: `crates/montjoie-cli/tests/deps.rs`

**Interfaces:**
- Consumes: Task 5's `note`, `language_half` with `leave_out`; `TreeDeps::not_covered`, `TreeDeps::files`.

**What `ends` does now**, per language, after both halves are had as today:

1. A file is uneven when one half lists it as not covered and the other half's `files` holds its path without listing it.
2. While any is uneven: each revision that covers uneven files is asked again with `leave_out` = the files it was last asked to leave out plus those uneven files, each with the why `left out to match the other revision`. Each revision is asked again at most twice.
3. Before the indexer runs for such an ask, stderr gets: `running {indexer} on {12 hex of the commit} again without {paths}, which is not covered at {the other revision as written}…`
4. If a file is still uneven after that, or such an ask fails with anything but `Local` or `Store`: the command fails with the first line `montjoie: the dependency half cannot be had for {language} at {a} and {b}: the two revisions cannot be brought to leave out the same files ({paths not covered at either, sorted}).` and the advice `Add them to .montjoie/ignore, or pass --no-deps to compare without it.`

**Outputs:** the note, one line for each revision that has files not covered, `from`'s first, where the `--no-deps` line would come. The language's JSON entry describes `to` as today: `files_not_covered` is `to`'s, and it gains `files_not_covered_from`. The `Dependencies:` line's count is `to`'s.

- [ ] **Step 1: Failing tests:**
  - `a_file_not_covered_at_both_revisions`: the note twice; no entry under `Changed through a dependency` that the same history with an always-covering stand-in and the file's uses removed would not have.
  - `an_uneven_file_is_left_out_at_both`: stand-in A fails on `bad.py` at the second revision only; stand-in B fails on it at both. The two `diff` outputs are equal in text; in JSON equal but for the why of `bad.py` in `files_not_covered_from`. One more run than without evening; a second `diff` runs nothing.
  - `a_file_at_one_revision_only_is_not_uneven`: no further run.
  - `an_ask_that_names_a_new_file_evens_again`, within two asks a revision.
  - `revisions_that_never_come_even_fail`: the message and advice of step 4, exit 1, empty stdout.
  - `--no-deps` is unchanged.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement,** and document the JSON field.
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`diff: leave the same files out at both revisions`).

---

## After the tasks

Done by the controller, not by a builder:

1. The whole-branch review, on the most capable model.
2. The code is frozen and tagged. Then, once, with the real indexer from the copy `setup` installed in `spikes/2026-12-setup/home/`, the four bars of the design's section 8, on Django 5.1, httpx and the 582-file Django project, each from an empty store under `target/`.
3. `docs/plans/2026-12-03-indexer-failures-outcome.md` and an entry in `docs/decisions.md`.
