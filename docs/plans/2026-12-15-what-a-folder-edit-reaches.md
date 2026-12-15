# What an edit in the working folder reaches: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `leyline diff HEAD WORKTREE` lists the definitions the folder did not edit that use, at any remove, one it did edit, from HEAD's dependency half and with no indexer run on the folder.

**Architecture:** A pure walk in the dependency crate follows HEAD's stored table of names backwards from the edited definitions. The command line crate maps the folder's diff onto that table with the rule the folder's `users` already applies, runs the walk for each language, and writes the result in the key the commit's answer uses, with two fields only the folder has. Nothing is stored and no answer about two commits changes.

**Tech stack:** Rust, the workspace as it is. No new crate.

**Spec:** `docs/design/2026-12-15-what-a-folder-edit-reaches.md` (approved 15 December 2026). It builds on `docs/design/2026-12-11-working-folder.md`, section 6.

## Global constraints

- An answer about two commits does not change by a byte. No expected file under `crates/*/tests/` that pins a commit's answer is edited.
- The indexer is never run on the working folder. It may run on HEAD's tree, as it does for `users --at WORKTREE`.
- Nothing new is stored: no new table, key or column in the store or the dependency file.
- No language name in any file under `crates/*/src` except `crates/leyline-lang/src/registry.rs`, and no literal there that stands for one language's convention (`scripts/check-language-neutral.sh`).
- The engine installs and fetches nothing. No test and no builder runs `npm`, `npx`, an installer, `leyline setup` or the real indexer. Tests use `FakeIndex` and the fake indexer of `tests/common`. The tests marked `#[ignore]` that need the real indexer are written by a builder and run by the controller only.
- `show --deps` at the working folder stays refused, and `users`, `uses` and `reach` at the folder answer as they do.
- No personal name in any file of the repository.
- Gates, all four, before a task is reported done: `cargo fmt --all --check`; `cargo clippy --offline --workspace --all-targets -- -D warnings`; `scripts/check-language-neutral.sh`; `cargo test --offline --workspace --no-fail-fast` (on `main` at `4ea372a`: 1685 passed, 0 failed, 56 ignored).
- Addresses in the new lists are written as the diff's other lists write them, ordinals kept.

## Calls made in this plan

The design leaves these to the builder. They are the planner's, for the owner to check.

1. **The walk reads HEAD's stored table of names** (`Places`), not the derived graph. Measured on Django at its pinned commit with the half stored: a question that reads the table takes 0.3 s, one that derives the graph 7 s. The table's edges are the graph's: a name that resolved to definitions (`Settled::Defs`), nothing else.
2. **HEAD's half is had as the folder's `users` has it.** When none is stored the indexer runs on HEAD's tree, its line on stderr naming HEAD's commit. So the first `diff HEAD WORKTREE` on a repository can take as long as an indexer run; `--no-deps` asks nothing.
3. **A half that cannot be had does not fail the command** (design, step 6). The language's entry has the status `unavailable` and the reason; the lists are today's. `diff A B` between commits still fails.
4. **"HEAD" is the commit the folder stands on.** Any first revision that resolves to it takes the new path. Any other answers as today, its reason now `looked for in the working folder only from HEAD`.
5. **The key.** At the folder `through_dependency` has `total`, `causes` and `unattributed` as a commit's has them, then `basis` (always `"uses_at_head"`) and `cannot_speak_for`. An entry of `unattributed` has no `resolves_differently`: the folder has one indexed end. `inputs_changed` is a key of the answer, after `broken`.
6. **A language's entry at the folder** has the new status `head`: the folder is not indexed and HEAD's uses were followed. It carries HEAD's files not covered in `files_not_covered_from`; the indexer's name and the counts of names are null, since the table does not hold them.
7. **The names an added definition may take** are matched by its own name, among names of HEAD's table that are unresolved, outside the repository, or turned away. A name the index resolved to something of the repository that is no definition the engine reads is not one.
8. **The sample of judgment 1** is the 50 commits before httpx's pinned commit on its first-parent line, merges left out: the window the working-folder corpus used, so neighbours share an indexer run.
9. **The corpus test is not added to CI** in this step. It needs about 50 indexer runs.

