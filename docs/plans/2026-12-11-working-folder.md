# The Working Folder as a Revision: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `WORKTREE` names the working folder wherever a revision is read, and as the later of two revisions compared; no answer about a commit changes.

**Architecture:** The folder is a commit on top of HEAD that is never stored, made real at two seams so that the code that reads a commit reads the folder unchanged. `Repo` is given the folder's files and answers for one made-up commit id as it does for a real one; the store holds that one commit's record in memory and never writes it. Everything above those seams (`index_history`, `lineages_at`, `events_at`, `semantic_diff`, `defs_at`) is called with the folder's id as with any commit's.

**Tech Stack:** Rust, the existing crates. `gix` 0.90 and the `ignore` crate, both already dependencies. No new crate is expected.

**Spec:** `docs/design/2026-12-11-working-folder.md` ("the design"), approved by the owner on 11 December 2026.

## Global Constraints

- **The word** is exactly `WORKTREE`. It is the folder only where the design's section 1 accepts it; everywhere else a revision is resolved by git as today.
- **No answer about a commit changes.** No file under `crates/leyline-cli/tests/corpus-expected/` changes, no existing test's expected output changes, and no pinned hash, count or fingerprint is edited. If one fails, stop and report which and why.
- **Nothing is written for the folder** but definitions cached by the hash of a file's content: no row of the lineage store, no git object or reference, no file in the working folder.
- Nothing under `crates/leyline-history/src/matching/` changes, nor `params.rs`. The step that processes a commit (`lineage/commit.rs`) changes only where it has to read through the seams.
- The folder's commit id is a function of HEAD's id alone (a tag and HEAD's id, hashed), so a new definition's lineage id, `LineageId::derive(folder id, path, name)`, is the same from one command to the next while HEAD stands.
- Only language files take part: a path no language claims is never read or hashed.
- No language name in any file under `crates/*/src` but `registry.rs`; `scripts/check-language-neutral.sh` must pass.
- No test and no builder runs the real indexer, `npm`, `npx` or any installer, and no ignored test but those a task names. `cargo` fetches nothing: build with `--offline`. If a `gix` feature or a crate that is not in the lock file is needed, stop and report; the controller fetches it.
- Tests that plant a repository isolate the user's git configuration (no global excludes file of the machine is read), in the way `leyline-testkit` already isolates it or by setting the variables git and the `ignore` crate read.
- Documents and comments contain no personal names.
- Each commit leaves `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `scripts/check-language-neutral.sh` and `cargo test --workspace --no-fail-fast` passing; the whole output of the last is written to a file (run it in the background; it takes several minutes).
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **A commit's answer changed.** A real commit whose id the seams mistake for the folder's, a key added to an answer about a commit, an expected file touched. Tests: task 2's `a_commit_is_read_as_before`, task 3's `an_answer_about_a_commit_has_no_new_key`.
2. **Something written for the folder.** Tests: task 2's `the_folder_leaves_no_row_in_the_store`, task 3's `a_question_about_the_folder_writes_nothing_into_it`.
3. **A file read that must not be:** through a link, inside `.git`, inside another repository, ignored by git and not in HEAD, over the size limit. Tests: task 1's listing tests.
4. **A broken file leaking:** a definition reported deleted, or a held file's edits showing in `changed`. Tests: task 1's `a_broken_file_head_has_is_held`, task 3's `an_open_bracket_deletes_nothing`.
5. **A dependency answer given as complete** while an edited definition could be a user. Tests: task 4's `an_edited_user_is_not_settled` and its three siblings.

---

### Task 1: The folder's files

**Files:**
- Create: `crates/leyline-history/src/folder.rs`
- Modify: `crates/leyline-history/src/lib.rs` (the module, its exports, two `Error` variants), `crates/leyline-history/src/repo.rs` (a method that says whether sparse checkout is on; `work_dir` exists)
- Test: `crates/leyline-history/tests/folder.rs`

**Interfaces:**
- Consumes: `Repo::files_at`, `Repo::work_dir`, `Repo::read_blob`, `Options`, `sorcerer_leyline_lang::{for_path, parse_file, Budget}`, `MAX_FILE_BYTES`.
- Produces:

```rust
/// The working folder, read once: the language files that differ from `base`'s.
pub struct Folder {
    /// The made-up commit that stands for the folder: a function of `base` alone.
    pub id: CommitId,
    /// HEAD when the folder was read.
    pub base: CommitId,
    /// Paths held at `base`'s reading: a syntax error, and `base` has the path. Sorted.
    pub held: Vec<String>,
    /// Paths not read: a syntax error, and `base` has no file there. Sorted.
    pub broken: Vec<String>,
    // private: each changed path with its new content, or none when the file is gone
}

impl Folder {
    pub fn read(repo: &Repo, base: &CommitId, options: &Options) -> Result<Folder, Error>;
    /// The files that differ from `base`'s, sorted by path, as `Repo::changed_paths` gives them.
    pub fn changes(&self) -> Vec<Change>;
    /// The bytes of a file of the folder, by the id `changes` gives it.
    pub fn bytes(&self, blob: &BlobId) -> Option<&[u8]>;
}

// in `Error`:
#[error("the repository has no working folder")]
NoWorkingFolder,
#[error("WORKTREE cannot be read with sparse checkout on: the files git left out would read as deleted")]
SparseCheckout,
```

`Folder::id` is `CommitId` of the first bytes, as many as an object id of the repository has, of BLAKE3 over `b"leyline-folder\0"` and `base`'s id.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-history/tests/folder.rs`, each on a `TestRepo` with one commit holding `a.py` (two functions), `pkg/b.py` and `notes.txt`. Each asserts on `changes()`, `held` and `broken`:

  - `a_clean_folder_has_no_changes`: all three are empty.
  - `an_edited_file_is_a_change`: `a.py` rewritten; one change, `old` is HEAD's blob id, `new` is the id `git hash-object a.py` prints, and `bytes(new)` are the file's.
  - `a_deleted_file_is_a_change_with_no_new_side`.
  - `an_untracked_file_is_read_unless_git_ignores_it`: `new.py` and `skip.py` written, `.gitignore` holds `skip.py`; only `new.py` is a change. The same with the rule in `.git/info/exclude`, and with a `.gitignore` in a subdirectory.
  - `a_file_in_head_is_read_whatever_git_ignores`: `.gitignore` holds `a.py`, `a.py` edited; it is a change.
  - `the_staging_area_is_not_read`: `a.py` edited and added, then edited back to HEAD's bytes on disk; no change.
  - `a_file_no_language_claims_is_never_a_change`: `notes.txt` edited; no change.
  - `the_engine_ignore_set_applies`: `Options` ignoring `pkg/`; `pkg/b.py` edited; no change.
  - `a_link_is_not_followed`: `a.py` replaced by a symbolic link to a file outside the repository; the change has no new side, and nothing outside is read. A link to a directory of `.py` files likewise adds nothing.
  - `another_repository_is_not_entered`: `vendor/` holding its own `.git` directory and `v.py`; no change. `.git/hooks/x.py` of the repository itself; no change.
  - `bytes_are_read_as_they_are_on_disk`: `a.py` rewritten with CRLF line endings and nothing else; it is a change, and `bytes(new)` hold the carriage returns.
  - `a_file_over_the_limit_counts_as_absent`: `a.py` grown past `MAX_FILE_BYTES`; the change has no new side.
  - `a_broken_file_head_has_is_held`: `a.py` with an open bracket; no change, `held == ["a.py"]`.
  - `a_broken_file_head_lacks_is_not_read`: `new.py` with an open bracket; no change, `broken == ["new.py"]`.
  - `a_file_moved_and_broken_is_gone_and_not_read`: `a.py` moved to `c.py` with an open bracket; one change (`a.py`, no new side), `broken == ["c.py"]`.
  - `the_id_is_a_function_of_head_alone`: two reads with different edits give the same `id`; after a commit the `id` differs; the `id` is no object of the repository.
  - `a_bare_repository_has_no_folder`: `Error::NoWorkingFolder`.
  - `sparse_checkout_is_refused`: `git config core.sparseCheckout true`; `Error::SparseCheckout`.
  - `a_linked_working_tree_reads_its_own_folder`: `git worktree add`; an edit there is a change when read from there and none when read from the main folder.

- [ ] **Step 2: Run them.** `cargo test --offline -p sorcerer-leyline-history --test folder`. Expected: does not compile (`Folder` is not defined).

- [ ] **Step 3: Implement `Folder::read`.** The paths looked at are those of `repo.files_at(base, &IgnoreSet::empty())` that a language claims, each read from disk if it is a regular file there, together with what a walk of the folder finds that git's ignore rules allow (the `ignore` crate's walker, links not followed, hidden files included, `.git` and any directory holding a `.git` entry skipped). A file is hashed as git hashes a blob, with the repository's object hash. A changed or new file is parsed with `options.file_budget_seconds`; a syntax error is the module definition's `partial` (the first definition of the file). An over-budget file is `Error::OverBudget`, as for a commit.

