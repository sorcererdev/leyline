# The dependency half fails loudly, and `montjoie setup`. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A command that needs the dependency half and cannot have it fails and says what to do; `montjoie setup`, run once, installs the pinned indexer where the engine then finds it.

**Architecture:** The language data gains a setup recipe (a small TOML file and the two npm files it names), carried in the binary and kept out of `deps.toml`, whose bytes key the cached indexes. `montjoie-deps` finds the indexer by the variable, then the copy `setup` installed in the user's folder, then `PATH`, and tells the three apart; it also holds `setup` itself, which installs into a new folder, proves the copy by its version and a trial index, and renames it into place. The command line turns an unavailable half that was asked for into a failure with advice, and adds the `setup` command and what `doctor` says about all this.

**Tech Stack:** Rust stable, the existing workspace, no new crate. `npm` is run by `setup` at the user's request and by nothing else; no test runs it.

**Spec:** `docs/design/2026-12-03-setup-and-fail-loudly.md` ("the design").

## Global Constraints

- **Frozen:** no change to `crates/montjoie-history/src/params.rs`, to anything under `crates/montjoie-history/src/matching/`, to `EVENTS_VERSION`, to `languages/*/language.toml`, `tags.scm`, `deps.toml`, `likeness.toml` or `tests.toml`. `pinned_hashes.rs` passes untouched. `Language::data_fingerprint`, every store key and both store schemas stay as they are: no cached index is invalidated by this change.
- **Nothing but `setup` installs or reaches the network.** `find`, `diff`, `index`, `show`, `doctor` never start an installer.
- **No test runs `npm`, `npx` or any installer that fetches.** Tests use stand-in programs they write themselves. **Builders never run `npm`, `npx`, `pip` or any install on this machine.** The one real install is Task 5, by the controller, inside the spikes folder.
- **No test depends on the machine it runs on.** Every run of the binary in a test has `MONTJOIE_HOME` set to a folder of the test's own, so a copy the developer installed is never found.
- **No language name in the core.** `scripts/check-language-neutral.sh` passes: no file under `crates/*/src` except `crates/montjoie-lang/src/registry.rs` contains `python` or `haskell`. The recipe is data.
- **What the dependency half computes does not change.** A run that has the half prints what it printed before, byte for byte.
- **Unix only** for `setup`, as for running an indexer.
- **No personal names** in any committed file, and nothing of any project but httpx and Olifant.
- **Checks before every commit:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-language-neutral.sh`.
- **Commits** end with the trailer your session specifies.

## Review Focus

1. **A `setup` that is killed, or two at once.** A folder left by a killed run is never looked in and does not stop the next run; two runs at the same time both end with one whole copy under the final name. (Task 2)
2. **Odd homes.** `MONTJOIE_HOME` relative, with spaces, or not UTF-8; `HOME` unset with no `MONTJOIE_HOME`. Finding the indexer skips the setup copy without failing; `setup` fails with one sentence. (Tasks 1, 2)
3. **A half that is partly had.** One end of a `diff` cached and the other not obtainable; a repository with a language that has no indexer beside one that has; a repository with no file of any language that has an indexer (never a failure, whatever is installed). (Task 3)
4. **An installer that misbehaves.** It prints megabytes, waits on standard input, or never ends: standard input is closed, it is stopped after its budget, the reason is one line. (Task 2)
5. **An installed copy that was damaged afterwards** (its program deleted or made unexecutable). It is as if not installed: found by nothing, and `setup` installs again. (Tasks 1, 2)

## File Structure

| File | Responsibility |
|---|---|
| `languages/python/setup.toml`, `languages/python/setup/package.json`, `package-lock.json` (new) | The recipe and the two files it writes |
| `crates/montjoie-lang/src/registry.rs` | Carries a language's recipe text and its files |
| `crates/montjoie-deps/src/home.rs` (new) | The user's folder, and where a language's copy lives in it |
| `crates/montjoie-deps/src/runner.rs`, `config.rs` | The order of finding; which way a copy was found; the reasons and their advice; the recipe as read |
| `crates/montjoie-deps/src/setup.rs` (new) | Installing, proving, renaming into place |
| `crates/montjoie-cli/src/deps.rs`, `diff.rs`, `index.rs`, `show.rs` | The failure when the half is needed; the top line of `--no-deps` |
| `crates/montjoie-cli/src/setup.rs` (new), `main.rs`, `doctor.rs`, `render.rs` | The `setup` command; what `doctor` says |
| `crates/montjoie-cli/tests/common/mod.rs`, `deps.rs`, `history.rs`, `rules.rs`, `properties.rs`, `cli.rs` | The harness and the tests the change touches |
| `README.md`, `docs/json.md` | The commands as they now are |

---

### Task 1: The recipe, the user's folder, and how the indexer is found

**Files:**
- Create: `languages/python/setup.toml`, `languages/python/setup/package.json`, `languages/python/setup/package-lock.json`, `crates/montjoie-deps/src/home.rs`
- Modify: `crates/montjoie-lang/src/registry.rs`, `crates/montjoie-deps/src/config.rs`, `runner.rs`, `lib.rs`, `crates/montjoie-deps/tests/runner.rs`, and every caller of `find_in`

**Interfaces:**
- Produces:

```rust
// languages/<name>/setup.toml
// version = "0.6.8"
// installer = "npm"
// installer_env = "MONTJOIE_NPM"
// args = ["ci", "--ignore-scripts", "--no-audit", "--no-fund"]
// files = ["package.json", "package-lock.json"]     # beside it, under setup/
// program = "node_modules/.bin/scip-python"
// sample = { path = "sample.py", text = "x = 1\n" }  # the tree of the trial index