## Review focus

1. **Recursion at HEAD.** Two definitions that use each other, one edited: the walk ends and lists the other once. Test in Task 1.
2. **A definition reached both from an edited one and from one the answer cannot speak for** is under the edited one only, and one the answer cannot speak for is never listed as reached. Tests in Task 1 (`one_reached_both_ways_is_under_the_cause_only`) and Task 2 (`one_the_answer_cannot_speak_for_is_not_listed_as_reached`).
3. **An edit to an import line** makes every definition of the file one the answer cannot speak for, and their users are listed apart. Test in Task 2.
4. **A definition written more than once** (two `def f` under `if` and `else`): its addresses keep their ordinals through the mapping from HEAD to the folder. Test in Task 2.
5. **A repository where one language has an indexer and another has none**, and one where HEAD's half cannot be had: the answer comes, exit code 0, and each language's entry says what was done. Tests in Tasks 2 and 3.

---

### Task 1: The walk back along a table's uses

**Files:**
- Create: `crates/leyline-deps/src/back.rs`
- Modify: `crates/leyline-deps/src/lib.rs` (declare `mod back;`, export `Back` and `walk_back`)
- Test: `crates/leyline-deps/tests/back.rs`

**Interfaces:**
- Consumes: `Places`, `Settled`, `DefId` of this crate.
- Produces:

```rust
/// What a walk back along the uses of a table found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Back {
    /// For each cause that reached something: the definitions reached from it, in id
    /// order, each with whether it uses the cause itself.
    pub under: BTreeMap<DefId, Vec<(DefId, bool)>>,
    /// The definitions reached from `unknown` and from no cause, in id order.
    pub apart: Vec<DefId>,
}

pub fn walk_back(places: &Places, causes: &[DefId], unknown: &[DefId], gone: &[DefId]) -> Back
```

The rules, which mirror `causes_of` in `through.rs` turned round:

1. An edge goes from the definition of a name (`PlacedName::def`) to each definition the name resolved to (`Settled::Defs`). No other kind of name makes an edge. An edge from a definition to itself is dropped.
2. A module is a definition with no container. A module can be reached and listed. Nothing is walked from a module, as a start or on the way: a reference to a module writes none of its `meaning`.
3. A definition in `causes`, `unknown` or `gone` is never listed and never walked through.
4. From each cause that is no module, the users are followed breadth first. Each definition reached that rule 3 does not bar is listed under the cause once, `true` when an edge goes from it to the cause itself.
5. From every definition of `unknown` that is no module, likewise. `apart` is what that reaches and no cause does.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-deps/tests/back.rs`, with `mod common;` and `common::{def_id, places_all, python}` as `tests/lists.rs` uses them. The tree is `a.py` (`def f`), `b.py` (`g` calls `f`), `c.py` (`h` calls `g`), `d.py` (`k` calls nothing), the index made with `FakeIndex::refer`. One test per line, each asserting the whole `Back` by address:

| Test | Given | Expected |
|---|---|---|
| `users_at_any_remove_are_under_the_cause` | causes `f` | under `f`: `g` true, `h` false; apart empty |
| `the_walk_stops_at_another_cause` | causes `f`, `g` | under `g`: `h` true; nothing under `f` |
| `what_is_reached_only_through_an_unknown_is_apart` | causes `f`, unknown `g` | under empty; apart `h` |
| `one_reached_both_ways_is_under_the_cause_only` | `e.py`: `m` calls `f` and `g`; causes `f`, unknown `g` | under `f`: `m` true; apart `h` |
| `a_removed_definition_is_walked_from_by_no_one` | causes `f`, gone `g` | under and apart empty |
| `two_that_use_each_other_end_the_walk` | `f` calls `g`, `g` calls `f`; causes `f` | under `f`: `g` true, and `h` false |
| `a_module_is_listed_and_not_walked_from` | `c.py` also calls `g` at its top level; `e.py` has `n`, which names the module `c` outside any import (referred to `c.py`); causes `g` | under `g`: `c.py` true, `c.py:h` true; `e.py:n` absent |
| `a_module_is_no_cause` | causes the module `b.py` | under and apart empty |
| `an_unresolved_name_is_no_edge` | `c.py`'s `g` not referred in the index; causes `g` | under and apart empty |

- [ ] **Step 2: Run them and see them fail.** `cargo test --offline -p sorcerer-leyline-deps --test back`. Expected: does not compile, `walk_back` is not found.
- [ ] **Step 3: Implement `walk_back` in `crates/leyline-deps/src/back.rs`** by the five rules, and export it. The users of each definition are built once from `places.names`.
- [ ] **Step 4: Run the tests and the gates.** Expected: the nine tests pass; the suite is 1694 passed, 0 failed.
- [ ] **Step 5: Commit.** `deps: walk back along a table's uses from edited definitions`