- [ ] **Step 4: Run the tests of step 1.** Expected: all pass.

- [ ] **Step 5: Check and commit.** Everything Global Constraints lists.

```bash
git add -A && git commit -m "history: the working folder's files, read against HEAD"
```

---

### Task 2: The folder is read as a commit, and its record is never written

**Files:**
- Modify: `crates/leyline-history/src/repo.rs`, `crates/leyline-history/src/walk.rs`, `crates/leyline-store/src/sqlite_lineage.rs` (and `sqlite.rs` if the field lives there)
- Test: `crates/leyline-history/tests/folder_commit.rs`, and unit tests beside the store's

**Interfaces:**
- Consumes: `Folder` of task 1.
- Produces:

```rust
impl Repo {
    /// The same repository, answering for `folder.id` as for a commit whose only parent
    /// is `folder.base` and whose files are the base's with the folder's changes.
    pub fn with_folder(self, folder: Folder) -> Repo;
    pub fn folder(&self) -> Option<&Folder>;
}

impl SqliteStore {
    /// From now on the record of `commit` is held in memory and never written: reads
    /// answer for it as for a stored commit.
    pub fn keep_unwritten(&mut self, commit: &Oid);
}
```

  With a folder, for its id: `files_at` is the base's listing with the changes applied; `blob_at` and `read_blob` answer from the folder first; `changed_paths(Some(from), folder)` is the difference of the two listings over language files (for `from == base`, exactly `Folder::changes`); `walk` gives the base's walk and then the folder, whose only parent is the base and whose `author_time` is 0; `tree_id` and `export_tree` fail with `Error::Git("the working folder has no tree")`. The folder as `from` of `changed_paths` is the same error.

  In the store, for the unwritten commit: `put_commit` keeps the record; `has_commit`, `commit_parents`, `commit_ord` (after every stored commit), `file_state`, `states_of` and `events` answer from the stored rows and the record together; `clear_lineages` drops it.