impl Language {                       // montjoie-lang
    pub fn setup_toml(&self) -> Option<&'static str>;
    pub fn setup_file(&self, name: &str) -> Option<&'static str>;
}

pub struct SetupConfig {              // montjoie-deps, read from setup.toml, unknown keys refused
    pub version: String, pub installer: String, pub installer_env: String,
    pub args: Vec<String>, pub files: Vec<String>, pub program: String,
    pub sample: Sample,               // Sample { path: String, text: String }
}
pub fn setup_of(language: &Language) -> Option<&'static SetupConfig>;

/// The user's folder: `MONTJOIE_HOME` when set and not empty (made absolute); else the
/// platform's place for a user's caches with `montjoie` under it; None when neither
/// can be told.
pub fn home(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>;
/// `<home>/indexers/<language>/<indexer>-<version>`.
pub fn copy_dir(home: &Path, language: &str, indexer: &str, version: &str) -> PathBuf;

pub enum FoundBy { Variable, Setup, Path }
pub struct Found { pub program: PathBuf, pub version: String, pub helpers: Vec<(String, PathBuf)>, pub by: FoundBy }

/// The variable, then `setup_program` (the program of the copy `setup` installed, when
/// the language has a recipe and a home can be told), then `PATH`.
pub fn find_in(config: &DepsConfig, setup_program: Option<&Path>,
               env: &dyn Fn(&str) -> Option<OsString>, path: Option<&OsStr>) -> Result<Found, Unavailable>;

pub enum Unavailable {                // two changes
    /// The variable is set and what it names cannot be run.
    Unusable { program: String, program_env: String },
    /// Not by the variable (unset), not installed by `setup`, not on `PATH`. `helper`:
    /// it is a helper, not the indexer. `recipe`: `setup` could install it.
    NotFound { program: String, program_env: String, helper: bool, recipe: bool },
    // the rest as they are
}
```

`package.json` names `@sourcegraph/scip-python` at exactly `0.6.8`. `package-lock.json` is the lockfile of `spikes/2026-12-setup/try/` with its root entry's dependency written `0.6.8` to match; nothing else in it changes, and it is not regenerated. Neither new file enters `data_fingerprint`. The reasons read: `Unusable` → `{program_env} names a file that cannot be run`; `NotFound` with `recipe` → `{program} is not installed`; otherwise (a helper, or an indexer with no recipe) → `{program} was not found`.

- [ ] **Step 1: Write the failing tests** in `crates/montjoie-deps/tests/runner.rs` (stand-in programs are shell scripts the test writes, as the file already does):
  - `the_variable_comes_first`: the variable, a setup copy and `PATH` all hold a runnable program → `by == Variable`, the variable's path.
  - `the_setup_copy_comes_before_path`: variable unset → `by == Setup`.
  - `path_is_last`: no variable, no setup copy → `by == Path`.
  - `an_unusable_variable_is_its_own_reason`: the variable names a missing file while a setup copy and `PATH` both have one → `Err(Unusable)`, nothing else tried.
  - `not_installed_anywhere`: → `Err(NotFound { helper: false, recipe: true, .. })`, reason `scip-python is not installed`; for a config with no recipe, `recipe: false` and `… was not found`.
  - `a_missing_helper_says_which`: → `NotFound { helper: true, .. }`, reason `node was not found`.
  - `a_damaged_setup_copy_is_skipped`: the copy's program exists and is not executable → falls through to `PATH`.
  - `home_from_the_variable`: absolute as given; a relative value made absolute; an empty value ignored.
  - `home_without_the_variable`: `XDG_CACHE_HOME` then `HOME/.cache` on Linux, `HOME/Library/Caches` on macOS (each under `cfg`); `None` with neither.
  - `copy_dir_is_under_indexers`: `…/indexers/python/scip-python-0.6.8`.
  - `the_recipe_parses`: the registered recipe has the values above, its two files are carried and non-empty, an unknown key is refused; `package.json` holds `"0.6.8"` and no `^`.
- [ ] **Step 2: Run them to see them fail.** `cargo test -p montjoie-deps --test runner`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Callers of `find`/`find_in` and matches on `NotFound` are updated to compile and behave as before; their wording changes only as stated above.
- [ ] **Step 4: Run the tests and the checks.** Expected: PASS. Tests elsewhere that quote the old "was not found; set … or put it on PATH" sentence are updated to the new reason in this task only where they would otherwise fail; each is listed in the report.
- [ ] **Step 5: Commit.**

---

### Task 2: `setup` in the library

**Files:**
- Create: `crates/montjoie-deps/src/setup.rs`, `crates/montjoie-deps/tests/setup.rs`
- Modify: `crates/montjoie-deps/src/lib.rs`

**Interfaces:**
- Consumes: `SetupConfig`, `copy_dir`, `find_in`, `run` (the isolated run of an indexer on a tree), `DepsConfig`.
- Produces:

```rust
pub enum SetupDone { AlreadyInstalled, Installed }
pub enum SetupError {
    /// A helper or the installer is missing: its name and the variable that can name it.
    Missing { program: String, program_env: String },
    /// The installer ran and failed, or ran past its budget: one line.
    Installer { reason: String },
    /// The copy is not the pinned version, or did not index the sample: one line.
    NotProved { reason: String },
    /// A folder or file could not be made, written or renamed: one line.
    Local { reason: String },
    /// Not a system an indexer can run on.
    Unsupported,
}
/// Installs `language`'s indexer under `home` and proves it (design 6.2). `say` gets
/// each line for the user, before the step it describes.
pub fn setup(language: &'static Language, config: &DepsConfig, recipe: &SetupConfig,
             home: &Path, env: &dyn Fn(&str) -> Option<OsString>, path: Option<&OsStr>,
             say: &dyn Fn(&str)) -> Result<SetupDone, SetupError>;
/// Whether a whole copy is under its final name: its program is there and runnable.
pub fn installed(home: &Path, language: &Language, config: &DepsConfig, recipe: &SetupConfig) -> bool;
```

The steps are those of design 6.2, in its order. The new folder is made beside the final one, with a name no other run uses; the installer runs in it with the user's environment, standard input closed, and a budget of ten minutes; proving a copy is `find_in` with only that copy to find, its version equal to `recipe.version`, then `run` on a tree holding the sample, requiring an index that is not empty; the rename is the last step. If the final name exists and is proved, the result is `AlreadyInstalled` and nothing is fetched; if it exists and is not proved, it is replaced. On any error the new folder is removed.

- [ ] **Step 1: Write the failing tests** in `tests/setup.rs`, with a stand-in installer (a script named by `installer_env`) that writes a stand-in indexer at the recipe's `program`:
  - `it_installs_and_proves`: `Installed`; the final folder holds the recipe's files and the program; `installed` is true; no other folder is left beside it.
  - `the_second_run_fetches_nothing`: `AlreadyInstalled`, and the installer's own counter file shows one run.
  - `a_failing_installer_leaves_nothing`: `Installer`, its last line as the reason, no folder at all.
  - `a_wrong_version_leaves_nothing`: the stand-in indexer says `0.6.7` → `NotProved`.
  - `a_copy_that_cannot_index_is_not_proved`: the stand-in indexer answers `--version` and writes no index → `NotProved`.
  - `a_missing_helper_stops_before_the_installer`: `Missing`, and the installer did not run.
  - `a_missing_installer`: `Missing` naming the installer and `installer_env`.
  - `a_leftover_folder_is_ignored`: a folder with the look of a killed run beside the final name → `Installed`, the leftover untouched or removed, never looked in.
  - `a_damaged_copy_is_replaced`: the final folder exists without its program → `Installed`.
  - `two_at_once_leave_one_whole_copy`: two threads call `setup` with one home → both `Ok`, `installed` true, one final folder.
  - `an_installer_that_waits_on_input_ends`: a stand-in that reads standard input returns at once (it is closed) and fails cleanly.
  - `say_tells_before_it_fetches`: the lines include the indexer and version, the installer, and the folder, and come before the installer runs.
- [ ] **Step 2: Run them to see them fail.** `cargo test -p montjoie-deps --test setup`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `setup.rs`.
- [ ] **Step 4: Run the tests and the checks.** Expected: PASS.
- [ ] **Step 5: Commit.**

---

### Task 3: The commands fail when the half is needed

**Files:**
- Modify: `crates/montjoie-cli/src/deps.rs`, `diff.rs`, `index.rs`, `show.rs`, `main.rs`, `crates/montjoie-cli/tests/common/mod.rs`, `deps.rs`, `history.rs`, `rules.rs`, `properties.rs`, `cli.rs`, `README.md`, `docs/json.md`

**Interfaces:**
- Consumes: `Unavailable` and its reasons (Task 1).
- Produces: design 6.1. The half is needed by `diff` without `--no-deps`, by `index --deps` and by `show --deps`, for every language with an indexer that has a file at a revision read. When it is needed and one cannot be had, standard output is empty, the exit status is 1, and standard error is exactly:

```
montjoie: the dependency half cannot be had for {language} at {revision as written}: {reason}.
{advice}
```

`{advice}` is one line: what would supply the half, when something would, then the way to go without, which is `pass --no-deps to compare without it` for `diff` and `leave out --deps` for `show` and `index`:

| Reason | What would supply it |
|---|---|
| the indexer is not installed (a language with a recipe) | ``Run `montjoie setup`, or …`` |
| the variable names something unusable | `Correct or unset {program_env}, or …` |
| a helper was not found | `Install {program} or set {program_env}, or …` |
| the indexer ran past its budget | `Raise --indexer-budget, or …` |
| any other | (nothing: the line begins with the way to go without, capitalised) |

Not this failure, and unchanged: a language with no indexer; `show` without `--deps`; `show --deps` for a definition that the half, once had, does not hold (today's "not in the dependency half of its commit", which must no longer share a variant with failures of the half). `diff --no-deps` in text begins with the line `Without the dependency half (--no-deps): changes through a dependency are not looked for.` and is otherwise as today; its JSON is as today.

The harness: `run_in_env` and its siblings set `MONTJOIE_HOME` to an empty folder of the test's own on every run, besides `MONTJOIE_SCIP_PYTHON` as now. A new helper runs the binary with the variable removed, an empty home and a `PATH` that holds no indexer, for the "not installed" cases.

- [ ] **Step 1: Write the failing tests** in `crates/montjoie-cli/tests/deps.rs`:
  - `diff_without_the_indexer_fails_and_says_setup`: exit 1, empty standard output in text and with `--json`, standard error exactly the two lines for "not installed".
  - `diff_with_an_unusable_variable_says_so`; `diff_without_node_says_to_install_it`; `diff_with_a_failing_indexer_fails`; `diff_over_the_indexer_budget_says_which_option`; `diff_with_a_foreign_dependency_file_fails` (each: exit 1, empty standard output, the two lines).
  - `diff_fails_when_one_end_cannot_be_had`: the first end cached by an earlier run, the indexer then removed.
  - `diff_no_deps_begins_by_saying_so`: exit 0, the first line, the rest as before; JSON unchanged.
  - `a_repository_with_no_indexed_language_never_fails`: only files of a language with no indexer, no indexer installed → `diff` exits 0 as today.
  - `index_deps_without_the_indexer_fails`, and the history it indexed is there on the next run; `show_deps_without_the_indexer_fails`, with `leave out --deps` in its advice.
  - `show_without_deps_still_succeeds` (as `show_without_deps_and_without_the_indexer_says_so` today); `show_deps_for_a_definition_outside_the_half_succeeds`.
- [ ] **Step 2: Run them to see them fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Bring the existing tests along.** A test that ran `diff` for what it says without the dependency half now passes `--no-deps`; its expected text gains the first line and its last line and JSON say `skipped` where they said the indexer was not found. No other expectation of such a test changes. The tests that were about a half that could not be had (`a_missing_indexer_says_how_to_get_it`, `a_failing_indexer_gives_the_syntactic_answer_and_the_reason`, `an_indexer_over_budget`, the foreign and corrupt dependency file tests, `index_deps_says_why_a_half_is_missing`) are replaced by Step 1's. `common::no_indexer` and `empty_diff` follow. The report lists every test touched, in three groups: `--no-deps` added, replaced, unchanged by design.
- [ ] **Step 5: The documents.** `README.md` and `docs/json.md`: what each command does when the half cannot be had, the first line of `--no-deps`, and every example block that tests check against real output.
- [ ] **Step 6: Run the checks. Commit.**

---

### Task 4: The `setup` command, and `doctor`

**Files:**
- Create: `crates/montjoie-cli/src/setup.rs`
- Modify: `crates/montjoie-cli/src/main.rs`, `doctor.rs`, `render.rs`, `crates/montjoie-cli/tests/deps.rs`, `cli.rs`, `README.md`, `docs/json.md`

**Interfaces:**
- Consumes: `setup`, `installed`, `home`, `copy_dir`, `setup_of`, `Found::by` (Tasks 1, 2).
- Produces: `montjoie setup`, which needs no repository and takes no argument but the global ones. For each language with a recipe, in name order, it prints what `say` gives and then one of `{indexer} {version}: installed in {folder}` or `{indexer} {version}: already installed in {folder}`; a language without a recipe is not mentioned. With no home to be told it fails with one sentence naming `MONTJOIE_HOME`. Any `SetupError` is exit 1 with `montjoie: {indexer} could not be installed: {reason}.` and, for `Missing`, a second line `Install {program} or set {program_env}.` Exit 0 when every recipe ended installed.

`doctor`, for each language with an indexer, says in text: where the indexer was found and by which way (`by MONTJOIE_SCIP_PYTHON`, `installed by setup`, `on PATH`), its version, `(setup installs {pinned})` when the version is not the pinned one, whether `setup`'s copy is installed and its folder, and each helper found or not. In `--json` each language gains `found_by` (`"variable"`, `"setup"`, `"path"` or null), `pinned` (the recipe's version or null), `setup` (`{ "folder": "...", "installed": true|false }` or null) and `helpers` (`[{ "program": "node", "found": "/path" | null }]`). `doctor` still creates nothing.

- [ ] **Step 1: Write the failing tests** (`deps.rs` for `doctor`, `cli.rs` for `setup`), with the stand-in installer and indexer of Task 2:
  - `setup_runs_outside_a_repository`; `setup_installs_and_says_where`; `setup_twice_says_already_installed`.
  - `after_setup_diff_finds_the_copy`: with the variable removed, `diff` runs the stand-in indexer from the home and exits 0.
  - `setup_without_node_says_what_to_install`: exit 1, the two lines, nothing left in the home.
  - `setup_with_no_home_says_so`.
  - `doctor_says_which_way_the_indexer_was_found` (the three ways); `doctor_notes_a_version_that_is_not_the_pinned_one`; `doctor_reports_the_setup_copy_and_the_helpers`; `doctor_json_matches_the_contract`; `doctor_creates_no_file` (kept).
  - `only_setup_starts_the_installer`: with a stand-in installer that records each run, `diff`, `index --deps`, `show --deps` and `doctor` without an indexer leave the record empty.
- [ ] **Step 2: Run them to see them fail.**
- [ ] **Step 3: Implement,** and write the `setup` and `doctor` sections of `README.md` and `docs/json.md` (the README says, before anything else about the dependency half, that it needs Node.js and one run of `montjoie setup`).
- [ ] **Step 4: Run the tests and the checks. Commit.**

---

### Task 5: The real run, and the record (run by the controller)

After the whole-branch review and its one fix wave.

- [ ] **Step 1: One real install**, with `MONTJOIE_HOME` under `spikes/2026-12-setup/home/` (ignored by git): `montjoie setup`; its output and the time kept.
- [ ] **Step 2: The same bytes.** With the variable unset, `montjoie diff 0.27.0 0.28.1` on httpx from a fresh store under `target/` gives the bytes the measured copy gives; `doctor` says `installed by setup`.
- [ ] **Step 3: No indexer anywhere**, by hand on httpx: `diff`, `index --deps` and `show --deps` exit 1 with the lines of design 6.1 and an empty standard output; `diff --no-deps` exits 0 and begins with its line.
- [ ] **Step 4: The record.** A short outcome, `docs/plans/2026-12-03-setup-and-fail-loudly-outcome.md` (what was built, the checks above, what the build changed in the design as its section 12, the rulings, what is left), and the entry in `docs/decisions.md`, which says that "the engine installs and fetches nothing" now excepts `montjoie setup`.