### Task 2: `diff HEAD WORKTREE --json` gives what the edit reaches

**Files:**
- Create: `crates/leyline-cli/src/question/through.rs`
- Modify: `crates/leyline-cli/src/question.rs` (declare the module, re-export `AtFolder`, `FolderThrough`, `diff_at_folder`)
- Modify: `crates/leyline-cli/src/question/folder.rs` (`Worktree::of`, `Worktree::guess`)
- Modify: `crates/leyline-cli/src/deps.rs` (`head_json`)
- Modify: `crates/leyline-cli/src/render.rs` (`ThroughKey`, `FolderThroughJson`, `DiffJson`)
- Modify: `crates/leyline-cli/src/diff.rs` (`run`)
- Modify: `crates/leyline-cli/tests/folder.rs` (the tests that pin the folder diff's reason)
- Test: `crates/leyline-cli/tests/folder_reach.rs`

**Interfaces:**
- Consumes: `walk_back` and `Back` of Task 1; `Worktree::widen`, `compare_inputs`, `here`, `at_head`, `own_name`, `def`, `edited`; `language_places`, `languages_at`, `DepsFile`, `unavailable_json`, `without_json`.
- Produces, in `question/through.rs`:

```rust
/// What following HEAD's uses back from the folder's edits found.
pub(crate) struct FolderThrough {
    pub(crate) total: u32,
    /// By `affected`, most first, then by `cause`: as a commit's.
    pub(crate) causes: Vec<Cause>,
    /// By address. `resolves_differently` is false and is not written.
    pub(crate) unattributed: Vec<Affected>,
    /// Sorted, each once.
    pub(crate) cannot_speak_for: Vec<String>,
}

/// The dependency half of a diff from HEAD to the working folder.
pub(crate) struct AtFolder {
    /// One entry for each language with a file at HEAD or in the folder, in name order.
    pub(crate) languages: Vec<DepLanguageJson>,
    /// None when no language's table at HEAD was had.
    pub(crate) through: Option<FolderThrough>,
    pub(crate) inputs_changed: Vec<String>,
}

pub(crate) fn diff_at_folder(
    env: &Env,
    store: &SqliteStore,
    base: &CommitId,
    folder: &CommitId,
    diff: &SemanticDiff,
    args: &DepsArgs,
) -> Result<AtFolder, Failure>
```

- Produces, in `folder.rs`: `Worktree::of(env: &Env, store: &SqliteStore, folder: &CommitId, diff: &SemanticDiff) -> Result<Worktree, Failure>`, what `read` does after it has the diff (`read` now calls it), and `Worktree::guess(&self, here: &str) -> Option<f64>`, the guess of the pair that ends at `here`.
- Produces, in `deps.rs`: `pub fn head_json(language: &str, places: &Places) -> DepLanguageJson`: status `head`, reason `the working folder is not indexed: the uses of HEAD are followed`, `files_not_covered_from` the files of `places` with a `not_covered`, in path order, every other field null or absent.
- Produces, in `render.rs`:

```rust
#[derive(Serialize)]
#[serde(untagged)]
pub enum ThroughKey {
    Commit(ThroughJson),
    Folder(FolderThroughJson),
}

#[derive(Serialize)]
pub struct FolderThroughJson {
    pub total: u32,
    pub causes: Vec<CauseJson>,
    pub unattributed: Vec<AffectedJson>,
    pub basis: &'static str,
    pub cannot_speak_for: Vec<String>,
}
```

`DiffJson::through_dependency` becomes `Option<ThroughKey>`, and `DiffJson` gains, after `folder`, `#[serde(skip_serializing_if = "Option::is_none")] pub inputs_changed: Option<Vec<String>>`.

**How `diff_at_folder` answers:**

1. For each language with a file at HEAD or in the folder: with no file at HEAD, the entry is `skipped` with the reason `no file of the language at HEAD`. Otherwise `language_places` is asked at `base`. A table gives the entry `head_json`; a reason gives `unavailable_json`, and the command goes on. Only what `language_places` gives as a `Failure` fails it.
2. The folder is read with `Worktree::of`, then `widen` over the tables had, then `compare_inputs` for their languages. `leave_out_removed` is not called.
3. The starting set is `diff.added` and the addresses of `diff.changed`.
4. The definitions the answer cannot speak for are those of `Worktree::edited` not in the starting set, and, for each address of `diff.added` whose own name is not empty, the folder's address of every definition of HEAD's table that has a name of that text whose `what` is `Unresolved`, `Outside` or `TurnedAway`, when it is not in the starting set. Only definitions in a file of a language whose table was had are kept.
5. For each table: `causes` are HEAD's definitions (`at_head`, then `Places::id`) of the addresses of `diff.changed` in that language; `unknown` those of step 4; `gone` every definition of the table that `here` gives as removed. `walk_back` is run.
6. Each definition the walk lists is written at its address in the folder, `from` HEAD's address when it differs, `guess` from `Worktree::guess`. A cause is written at its address in the folder. The tables are merged as `through` in `diff.rs` merges languages; `total` counts each definition listed once.

**In `diff::run`:** the new path is taken when the second end is the folder, `--no-deps` was not given, the first end is the folder's base, and `--json` was given. (Text takes it in Task 3.) It replaces `ends` and `through` for that run. The entry of a folder diff whose first end is not the base keeps the status `skipped`, with the reason `looked for in the working folder only from HEAD`.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-cli/tests/folder_reach.rs`. The fixtures are those of `tests/folder_questions.rs` (`History`, `FakeIndex`, `run`, the package of `a.py`, `b.py`, `c.py`, `d.py`), copied. `reach(h)` is the `through_dependency` of `diff HEAD WORKTREE --json`.

| Test | The folder's edit | Expected of `reach(h)` |
|---|---|---|
| `an_edited_definition_lists_its_users_at_any_remove` | `f`'s body | `total` 2; one cause `a.py:f`, `affected` 2, `direct` 1, definitions `b.py:g` (direct) and `c.py:h` (not); `unattributed` and `cannot_speak_for` empty; `basis` `"uses_at_head"` |
| `a_clean_folder_gives_an_empty_answer` | none | `total` 0, the three lists empty; the whole answer equals that of `--no-deps` but for `dependency_half`, `through_dependency` and `inputs_changed` (which is `[]`) |
| `the_walk_stops_at_another_edited_definition` | `f`'s and `g`'s bodies | `total` 1; one cause `b.py:g` with `c.py:h` |
| `an_edited_import_line_is_walked_from_apart` | a second import line in `b.py` | `causes` empty; `cannot_speak_for` `["b.py:g"]`; `unattributed` `c.py:h`, with no key `resolves_differently` |
| `one_the_answer_cannot_speak_for_is_not_listed_as_reached` | `f`'s body, and a second import line in `b.py` | `causes` empty (`f` reaches nothing past `g`); `cannot_speak_for` `["b.py:g"]`; `unattributed` `c.py:h`; `total` 1 |
| `a_removed_definition_is_no_cause` | `f` taken out of `a.py` | `causes` empty; `cannot_speak_for` holds `b.py:g`; `unattributed` `c.py:h` |
| `a_rename_its_users_follow_lists_nothing` | `f` renamed `f2` in `a.py` and in `b.py` | `total` 0, `cannot_speak_for` empty |
| `a_rename_a_user_did_not_follow` | `f` renamed `f2` in `a.py` only | `cannot_speak_for` holds `b.py:g`; `unattributed` `c.py:h` |
| `a_reached_definition_that_was_renamed_has_from` | `f`'s body, and `h` renamed `h2` in `c.py` | under `a.py:f`: `c.py:h2` with `from` `"c.py:h"` |
| `an_added_definition_may_take_an_unresolved_name` | HEAD has `e.py`: `def user(): return helper()`, `helper` not in the index; the folder adds `def helper` to `a.py` | `cannot_speak_for` holds `e.py:user` |
| `an_added_definition_takes_no_settled_name` | the folder adds `def f` to `d.py` | `cannot_speak_for` does not hold `b.py:g` |
| `a_held_file_is_not_spoken_for` | `b.py` given a syntax error | `held` `["b.py"]`; `cannot_speak_for` holds `b.py` and `b.py:g`; `unattributed` `c.py:h` |
| `a_definition_written_twice_keeps_its_ordinals` | HEAD's `a.py` has `def f` under `if` and under `else`, `g` referred to both; the second `f`'s body edited | the cause is the second `f`'s address with its ordinal; `b.py:g` under it |
| `a_changed_input_is_listed` | a stub beside `a.py` edited, as `folder_questions.rs` plants one | `inputs_changed` lists it |
| `a_language_with_no_indexer_beside_one_with` | a file of a language with no indexer is also in the tree; `f`'s body edited | that language's entry has the status a commit's diff gives it; the other `head`; the cause `a.py:f` is there |
| `heads_half_that_cannot_be_had_gives_todays_answer` | `f`'s body; the indexer fails and nothing is stored | exit code 0; `through_dependency` null; the entry `unavailable` with a reason; every other key equals that of `--no-deps` but `inputs_changed` |
| `the_same_bytes_twice_and_with_one_thread` | `f`'s body | stdout equal across two runs and a run with `RAYON_NUM_THREADS=1` |
| `the_folder_lists_what_the_commit_it_becomes_lists` | `f`'s body, then committed, with a fake index for the new tree | every address under a cause or in `unattributed` of `diff HEAD~1 HEAD --json` was under a cause, in `unattributed` or in `cannot_speak_for` of the folder's answer before the commit |
| `a_commits_answer_has_no_key_of_the_folders` | none; `diff HEAD~1 HEAD --json` on a two-commit history | `through_dependency` has exactly the keys `total`, `causes`, `unattributed`; the answer has no `inputs_changed`; an entry of `unattributed`, when there is one, has `resolves_differently` |
| `another_first_revision_answers_as_before` | `f`'s body; `diff HEAD~1 WORKTREE --json` | `through_dependency` null; the reason `looked for in the working folder only from HEAD` |

- [ ] **Step 2: Run them and see them fail.** `cargo test --offline -p sorcerer-leyline --test folder_reach`. Expected: they fail on `through_dependency` being null.
- [ ] **Step 3: `Worktree::of` and `Worktree::guess`** in `folder.rs`; `read` calls `of`. The suite stays green: no answer of `users`, `uses` or `reach` changes.
- [ ] **Step 4: `head_json` in `deps.rs`; `ThroughKey`, `FolderThroughJson` and the two changes to `DiffJson` in `render.rs`.**
- [ ] **Step 5: `diff_at_folder` in `question/through.rs`** by the six steps above, re-exported from `question.rs`.
- [ ] **Step 6: Wire `diff::run`** as described. The JSON's `inputs_changed` is `Some` on the new path and `None` everywhere else.
- [ ] **Step 7: Update the tests of `tests/folder.rs` that pin the folder diff's reason.** `diff_at_the_folder_asks_no_dependency_half` becomes two: with `--no-deps` nothing runs (no `runs.log`) and the reason is `--no-deps was given`; without it and with a failing indexer the exit code is 0, the entry is `unavailable`, and the lists equal a commit's of the same content with `--no-deps`. Every other test whose expected reason was `not looked for in the working folder` is given the value this task defines, and each is named in the report. No expected value of a commit's answer is touched.
- [ ] **Step 8: Run the new tests and the gates.** Expected: all pass, 0 failed.
- [ ] **Step 9: Commit.** `diff: from HEAD to the working folder, list what the folder's edits reach along HEAD's uses`

### Task 3: The text output and the reference

**Files:**
- Modify: `crates/leyline-cli/src/diff.rs` (`human`, the section, the first lines; `run` takes the new path without `--json` too)
- Modify: `crates/leyline-cli/src/deps.rs` (`human_line`)
- Modify: `docs/json.md`, `README.md`
- Modify: `crates/leyline-cli/tests/folder.rs` (the tests that pin the first line)
- Test: `crates/leyline-cli/tests/folder_reach.rs`

**Interfaces:**
- Consumes: `AtFolder` and `FolderThrough` of Task 2.
- Produces: no new interface.

**The text of `diff HEAD WORKTREE`, exact copy:**

- First line when some language's table was had: `Changes through a dependency are followed along the uses of HEAD: the working folder is not indexed.`
- First line when none was: today's, `Changes through a dependency are not looked for in the working folder.`
- First line when the first revision is not the folder's base: `Changes through a dependency are looked for in the working folder only from HEAD.`
- The section, in the place of a commit's, printed when `total` is above 0 or `cannot_speak_for` is not empty:

```
Changed through a dependency (3)
  because a.py:f changed: 2 definitions, 1 of them direct
  through a definition this answer cannot speak for: 1
Definitions this answer cannot speak for: 1
```

With `--all`, each cause's definitions and those reached apart follow their line as a commit's do, and the addresses of `cannot_speak_for` follow the last line, indented two spaces. The first three lines are left out when `total` is 0; the last when the list is empty.
- After the line `Formatting, comments and docs only`, when `inputs_changed` is not empty: `1 file shown to the indexer differs from HEAD: PATH` or `N files shown to the indexer differ from HEAD: PATH, PATH`.
- A language's line with the status `head`: `Dependencies: LANGUAGE: the working folder is not indexed: the uses of HEAD are followed.`, with `; 1 file not covered at HEAD` or `; N files not covered at HEAD` before the full stop when there are any.

The files held and not read keep the lines they have on stderr today.

- [ ] **Step 1: Write the failing tests** in `folder_reach.rs`: `the_text_of_an_edit` (the block above, whole lines compared: HEAD also has `e.py`, where `p` calls `k` and `q` calls `p`; the folder edits `f`'s body and renames `k` to `k2` in `d.py` only, so `g` and `h` are under `a.py:f`, `e.py:p` is one the answer cannot speak for and `e.py:q` is reached through it); `the_text_under_all_lists_every_address`; `the_text_of_a_clean_folder` (first line, no section); `the_text_when_heads_half_cannot_be_had` (today's first line, and the language's line gives the reason); `the_text_from_another_revision`; `the_text_of_a_changed_input`; `the_text_names_files_not_covered_at_head`.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement the text** in `diff.rs` and `human_line`; `run` takes the new path whether or not `--json` was given. A commit's text is produced by the code that produces it today.
- [ ] **Step 4: Update the tests of `tests/folder.rs` that pin the first line**, each named in the report.
- [ ] **Step 5: `docs/json.md`.** In "The working folder", replace the bullet on `diff A WORKTREE` with what the command now does, in the reference's own manner: when the answer is made, from what, the first lines, the status `head`, the reason for another first revision, and that `--no-deps` gives what it gave. Under `diff`, add after the description of `through_dependency` a part "From HEAD to the working folder": the walk in the five rules of Task 1 as a reader needs them, `basis`, `cannot_speak_for` with the rule that fills it (clauses a to e, less the starting set, plus the names an added definition may take and its known limit, a name won through a star import), that an entry of `unattributed` has no `resolves_differently`, that `total` does not count `cannot_speak_for`, and `inputs_changed`. Add `head` to the statuses of `dependency_half`. In `README.md`, the paragraph on the working folder gains two sentences and one example of the text.
- [ ] **Step 6: Run the tests and the gates.** Expected: all pass, 0 failed.
- [ ] **Step 7: Commit.** `diff: the text of what a folder's edits reach, and the reference`

### Task 4: The judgment on real history

**Files:**
- Create: `crates/leyline-cli/tests/folder_reach_corpus.rs`
- Create: `scripts/folder-reach-sample.md` (the sample rule and how the test is run)

**Interfaces:**
- Consumes: the command as Tasks 2 and 3 leave it; `common::corpora::{HTTPX_COMMIT, corpus, corpus_home, under_target}`.
- Produces: one ignored test, `the_folder_lists_what_the_commit_lists_on_httpx`, and its files under `target/folder-reach-corpus/`: `commits.tsv` (one row a commit) and `definitions.tsv` (one row for each miss and each extra).

The test needs the clone made by `scripts/fetch-corpora.sh` and the program `LEYLINE_SCIP_PYTHON` names. Without them it prints why and returns, or fails when `LEYLINE_REQUIRE_TOOLS` is set, as `tests/deps_corpus.rs` does. It clones httpx under `target/folder-reach-corpus/` as `tests/folder_corpus.rs` clones it (its `Clone`, `git`, `window` and `become_the_commit` are copied; the indexer is passed through, not replaced by `NO_INDEXER`), and keeps its store beside the clone.

For each commit of the window (the 50 before the pinned commit on its first-parent line, merges left out), with its parent:

1. The parent is made HEAD with the commit's files in the folder. `diff HEAD WORKTREE --json` is run twice; the two outputs must be the same bytes.
2. A commit whose answer has `held` or `broken` not empty is counted and left out.
3. The commit is checked out and `diff PARENT COMMIT --json` is run. One that fails is counted and left out, its first line of stderr kept in `commits.tsv`.
4. `listed` is every address under a cause or in `unattributed` of the commit's answer. `reached` is the same of the folder's. A **miss** is in `listed` and in neither `reached` nor `cannot_speak_for`. An **extra** is in `reached` and not in `listed`.
5. `commits.tsv` has: the commit, the sizes of `listed`, `reached` and `cannot_speak_for`, how many of `listed` were covered by each, the misses, the extras under a cause, the extras apart, and the size of `inputs_changed`. `definitions.tsv` has each miss and each extra with its commit and the causes it is under.

The test fails when fewer than 40 commits were compared, when two runs differ, or when a miss is not in `KNOWN_STAR`, a constant list of `(commit, address)` that starts empty and that only the controller fills, after reading the case. It prints the totals. It sets no bar on extras.

- [ ] **Step 1: Write the test and `scripts/folder-reach-sample.md`.**
- [ ] **Step 2: Check it without the tools.** `cargo test --offline -p sorcerer-leyline --test folder_reach_corpus -- --ignored --nocapture` with `LEYLINE_SCIP_PYTHON` unset. Expected: it prints that it skips and passes; with `LEYLINE_REQUIRE_TOOLS=1` it fails naming what it needs. The builder does not run it with the indexer.
- [ ] **Step 3: Run the gates.**
- [ ] **Step 4: Commit.** `tests: what a folder's edits reach against the commit's answer, on httpx`

### Task 5: Measured on frozen code (the controller's)

No builder is dispatched for this task. On the branch as Task 4 leaves it, with a release build:

- [ ] **Judgment 1 and 3.** Run `the_folder_lists_what_the_commit_lists_on_httpx` with the real indexer. Read every miss. A miss the star-import limit explains goes into `KNOWN_STAR` with a line of why; any other is a defect, sent back to a builder with the case.
- [ ] **Judgment 4.** The suite's count of passed tests is the count before plus the new tests, with no expected file changed (`git diff main --stat -- crates/*/tests/corpus-expected` is empty). `deps_corpus` is run with the real indexer and its pinned answers hold.
- [ ] **Judgment 2** is the planted test `a_clean_folder_gives_an_empty_answer`; it is also run on the httpx clone at its pinned commit.
- [ ] **Judgment 5.** In a clone of Django under `target/`, with HEAD's half stored, five files edited: the time of `diff HEAD WORKTREE`, beside `diff HEAD WORKTREE --no-deps`, each the median of five runs.
- [ ] **CI's corpus steps** are run locally, each one, and pass.
- [ ] **The outcome** is written in `docs/plans/2026-12-15-what-a-folder-edit-reaches-outcome.md`: what is built, the numbers, the extras and their causes, the known limits, the calls of this plan and every ruling made in the build. `docs/decisions.md` gains its section. The owner is asked whether the extras need a bar, with the numbers.