- [ ] **Step 1: Write the failing tests.**

  In the store's own tests:
  - `an_unwritten_commit_reads_as_stored`: after `keep_unwritten(c)` and `put_commit` of a record for `c` with one state and two events, each read method answers as it does for the same record put normally in a second store.
  - `an_unwritten_commit_is_not_in_the_file`: the store reopened from its path has no commit `c`, and `events` of its lineages are those stored before.

  In `crates/leyline-history/tests/folder_commit.rs`, on a `TestRepo` whose second commit `c1` renames a function, moves one to another file, edits one, adds one, deletes one and copies a file:
  - `the_folder_answers_as_the_commit_it_becomes`: with `c1`'s parent checked out and `c1`'s files in the folder (check out `c1`, then `git reset --soft` to its parent), `index_history` to the folder's id, then: `lineages_at(folder)` equals `lineages_at(c1)` from a second, plain store, definition for definition and lineage for lineage but for those `c1` created; for every lineage, `events_at` gives the same kind, path, name, `from`, `renaming`, `guess`, and `copied_from` (compared by the source's address) as at `c1`, the commit apart.
  - `semantic_diff_reads_the_folder_as_the_second_commit`: `semantic_diff(c0, folder)` equals `semantic_diff(c0, c1)`, with `c0` the root and the folder on `c1`'s parent as above; every list.
  - `the_folder_leaves_no_row_in_the_store`: after the above, the store reopened without `keep_unwritten` has no commit of the folder's id, and its event count is what indexing the base alone gives.
  - `a_commit_is_read_as_before`: with a folder attached and dirty, `files_at`, `blob_at`, `changed_paths` and `lineages_at` for `c0` and for the base equal those of a `Repo` with none.
  - `a_held_file_changes_nothing`: the folder edits a function of `a.py` and leaves an open bracket in it; `semantic_diff(base, folder)` is empty and `lineages_at(folder)` equals `lineages_at(base)`.

- [ ] **Step 2: Run them.** Expected: they do not compile.

- [ ] **Step 3: Implement the two seams.** In `Repo`, each method that takes a commit asks first whether it is the folder's. In `SqliteStore`, one optional record beside the connection.

- [ ] **Step 4: Run the tests of step 1.** Expected: all pass. Then the whole suite: no other test changes.

- [ ] **Step 5: Check and commit.**

```bash
git add -A && git commit -m "history, store: the folder is read as a commit whose record is never written"
```

---

### Task 3: `WORKTREE` in the commands that ask no dependency question

**Files:**
- Modify: `crates/leyline-cli/src/main.rs`, `defs.rs`, `show.rs`, `lineage.rs`, `dupes.rs`, `diff.rs`, `history_questions.rs`, `answer.rs`, `render.rs`, `index.rs`; `docs/json.md`; `README.md`
- Test: `crates/leyline-cli/tests/folder.rs`

**Interfaces:**
- Consumes: `Folder::read`, `Repo::with_folder`, `Repo::folder`, `SqliteStore::keep_unwritten`.
- Produces, for task 4:

```rust
impl Env {
    /// The commit a revision names. `WORKTREE` reads the folder on HEAD, once, and
    /// attaches it to `self.repo`; the id returned is the folder's.
    pub fn resolve(&mut self, rev: &str) -> Result<CommitId, Failure>;
    /// A revision as an answer names it: `WORKTREE` for the folder's id, else the full id.
    pub fn shown(&self, commit: &CommitId) -> String;
    /// The keys an answer about the folder adds; `None` for a commit.
    pub fn folder_keys(&self) -> Option<FolderKeys>;
}

#[derive(Serialize)]
pub struct FolderKeys { pub base: String, pub held: Vec<String>, pub broken: Vec<String> }
```

  `Env::open_store` calls `keep_unwritten` with the folder's id when a folder is attached.

What each command does, from the design's sections 1, 3, 4 and 5:

| Command | At the folder |
|---|---|
| `defs`, `dupes` | Read the folder's definitions; no history. |
| `show` | Its lineage when the store has HEAD's history (the folder's step is then run), else `null`. Its dependency part is `unavailable` with the reason `not asked for the working folder: ask users and uses`. `--deps` is refused: `leyline: --deps cannot be asked of WORKTREE`. |
| `lineage`, `changes`, `origin`, `copies` | Index HEAD's history, then the folder; answer at the folder's id. |
| `changed A WORKTREE`, `changed` (none) | As above; `changed` with no argument is `HEAD` and `WORKTREE`, and `target` reads `HEAD..WORKTREE`. One argument is an error. |
| `diff A WORKTREE` | The syntactic lists only, as `--no-deps`; its first line is `Changes through a dependency are not looked for in the working folder.` |
| `index WORKTREE`, `changes --since WORKTREE`, `changed WORKTREE B`, `diff WORKTREE B` | Refused, exit 1: `leyline: WORKTREE can be read with --at, or as the second revision of changed and diff`. |

In every answer about the folder: the revision's id is written `WORKTREE`; `base`, `held` and `broken` are added after the existing keys; an answer that has `complete` is not complete when `held` or `broken` is not empty. An event of the folder's step has `"commit": "WORKTREE"` and `"time": null`; in text, `not committed` stands where the commit and date stand.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-cli/tests/folder.rs`, on a planted repository of two commits, with the helpers of `tests/cli.rs`:

  - `a_clean_folder_answers_as_head`: for `defs`, `dupes`, `show T`, `lineage T`, `changes T`, `origin T`, `copies T`, each with `--json`: the answer `--at WORKTREE`, with `base`, `held` and `broken` removed and `WORKTREE` put back to HEAD's id, equals the answer `--at HEAD`. `changed --json` has no item.
  - `changed_with_no_revision_is_head_against_the_folder`: one function renamed in the folder; `changed --json` equals `changed HEAD WORKTREE --json`, has one item with `change` `moved` and the old address in `from`, and `target` is `HEAD..WORKTREE`.
  - `the_folder_answers_as_the_commit_it_becomes`: the folder edited (a rename, a move, an addition, a body edit); `changed HEAD WORKTREE --json` items and `defs --at WORKTREE --json` definitions are recorded; after `git add -A` and a commit, `changed HEAD~1 HEAD --json` items and `defs --json` definitions equal them.
  - `lineage_ends_with_the_step_not_committed`: after the rename, `lineage NEW --at WORKTREE --json`: the last event is `renamed`, its `commit` is `WORKTREE`, its `time` is `null`, its `from` the old address; the events before it equal those of `lineage OLD --at HEAD --json`. In text the last line holds `not committed`.
  - `a_new_definition_keeps_its_lineage_id_between_commands`: a function added; `lineage` of it twice, with an unrelated file edited in between: the same `lineage`.
  - `an_open_bracket_deletes_nothing`: an open bracket written into the second of three functions of a file, and the first function's body edited; `changed --json` has no item, `held` is that path, `complete` is false; `defs --at WORKTREE` gives the file's definitions as HEAD has them. Once the bracket is closed, `changed` has the one `body_changed` item and `complete` is true.
  - `a_new_broken_file_is_listed_as_broken`.
  - `diff_at_the_folder_asks_no_dependency_half`: `diff HEAD WORKTREE` with an indexer set that would fail if run; exit 0, the first line as given above, the lists those of `diff HEAD WORKTREE --no-deps` on a commit of the same content.
  - `show_at_the_folder_has_no_dependency_part`, and `--deps` refused with the message above.
  - `show_has_a_lineage_only_when_the_history_is_stored`: in a fresh store `show T --at WORKTREE --json` has `"lineage": null`; after `leyline index` it has the lineage `show T --at HEAD` has.
  - `a_repository_with_no_commits_fails_as_today`: `defs --at WORKTREE` in a repository with no commit gives the message `defs --at HEAD` gives there.
  - `worktree_is_refused_where_it_is_not_read`: the four forms of the table's last row, each exit 1 with the message.
  - `a_ref_named_worktree_is_reached_by_its_long_name`: a branch `WORKTREE`; `--at refs/heads/WORKTREE` reads the branch, `--at WORKTREE` the folder.
  - `an_answer_about_a_commit_has_no_new_key`: with the folder dirty, each command's `--json` at HEAD has none of `base`, `held`, `broken`, and equals its output with the folder clean.
  - `a_question_about_the_folder_writes_nothing_into_it`: after every command above, `git status --porcelain` of the folder is what it was before, and `git count-objects -v` reports the same objects.
  - `the_same_folder_gives_the_same_bytes`: `changed --json` and `defs --at WORKTREE --json` twice, and with `RAYON_NUM_THREADS=1`; equal bytes.

- [ ] **Step 2: Run them.** Expected: each fails with `unknown revision: WORKTREE`, or at clap for `changed` with no argument. Record how each failed.

- [ ] **Step 3: Implement.** `Env::resolve` replaces `env.repo.resolve` where the table accepts the folder; the refusing places check the word first. The id shown and the three keys come from `Env::shown` and `Env::folder_keys` in every renderer.

- [ ] **Step 4: Run the tests of step 1.** Expected: all pass.

- [ ] **Step 5: The documents.** `docs/json.md`: a section "The working folder" saying what `WORKTREE` is, where it is accepted, the three keys, the `commit` and `time` of the last step, that a new definition's lineage id is not the one it will have once committed, and each command's difference from the table; the headings of the commands gain `WORKTREE` where it applies. `README.md`: one short example of `changed` with no revision, taken from real output, tested as the readme's other examples are.

- [ ] **Step 6: Check and commit.**

```bash
git add -A && git commit -m "cli: WORKTREE names the working folder"
```

---

### Task 4: Dependency questions at the folder

**Files:**
- Modify: `crates/leyline-cli/src/question.rs`, `answer.rs`, `render.rs`; `docs/json.md`
- Test: `crates/leyline-cli/tests/folder_questions.rs`

**Interfaces:**
- Consumes: `Env::resolve`, `Env::shown`, `Env::folder_keys`; `semantic_diff`; the fake indexer of `leyline-testkit`, as `tests/questions.rs` uses it.
- Produces: the answer shape of `users`, `uses` and `reach` gains, at the folder only and after `broken`, the key `edited`: a sorted list of addresses.

How an answer at the folder is made (design, section 6):

1. HEAD's history and the folder's step are indexed; `semantic_diff(base, folder)` gives the pairs, and a definition in a file that does not differ continues the one at the same address.
2. The target is resolved among the folder's definitions. The question is asked of HEAD's half for the definition at HEAD it continues; HEAD's half is had as for `--at HEAD`.
3. Each address of the answer, of `remainder` and of `elsewhere` is written as it is in the folder; a definition the diff lists as removed is left out. A line in `remainder` is HEAD's.
4. **Edited** definitions: those the diff gives as `added`, or `changed` (`body_changed` or `identifiers_changed`), and every definition of a held file.
5. `edited` holds, for `users X`: the edited definitions that were users of `X` at HEAD, and those whose identifiers in the folder (`ParsedFile::identifiers`) include `X`'s own name at HEAD or in the folder; for a held file, every definition of it when the file's bytes on disk hold that name as a whole word. For `uses X`: `X` and the definitions inside it that are edited. For `reach A B`: the edited definitions on the chain for a `yes`, among those reached for a `no`.
6. A target with no definition at HEAD: the answer is empty (for `reach`, `no`), and the target is in `edited`.
7. `complete` is false when `edited`, `held` or `broken` is not empty. `notes` gains `answered from the dependency half of HEAD`.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-cli/tests/folder_questions.rs`, on a planted package whose HEAD has `a.py:f`, `b.py:g` calling `f`, `c.py:h` calling `g`, and `d.py:k` calling nothing, with a fake indexer serving HEAD's index:

  - `a_clean_folder_answers_as_head`: `users f`, `uses g`, `reach h f` with `--at WORKTREE --json` equal `--at HEAD` but for the revision's name, the folder's keys, an empty `edited` and the note.
  - `an_edited_user_is_not_settled`: `g`'s body edited, still calling `f`; `users f --at WORKTREE`: `answer` holds `b.py:g`, `edited` is `["b.py:g"]`, `complete` is false.
  - `an_edit_that_does_not_write_the_name_is_settled`: `k`'s body edited, not naming `f`; `users f`: `edited` is empty and `complete` is what it is at HEAD.
  - `an_edit_that_writes_the_name_is_not_settled`: `k` edited to call `f`; `users f`: `answer` is HEAD's, `edited` is `["d.py:k"]`.
  - `a_renamed_user_is_carried`: `g` renamed `g2`, nothing else; `users f`: `answer` holds `b.py:g2`, `edited` is empty.
  - `a_removed_user_is_left_out`: `b.py` deleted; `users f`: `answer` is empty.
  - `a_renamed_target_is_asked_at_head`: `f` renamed `f2` and `g` updated to call `f2`; `users f2 --at WORKTREE`: `answer` holds `b.py:g`; `g` is not in `edited` (its references alone were updated).
  - `a_new_target_answers_empty_and_not_complete`: `a.py:n` added; `users n`: `answer` empty, `edited` holds `a.py:n`, `complete` false.
  - `uses_of_an_edited_target_is_not_settled`, and `reach_through_an_edited_definition_is_not_settled`: `reach h f` with `g` edited: `yes`, `edited` is `["b.py:g"]`, `complete` false.
  - `a_held_file_that_writes_the_name_counts`: an open bracket in `d.py` and the text `f(` added to it; `users f`: every definition of `d.py` is in `edited`.
  - `the_indexer_is_asked_of_head_only`: with the half not stored, `users f --at WORKTREE` runs the fake indexer once, on HEAD's tree; a second question runs it not at all.

- [ ] **Step 2: Run them.** Expected: each fails, since a question at the folder reaches `tree_id` and gets `the working folder has no tree`.

- [ ] **Step 3: Implement** in `question.rs`, as the seven points above.

- [ ] **Step 4: Run the tests of step 1.** Expected: all pass.

- [ ] **Step 5: `docs/json.md`.** In the section of task 3: how a dependency question is answered at the folder, `edited`, and the note.

- [ ] **Step 6: Check and commit.**

```bash
git add -A && git commit -m "cli: users, uses and reach answer for the folder from HEAD's half"
```

---

### Task 5: The bars on real histories

**Files:**
- Create: `crates/leyline-cli/tests/folder_corpus.rs`
- Modify: `.github/workflows/ci.yml` (the `corpus` job runs it)

**Interfaces:**
- Consumes: the commands of tasks 3 and 4; the corpora and pinned commits of `tests/common/corpora.rs`.

- [ ] **Step 1: Write the tests**, each `#[ignore]`, on httpx and on the corpus of the engine's own history, in a clone of the corpus made under `target/` (a local clone with no checkout; the corpus itself is never written):

  - `a_clean_folder_answers_as_head_on_the_corpora`: the pinned commit checked out; `defs --at WORKTREE --json` equals `defs --at HEAD --json` but for the revision's name and the three keys; `changed --json` has no item; for the first twenty definitions by address, `lineage --at WORKTREE --json` likewise.
  - `the_folder_answers_as_the_commit_it_becomes_on_the_corpora`: for the fifty commits before the pinned one on its first-parent line, merges left out and counted: the commit checked out, `git reset --soft` to its parent; then the items of `changed HEAD WORKTREE --json` equal those of `changed PARENT COMMIT --json`, the definitions of `defs --at WORKTREE --json` those of `defs --at COMMIT --json`, and for each changed definition the events of `lineage --at WORKTREE --json` those of `lineage --at COMMIT --json` but for the last step's `commit` and `time` and the id of a lineage the commit created. A commit with a file held or broken is counted and left out. The test prints how many commits it compared, and fails if fewer than forty.
  - `the_folder_is_deterministic_on_the_corpora`: on the last of those, `changed --json` and `defs --at WORKTREE --json` twice and with one thread; equal bytes.

- [ ] **Step 2: Run them.** `cargo test --offline --release -p sorcerer-leyline --test folder_corpus -- --ignored --nocapture`. Expected: all pass; record the counts printed. A difference is a fault to report, not a test to loosen.

- [ ] **Step 3: CI.** Add the same command as a step of the `corpus` job, after the step that runs `--test corpus`, with a comment saying what it holds.

- [ ] **Step 4: Check and commit.**

```bash
git add -A && git commit -m "tests: the working folder against real histories"
```

---

## After the tasks

The controller's, in this order:

1. The review of the branch, on the most capable model, against this plan and the design.
2. The code is frozen and tagged `frozen-working-folder` (local; not pushed). Then, once:
   - httpx, Olifant, Django and the engine's own history indexed from nothing: every event as before this branch.
   - The ignored corpus tests and the tests with the real indexer give what they gave on `main`.
   - **Bar 7:** on Django, with five files edited, the time of `changed HEAD WORKTREE` and of `defs --at WORKTREE`, beside `changed HEAD~1 HEAD` and `defs --at HEAD`, each cold and warm.
   - With the real indexer, on httpx: one edited user, `users` of its target at the folder, read by hand against the design's section 6.
3. The outcome, `docs/plans/2026-12-11-working-folder-outcome.md`; an entry in `docs/decisions.md`; the design's status line.

## Rulings made in this plan

Each is the planner's, and the owner's to reverse.

1. **Two seams, not a second reading path.** `Repo` answers for a made-up commit and the store holds one record in memory, so every function that reads a commit reads the folder unchanged. Cost if wrong: the seams are in two central types, and a fault there touches every command; the tests that a commit is read as before are the guard.
2. **The folder's id is a function of HEAD alone,** so that a new definition's lineage id holds from one command to the next. Nothing is stored under it. Cost if wrong: none found.
3. **Only language files are listed and hashed.** `changed_paths` for the folder therefore leaves out other files, which it lists for a commit; nothing that reads it uses them but to leave changed files out of the search for a copy's source. Cost if wrong: a later reader of `changed_paths` that wants every path.
4. **A broken file is found by parsing every changed file when the folder is listed,** and parsed again by the step. Cost if wrong: a second parse of a handful of files; bar 7 measures it.
5. **Every file HEAD has is read and hashed at each command,** with no use of git's index to skip unchanged ones. Cost if wrong: bar 7 shows it, and the index can be read later without changing an answer.
6. **The messages and the two fixed lines of text** are the planner's wording.
7. **`show`'s dependency part says `unavailable`** with its own reason, in the shape it already has when the half is not stored. Cost if wrong: one reason string.
8. **The corpus test takes fifty commits on the first-parent line and needs forty compared.** Cost if wrong: a number.
