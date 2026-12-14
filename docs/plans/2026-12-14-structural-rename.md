# A First Structural Update, Rename: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `leyline rename TARGET NEW` rewrites a definition's name and every reference the index settled, in the working folder, after checking its own result twice; it lists what it did not update; no answer about a commit changes.

**Architecture:** The edits are byte ranges taken from HEAD's index, which is made to keep two things it drops today: the occurrences that define a symbol, and the relations that say which method implements which. Both checks run on HEAD's tree with the edits laid over: the read-back calls the matcher, a pure function, on the edited files; the second runs the indexer once on an export of the edited tree and compares the two indexes place by place. Only then are files written. No history is indexed and the lineage store is not touched.

**Tech Stack:** Rust, the existing crates. No new crate is expected.

**Spec:** `docs/design/2026-12-11-structural-rename.md` ("the design"), approved by the owner on 14 December 2026. The probe it rests on is `spikes/2026-12-rename-probe/`.

## Global Constraints

- **No answer about a commit changes.** No file under `crates/leyline-cli/tests/corpus-expected/` changes and no existing test's expected output changes. If one fails, stop and report which and why.
- **One pinned value moves, once:** `POSITIONS_VERSION` goes from 2 to 3 in task 1. Nothing else pinned is edited: not `PLACES_VERSION`, `MEANING_VERSION`, `EVENTS_VERSION`, a normalisation version, a hash, a count or a fingerprint. `languages/*/language.toml` and `languages/*/tags.scm` do not change (their bytes are in each language's fingerprint); new language data goes in `languages/python/deps.toml`.
- Nothing under `crates/leyline-history/src/matching/` changes, nor `params.rs`, nor `lineage/`.
- **The command indexes no history and writes nothing into the lineage store.** It may store HEAD's index in the dependency file, as `users` does.
- **Nothing is written in the working folder before both checks pass**, and then only the files that hold an edit. No backup or temporary file is left there.
- **Every edit replaces exactly the bytes of the old name with the bytes of the new name.** The code asserts it of each range before the edit is used; a range whose bytes are anything else is never edited.
- **The same tree and the same request give the same edits and the same output, byte for byte.** Every list is sorted by path, then by position.
- **Exit statuses** are exactly: 0, written and the three lists empty; 3, written and a list not empty; 1, refused or a check failed, nothing written, and (as today) the indexer not installed or the index not to be had; 2, as today: a target that is not one definition, a language with no indexer, wrong usage. `--dry-run` gives the status the run would have given.
- No language name in any file under `crates/*/src` but `registry.rs`, and no literal there that stands for one language's convention (`__all__`, a leading or trailing underscore); `scripts/check-language-neutral.sh` must pass.
- No test and no builder runs the real indexer, `npm`, `npx` or any installer, and no ignored test but those a task names. `cargo` fetches nothing: build with `--offline`. If a crate that is not in the lock file is needed, stop and report.
- Tests that plant a repository isolate the user's git configuration, as `leyline-testkit` already does.
- Documents and comments contain no personal names.
- Each commit leaves `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `scripts/check-language-neutral.sh` and `cargo test --workspace --no-fail-fast` passing; the whole output of the last is written to a file and its totals reported.
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **A reference left unchanged and not listed.** The name in an import clause with an alias, a property's second definition and its decorator, a second assignment to a constant, an occurrence in a stub, a use in an uncommitted file. Tests: task 4's `every_occurrence_of_the_target_is_an_edit` and its siblings, task 6's lists.
2. **A byte changed that is not the name.** A use written under an alias, a class written where its `__init__` is the target, a line with characters outside ASCII before the name (columns are UTF-16 units). Tests: task 4's `an_edit_is_only_ever_the_old_name`, `a_name_after_wide_characters`.
3. **Written before checked, or written in part.** Tests: task 8's `nothing_is_written_when_a_check_fails`, `a_failed_move_puts_the_files_back`.
4. **A clash that passes.** A local of the new name capturing a use, the new name answering for another definition's use, a new override. Tests: task 7's three cases.
5. **A commit's answer changed by what the index now keeps.** Tests: task 1's `a_commit_is_read_as_before`; the whole suite's expected files.

---

### Task 1: The index keeps definitions and relations

**Files:**
- Modify: `crates/leyline-deps/src/index.rs`, `positions.rs`, `entry.rs`, `tree.rs`, `lib.rs`, `testing.rs`
- Modify: `docs/store.md` (the `positions` table: what a row now holds, the version)
- Test: unit tests beside each, `crates/leyline-deps/tests/` where the crate's tests of `deps_at` live

**Interfaces:**
- Consumes: `read_scip`, `positions`, `Entry`, `half`, `keyed`.
- Produces:

```rust
// index.rs: `Index` gains
/// Each relation the index marks as an implementation: `symbol` implements `of`.
pub relations: Vec<Relation>,
pub struct Relation { pub symbol: String, pub of: String }

// positions.rs
pub const POSITIONS_VERSION: u32 = 3;
// `Positions` gains two fields; `files` and `off_leaf` are as today.
/// The occurrences that define their symbol, in the form of `files`.
pub definitions: Vec<FilePositions>,
/// Sorted, without duplicates.
pub implements: Vec<Implements>,
/// The symbol defined at `from` implements `to`, which is `Defined` or `Outside`.
pub struct Implements { pub from: Vec<Place>, pub to: What }

// tree.rs
pub struct TreePositions {
    pub indexer: IndexerId,
    pub positions: Positions,
    /// Every file the indexer was not shown, as recorded.
    pub not_covered: Vec<NotCovered>,
}
/// What the index says of `commit`'s tree: stored, or from a run when `ask` allows.
pub fn positions_at<D: DepsStore>(repo: &Repo, deps: &mut D, dir: &Path, commit: &CommitId,
    language: &'static Language, options: &Options, ask: &Ask)
    -> Result<Result<TreePositions, Unavailable>, Error>;

// testing.rs: `FakeIndex` gains
pub fn define(self, at: At, address: &str) -> Self;            // a defining occurrence that is no definition's own name
pub fn implements(self, address: &str, of: &str) -> Self;       // both addresses of the tree
pub fn implements_outside(self, address: &str, descriptors: &str) -> Self;
```

A relation whose `symbol` is a local, a module or not defined in the tree is dropped. `Entry` encodes the two new fields behind a new version byte.

- [ ] **Step 1: Write the failing tests.**
  - `read_scip_reads_implementations`: an index built with one implementation relation and one relation that is not an implementation; `relations` holds the first only.
  - `positions_keep_definitions_and_relations`: a `FakeIndex` with `define` and both kinds of `implements`; `definitions` holds the defining occurrences with their ranges, `implements` holds one `Defined` and one `Outside`, sorted.
  - `an_entry_reads_what_it_wrote` (extend the existing round-trip test) with both fields filled.
  - `positions_at_gives_the_stored_row_and_runs_once`: asked twice, the indexer ran once; `not_covered` is the recorded list.
  - `a_commit_is_read_as_before`: for the fixture the crate's `deps_at` tests use, `deps_at` gives the same `TreeDeps` (graph, meanings, files) with and without relations and extra definitions in the index.
- [ ] **Step 2: Run them; expect failures** to compile (`relations`, `definitions`, `implements`, `positions_at` do not exist).
- [ ] **Step 3: Implement.** `positions()` fills the new fields; the filter that drops defining occurrences from `files` stays. `POSITIONS_VERSION = 3`.
- [ ] **Step 4: Run the suite.** Every existing test passes unchanged, but for tests that construct `Positions` or `Index` by hand, which gain the new fields empty.
- [ ] **Step 5: Document** the row's new content and version in `docs/store.md`. Commit.

---

### Task 2: The indexer on an edited tree

**Files:**
- Modify: `crates/leyline-deps/src/tree.rs`, `lib.rs`; `crates/leyline-testkit/src/` (the stand-in indexer)
- Test: the crate's tests that run the stand-in indexer

**Interfaces:**
- Consumes: `keyed`, `run_once`'s export, `write_files`, `runner::run`, `read_scip`, `positions`.
- Produces:

```rust
/// What the indexer says of `commit`'s tree with `edits` laid over: each path of
/// `edits` holds these bytes instead of the commit's. `left_out` is left out from the
/// start, with what the ignore set and `ask.leave_out` leave out. The indexer runs
/// once: a run that fails, or that names a file it could not analyse, is the
/// `Unavailable` of that failure. Nothing is stored and no failure is remembered.
pub fn positions_edited(repo: &Repo, dir: &Path, commit: &CommitId,
    language: &'static Language, options: &Options, ask: &Ask,
    edits: &BTreeMap<String, Vec<u8>>, left_out: &[NotCovered])
    -> Result<Result<Positions, Unavailable>, Error>;
```

It holds the tree's lock while it runs, uses directories of its own under `dir` (not the names a commit's run uses) and removes them afterwards. A path of `edits` that the export does not hold is an error. Byte ranges are computed against the edited bytes.

The stand-in indexer must be able to give an edited tree an index of its own: `sorcerer_leyline_testkit` gains a way for a test to name the index the stand-in gives when it is run on an edited tree, and the test helpers of the command's crate a `History::fake_edited(key, index)`. How the stand-in tells the two runs apart is the builder's; no variable or file may be needed that the real indexer would see.

- [ ] **Step 1: Write the failing tests.**
  - `an_edited_tree_is_indexed_with_its_own_bytes`: one file edited; the positions given are the edited index's, with ranges into the new bytes.
  - `a_file_left_out_is_not_exported`: `left_out` names a file; the stand-in's log shows it was not in the export.
  - `nothing_is_stored_for_an_edited_tree`: afterwards the dependency file has no new row, and `positions_at` for the commit still gives the commit's.
  - `a_failed_run_is_not_remembered`: the picky stand-in fails naming a file; the result is `Unavailable`, the indexer ran once, and a second call runs it again.
  - `the_directories_are_removed`, also after a failure.
- [ ] **Step 2: Run; expect** `positions_edited` not found.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the suite. Commit.**

---

### Task 3: Language data for export lists, the names a language calls, and a module's bindings

**Files:**
- Modify: `languages/python/deps.toml`; `crates/leyline-deps/src/config.rs`, `lib.rs`, and the module that resolves a module's exports (`exports.rs`); `crates/leyline-lang/src/parsed.rs`
- Test: `crates/leyline-cli/tests/language_data.rs`, unit tests beside the code

**Interfaces:**
- Produces:

```rust
// parsed.rs
/// The byte range of the text of each node that `query` captures as `entry`, in source
/// order. `query` is a tree-sitter query of the file's grammar.
pub fn captured(&self, query: &str, capture: &str) -> Result<Vec<Range<usize>>, OverBudget>;

// config.rs: `DepsConfig` gains, both optional
/// A query whose capture `entry` is the text of each entry of a module's export list.
pub exports: Option<String>,
/// A name that starts with `prefix` and ends with `suffix` is called by the language.
pub called: Option<Affixes>,
pub struct Affixes { pub prefix: String, pub suffix: String }
impl DepsConfig { pub fn calls(&self, name: &str) -> bool; }

// lib.rs
/// The definitions the top level of `deps.files[file]` binds `text` to: a member of its
/// own, a name it imports, or a name a star import brings. Empty when it binds none or
/// the engine cannot tell.
pub fn top_level_binding(deps: &TreeDeps, file: usize, text: &str) -> Vec<DefId>;
```

In `deps.toml`, with a comment for each as the file's other keys have: `called = { prefix = "__", suffix = "__" }`, and `exports`, a query that captures as `entry` the content of each string that is an element of a list or tuple assigned, or added with `+=`, to `__all__` by a statement at the top of the module. An entry built any other way (`__all__ + other`, `.append`) is not captured. Adjust the query to the grammar until the tests pass.

- [ ] **Step 1: Write the failing tests.**
  - `export_entries_are_found`: a module with `__all__ = ["a", "b"]`, `__all__ += ("c",)`, a list of the same name inside a function, a list assigned to another name, and `__all__ = base + ["d"]`; the entries are `a`, `b`, `c` with ranges inside the quotes.
  - `a_name_the_language_calls`: `__init__` and `__all__` are, `_private`, `__mangled` and `run` are not.
  - `a_top_level_binding_follows_imports_and_stars`: own member; `from .m import f`; `from .m import *` where `m` defines `f`; a name bound twice gives the last; a name not bound gives nothing.
  - `every_language_with_deps_data_parses` still passes (extend it for the two keys).
- [ ] **Step 2: Run; expect** the three functions not found.
- [ ] **Step 3: Implement.** `top_level_binding` reuses what the graph's star resolution already computes; it adds no second resolver.
- [ ] **Step 4: Run the suite.** The key of a cached index moves with `deps.toml`, as task 1 already moved it. **Commit.**

---

### Task 4: `rename --dry-run`: the target, the refusals, the edits

**Files:**
- Create: `crates/leyline-cli/src/rename.rs`, `crates/leyline-cli/src/rename/edits.rs`
- Modify: `crates/leyline-cli/src/main.rs` (`Command::Rename`, its arm)
- Test: `crates/leyline-cli/tests/rename.rs`

**Interfaces:**
- Consumes: `positions_at`, `deps_at`, `top_level_binding`, `DepsConfig::{calls, exports}`, `ParsedFile::{own_name_ranges, import_statements, captured, owner_of}`, `question::find`'s rule for a target, `Folder::read`.
- Produces:

```rust
// main.rs
/// Rename a definition and every reference to it that the index settled, in the
/// working folder, and list what was not updated.
Rename { target: String, new: String, #[arg(long)] dry_run: bool, #[arg(long)] json: bool }

// rename/edits.rs
/// One place to rewrite: `range` of `path` at HEAD, whose bytes are the old name.
pub struct Edit { pub path: String, pub range: Range<usize>, pub kind: EditKind }
pub enum EditKind { OwnName, Use, Import, Alias, Export }
/// Every edit of a rename, sorted by path then start, none overlapping; and why not.
pub fn edits(/* HEAD's files, positions, deps, the target, the two names */) -> Result<Vec<Edit>, Refusal>;
pub enum Refusal { /* one variant per refusal below, each carrying what the message names */ }
```

Until task 8, `rename` without `--dry-run` fails with status 1 and `leyline: rename writes nothing yet: pass --dry-run`. The dry run prints, in text and with `--json`, the target, the edits by definition (the address of the definition that holds each, and how many), and the files; task 6 adds the lists.

The rules, each from the design's decisions 1, 2, 4 and 5:

- The target is found among HEAD's definitions as `users` finds one; all definitions that share its address are the target. A module, or a definition that is no function, class, constant or method, is refused.
- `NEW` must be an identifier by the rule `unicode-ident` gives and differ from the old name. Either name being one the language calls is refused.
- A method is refused with `methods are renamed with their family: not built yet` until task 5.
- A stub beside the target's file (the same path with the extension of a file the indexer is shown and the engine does not read) is refused.
- The edits: each own-name range of the target; each occurrence in `positions.files` and `positions.definitions` whose `What::Defined` places include an own-name range of the target and whose bytes are the old name; for an occurrence that covers an import clause with an alias, the last leaf of the clause's path when its bytes are the old name, and the alias leaf too when its bytes are the old name; each export entry whose text is the old name in a file where `top_level_binding` of the old name gives exactly the target's definitions.
- An occurrence of the target in a file the engine does not read is not an edit (task 6 lists it).
- Refused before any edit is used: a file that holds an edit differs from HEAD in the folder, or is missing (every such file is named); the new name is the own name of another definition in the target's container; the target is at a module's top and `top_level_binding` of the new name there is not empty; a file that holds an edit has an import statement with a leaf spelled as the new name.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-cli/tests/rename.rs`, each on a scripted repository with a `FakeIndex`, run with `--dry-run --json`:
  - `every_occurrence_of_the_target_is_an_edit`: a function with a use in its own file, a use in another file, `from a import f`, and a use reached as `pkg.f`; the edits are those five places.
  - `an_alias_is_kept`: `from a import f as g` and a use `g()`; one edit, inside the clause; `g` untouched.
  - `an_alias_spelled_as_the_old_name_is_renamed`: `from a import f as f`; both leaves are edits.
  - `a_property_is_renamed_with_its_second_definition`: both definitions, the decorator, a use.
  - `a_constant_assigned_again_is_renamed_everywhere`: `X = 1`, `X += 1` at the top, `global X; X = 2` in a function.
  - `an_export_entry_is_an_edit_where_the_module_binds_the_name`: the target's own module, a package that imports it plainly, a package that imports it through a star; and `an_export_entry_elsewhere_is_not`: a module whose `f` is its own.
  - `an_edit_is_only_ever_the_old_name`: the index puts the target on a use written under an alias, and on a class written where its `__init__` is the target; neither is an edit.
  - `a_name_after_wide_characters`: a use on a line that holds an astral character before it; the edit's range is the name's bytes.
  - `the_same_request_gives_the_same_bytes`: run twice, and with one thread.
  - One test for each refusal above, asserting status 1 and what the message names; `several_candidates_are_listed` and `no_such_definition`, status 2.
  - `a_dry_run_writes_nothing`: the folder's files and the lineage store are byte for byte what they were, and `git status` is clean.
- [ ] **Step 2: Run; expect** `rename` to be an unknown subcommand.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the suite. Commit.**

---

### Task 4b: Names the engine itself settled on the target

Added in the build, after task 4. The design (decision 2) takes edits from the index's
occurrences. On real code that leaves out a whole class of references: a name the
index says nothing at, which the engine resolves itself by looking the name up in what
a module's top level binds, star imports included (`docs/design/2026-11-17-star-reexports.md`,
6.2; counted in `DefNames::recovered`). `tests/x.py` writing `httpx.Client`, where
`httpx/__init__.py` holds `from ._client import *`, is one. `users` lists such a test
as a user; `rename --dry-run` as built in task 4 gives it no edit, it is in no list,
and neither check would see it.

**Files:**
- Modify: `crates/leyline-cli/src/rename/edits.rs`, `crates/leyline-cli/src/rename.rs`
- Test: `crates/leyline-cli/tests/rename.rs`

**Interfaces:**
- Consumes: the graph of HEAD's tree that `deps_at` gives (`TreeDeps::graph`:
  `Graph::defs`, each definition's `DefNames { written, hidden, hidden_at, turned_away, .. }`,
  `Use::Defs(Vec<DefId>)`), task 4's `Edit`, `EditKind`, `edits`.
- Produces: `EditKind` gains no variant: such an edit is a `Use`. `edits` gives them
  with the rest, sorted and without overlap as before.

Rules:

- **A name the engine settled on the target is an edit.** For every definition of the
  tree, every name of it (written or hidden) whose `Use` is `Defs` holding a definition
  of the target, and whose bytes are the old name, is an edit of kind `Use`, unless the
  index rule of task 4 already gives an edit at that range. The single place that
  asserts "these bytes are the old name" covers these too.
- **A name the engine turned away is not an edit.** Where the index gives the target at
  a range but the engine's graph has that name as turned away (`DefNames::turned_away`
  holding that range) or otherwise not as `Defs` holding the target, the range is not
  an edit: the engine does not count it a use, `users` already lists it among the
  places not settled, and task 6 will list it. This applies to names inside
  definitions that the graph covers; the index rule stays as built for what the graph
  does not cover: the target's own names, an occurrence that defines, the names of
  import statements (`Use::Binds`), the alias rule, export entries.
- Nothing else of task 4 changes: the refusals, the JSON keys and their order, the
  statuses. The refusal for a file that differs from HEAD applies to a file that holds
  one of these edits as to any other.

- [ ] **Step 1: Write the failing tests**, through the one helper every test uses:
  - `a_name_the_engine_settled_through_a_star_import_is_an_edit`: `pkg/_a.py` defines
    `f` and has `f` in its export list; `pkg/__init__.py` holds `from ._a import *`;
    `tests/test_a.py` holds `import pkg` and a function that calls `pkg.f()`. The index
    has no occurrence at that `f` (as the real indexer has none). The edits hold the
    place in `tests/test_a.py`, under the test function's address, beside the own name
    and the export entry.
  - `a_bare_name_brought_by_a_star_import_is_an_edit`: a module holds `from pkg._a
    import *` and calls `f()`; the index says that `f` is a module's symbol or nothing,
    as the second kind of 6.2 has it; the place is an edit.
  - `a_name_the_engine_turned_away_is_not_an_edit`: the index gives the target at a
    name the engine turns away (build the case from one of the existing tests of
    `turned_away` in `crates/leyline-deps/tests/`); it is not among the edits.
  - `a_name_settled_on_the_target_and_another_definition_is_an_edit`: the engine's
    lookup gives the target and a definition of another address under the same text;
    the place is an edit (the second check, in task 7, is what refuses such a rename
    when the edit changes what the name refers to). Say in the report what the dry run
    gives for it.
  - `the_same_request_gives_the_same_bytes` still passes with such edits present
    (extend its tree).
- [ ] **Step 2: Run; expect** the first two to fail: the places are missing.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the suite. Commit.**

---

### Task 5: Methods: the family

**Files:**
- Create: `crates/leyline-cli/src/rename/family.rs`
- Modify: `rename.rs`, `rename/edits.rs`
- Test: `crates/leyline-cli/tests/rename.rs`

**Interfaces:**
- Consumes: `Positions::implements`, task 4's `edits`.
- Produces:

```rust
/// The methods renamed with `target`: itself, what it implements, what implements it,
/// and so on until nothing is added; sorted by address. Or why it cannot be had.
pub fn family(/* positions, deps, the target */) -> Result<Vec<DefId>, Refusal>;
```

Rules, from the design's decision 3:

- A member that implements a symbol outside the repository refuses the rename, naming that symbol.
- (Replaced in the build; see the design's "Amended in the build".) For each class that holds a member, and each class of the repository above it, each base it names must be known: the name it designates (the last name of a dotted path; for a subscript, the same of what is subscripted), read as the engine's graph has it, is settled outside the repository or on classes of the repository. No class-to-base relation is asked for. A keyword argument is not a base. A base that fails this refuses the rename, naming the class, the base and the member it stands above.
- The edits of a family are the edits of each member, as task 4 computes them for one target. The clash rule about the container applies to each member's class.
- The dry run names each member.

How a class's list of bases is read from the parsed file is the builder's; it adds nothing to `language.toml` or `tags.scm`.

- [ ] **Step 1: Write the failing tests.**
  - `a_method_is_renamed_with_what_it_overrides_and_what_overrides_it`: `Base.run`, `Child(Base).run`, `Other(Base).run`, each with a use; asked of `Child.run`, the family is the three and every use is an edit.
  - `a_method_no_one_overrides_is_renamed_alone`.
  - `a_family_that_reaches_outside_is_refused`: `implements_outside`; the message names the outside symbol.
  - `a_method_beside_a_library_base_that_it_does_not_implement_is_renamed`.
  - `a_base_that_is_not_settled_refuses`: the base's name has no occurrence in the index; the message names the class and the base.
  - `a_call_on_an_unknown_value_is_not_an_edit`: `thing.run()` with no occurrence.
  - `the_new_name_in_a_members_class_refuses`.
- [ ] **Step 2: Run; expect** the "not built yet" refusal.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the suite. Commit.**

---

### Task 6: What was not updated: the three lists

**Files:**
- Create: `crates/leyline-cli/src/rename/lists.rs`, `crates/leyline-cli/src/rename/report.rs`
- Modify: `rename.rs`
- Test: `crates/leyline-cli/tests/rename.rs`

**Interfaces:**
- Consumes: `users` of `leyline-deps` for each member of the target (its `remainder`), `places_at`, `Folder::read`, `Repo::files_at`.
- Produces: the report's text and JSON, with keys in this order: `target`, `new`, `family`, `edits` (by definition: `address`, `places`), `files`, `exports`, `not_settled`, `mentions`, `files_not_read`, `written` (false until task 8), and task 7's keys after them.

The lists, from the design's decisions 4 and 8:

1. `not_settled`: each place `users` gives as not settled for a member of the target, with its definition, line, text and reason; then, for each file of the language that the folder holds changed or new, each identifier leaf spelled as the old name or as the new one, with its line and the reason `not committed`; a held or broken file that holds either word is one item with no line.
2. `mentions`: in each file of the language at HEAD, each whole-word hit of the old name that is no identifier leaf (a string, a comment), but for an export entry that is an edit; and in every other file of HEAD's tree that is text and within the size limit, each whole-word hit; each with path and line. A file with a NUL byte in its first 8,000 bytes is not text.
3. `files_not_read`: the language's files the engine did not read and those the indexer did not analyse, each with its reason; and each file the engine does not read in which the index has an occurrence of the target (a stub), with the reason `an occurrence of the target, in a file that is not read`.

In text each list is headed by its count and given whole.

- [ ] **Step 1: Write the failing tests**, one per kind of item above (eleven), each asserting the item and that nothing else is in its list; `the_lists_are_sorted`; `an_export_entry_that_is_an_edit_is_not_a_mention`; `a_binary_file_is_not_searched`.
- [ ] **Step 2: Run; expect** the keys to be missing.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the suite. Commit.**

---

### Task 7a: The engine's reading of an edited tree

Added in the build, with task 4b. The second check must compare not only what the
indexer says but what the engine makes of it, since some edits are at names the engine
settled itself.

**Files:**
- Modify: `crates/leyline-deps/src/tree.rs`, `lib.rs`
- Test: `crates/leyline-deps/tests/tree.rs`

**Interfaces:**
- Consumes: task 2's `positions_edited`, and the private `derive` that makes a commit's
  graph from its positions.
- Produces, in place of `positions_edited` (same arguments, same rules: one run,
  nothing stored, nothing remembered, its own directories, removed afterwards):

```rust
/// What the indexer says of a commit's tree with edits laid over, and the graph the
/// engine derives from it as it derives a commit's.
pub struct Edited { pub positions: Positions, pub graph: Graph }
pub fn edited_tree<D: DepsStore>(repo: &Repo, deps: &mut D, dir: &Path, commit: &CommitId,
    language: &'static Language, options: &Options, ask: &Ask,
    edits: &BTreeMap<String, Vec<u8>>, left_out: &[NotCovered])
    -> Result<Result<Edited, Unavailable>, Error>;
```

The graph is derived by the code that derives a commit's, from the same files of the
language: the edited bytes for an edited path, the commit's for every other. If the
store argument is not needed, leave it out. Nothing is written to the dependency file.

- [ ] **Step 1: Write the failing tests.**
  - `the_graph_of_an_edited_tree_is_that_of_the_commit_it_would_be`: a commit, edits to
    two files, and a second real commit that holds the edited text, given the same
    index; `edited_tree(...).graph` equals `deps_at` of the second commit's graph, and
    differs from the first commit's.
  - `no_edits_give_the_commits_graph`.
  - Task 2's five tests pass against `edited_tree`.
- [ ] **Step 2: Run; expect** `edited_tree` not found.
- [ ] **Step 3: Implement.** `positions_edited` goes; nothing else calls it.
- [ ] **Step 4: Run the suite. Commit.**

---

### Task 7: The two checks

**Files:**
- Create: `crates/leyline-cli/src/rename/check.rs`
- Modify: `rename.rs`, `rename/report.rs`
- Test: `crates/leyline-cli/tests/rename.rs`

**Interfaces:**
- Consumes: `sorcerer_leyline_history::{match_commit, Side, SideFile, Origin, EventDraft}`, `EventKind`, `edited_tree` and `Edited` (task 7a), task 4's `Edit`.
- Produces:

```rust
/// The edited bytes of each file that holds an edit.
pub fn apply(head: &BTreeMap<String, Vec<u8>>, edits: &[Edit], old: &str, new: &str) -> BTreeMap<String, Vec<u8>>;
/// The users that read as changed under the first exception, or the failure.
pub fn read_back(/* HEAD's parsed files, the edited ones, the edits, the target */) -> Result<Vec<String>, CheckFailure>;
pub fn indexed_again(head: &TreePositions, edited: &Positions, edits: &[Edit], old: &str, new: &str) -> Result<(), CheckFailure>;
/// Which check, and up to ten places with what was expected and what was found.
pub struct CheckFailure { /* … */ }
```

A failed check is status 1; the message says which check and names each place as `path:line`. The report gains `read_as_changed` (the addresses under the first exception). (Changed in the build: the time each check took is not in the report, since one request must give the same bytes twice; it is one line on the error stream, `checks: read back N s, indexed again N s`.) The dry run runs both checks.

**Read back.** `match_commit` on two sides that hold the files with an edit, HEAD's and the edited. The old side's lineages are made-up ids, distinct per definition; nothing is stored. It passes when:

- every new definition `Continues` an old one with no guess, and nothing is deleted;
- each definition of the target has the event `renamed`, and beside it at most `references_updated`;
- each definition inside a renamed class has `moved_with_parent`, and beside it at most `references_updated`;
- each other definition that holds an edit (by `owner_of` the edit's start) has exactly `references_updated`, or, under an exception, exactly `body_changed` or `identifiers_changed`: (a) at HEAD it holds an identifier leaf spelled as the old name that is not an edit, or one spelled as the new name; (b) it holds an edit of kind `Export`;
- every other definition has no event.

For each file with an `Export` edit, `captured` on the edited file must give the entries of HEAD's with the edited ones replaced.

**Indexed again.** `edited_tree` (task 7a) with the edits applied and `left_out` the files HEAD's run was not shown. HEAD's positions are carried through the edits: a range before an edit of its file stays, one after it moves by the difference of the names' lengths for each edit before it, an edited range takes the new name's length; places inside `What::Defined` and `Implements` likewise. The check passes when the carried positions equal the edited tree's: `files`, `definitions`, `implements` and `off_leaf`, with `What::Local` equal to any `What::Local`. An `Unavailable` from the run fails the check with its reason.

**Resolved again** (added in the build, part of the second check). The graph of the edited tree against HEAD's (`deps_at`). Definitions are paired by file and by index within the file, which the read-back has shown to be the same on both sides. For each pair, every name (written and hidden) of HEAD's definition, its range carried through the edits, is a name of the edited definition at that range with the same `Use`: `Defs` holding the pairs of the same definitions, compared as sets; `Local` a local, whatever its number; `Outside` the same text; `Text`, `Unresolved` and `Binds` the same. `turned_away` and `module_symbols` are the same under the pairing and the carrying, and no name is added. A difference fails the second check, naming up to ten places with what each name referred to before and after.

- [ ] **Step 1: Write the failing tests.** Each gives the edited tree its index with `History::fake_edited`:
  - `a_clean_rename_passes_both`: the index of the edited tree is HEAD's carried through.
  - `a_use_captured_by_a_local_fails`: in the edited index one edited use is `Local`.
  - `the_new_name_answering_for_another_fails`: a place that was unresolved at HEAD is defined at the target in the edited index.
  - `a_new_override_fails`: the edited index has one more `implements`.
  - `a_reference_that_no_longer_resolves_fails`: an occurrence HEAD's index had is gone.
  - `a_file_no_longer_analysed_fails`: the picky stand-in names a file on the edited tree.
  - `a_guessed_pair_fails_the_read_back`: a second definition with the target's body, so the matcher cannot be sure.
  - `a_user_with_an_unsettled_name_of_the_same_spelling_reads_as_changed`: passes, and `read_as_changed` names it; the same for a user that already wrote the new name.
  - `an_export_edit_reads_as_changed_and_passes`.
  - `a_class_is_renamed_with_its_members_carried`.
  - `a_recursive_function_passes`.
  - `a_name_the_engine_settled_is_checked_again`: task 4b's star-import tree; the rename passes, and the edit in the test file is among those written into the edited tree.
  - `a_name_that_refers_elsewhere_after_the_edit_fails`: a name the engine settled on the target and on a definition of another address; after the edit it refers to the target alone; the second check fails, naming the place.
  - `the_new_name_already_written_after_a_module_fails`: a file writes `pkg.NEW` at HEAD, unresolved; after the edit the engine settles it on the target; the second check fails.
  - `a_new_name_that_does_not_parse_fails`: the new name is a word the language keeps for itself (`class`); a check fails and nothing would be written.
  - `a_failed_check_names_its_places`, status 1.
- [ ] **Step 2: Run; expect** no `read_as_changed` key.
- [ ] **Step 3: Implement.** If the matcher reports an event these rules do not foresee for a rename that is right, stop and report it; do not widen the rules.
- [ ] **Step 4: Run the suite. Commit.**

---

### Task 8: Writing, exit statuses, documents

**Files:**
- Create: `crates/leyline-cli/src/rename/write.rs`
- Modify: `rename.rs`, `rename/report.rs`; `docs/json.md` (a section "rename"; the list of exit statuses), `README.md` (one example), `docs/design/2026-12-11-working-folder.md` is not edited
- Test: `crates/leyline-cli/tests/rename.rs`

**Interfaces:**
- Produces:

```rust
/// Writes each file of `contents` under `root`, all or none. `expected` holds the bytes
/// each file must still have. The failure names the file and says whether the others
/// were put back.
pub fn write_all(root: &Path, expected: &BTreeMap<String, Vec<u8>>, contents: &BTreeMap<String, Vec<u8>>) -> Result<(), WriteFailure>;
```

Each file is read again and compared with `expected` before anything is written; each new content goes to a temporary file in the same directory, opened so that an existing name is never followed or replaced, with the file's mode; when all are written each is renamed into place, in path order. If a rename fails, the files already in place are rewritten with `expected`, every temporary file is removed, and the failure says so. A path is never written through a link.

The statuses of the Global Constraints take effect; `written` is true after a write, and in a dry run says what the run would have done.

- [ ] **Step 1: Write the failing tests.**
  - `a_rename_is_written_and_reads_back_as_one`: after the command, `changed` (the working folder against HEAD) gives the target as moved from its old name and each user as `references_updated`, and nothing else; status 0.
  - `status_three_when_a_list_is_not_empty`; `a_dry_run_gives_the_status_of_the_run`.
  - `nothing_is_written_when_a_check_fails`: every file byte for byte, no temporary file, status 1.
  - `a_file_changed_since_it_was_read_stops_the_write` (unit test of `write_all`).
  - `a_failed_move_puts_the_files_back` (unit test, with a directory in place of the second file's name).
  - `a_file_keeps_its_mode`; `a_link_is_never_written_through`.
  - `nothing_else_is_in_the_folder_afterwards`: `git status` lists the edited files and no other.
  - `git_restore_undoes_it`.
  - `rename_stores_no_lineage`: the lineage store's file is absent or unchanged.
- [ ] **Step 2: Run; expect** the "writes nothing yet" failure.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Document.** `docs/json.md`: the command, each key in order, each reason string, the statuses. `README.md`: one example with its output. Run the suite. Commit.

---

### Task 9: The bars on real code

**Files:**
- Create: `crates/leyline-cli/tests/rename_corpus.rs` (ignored tests), `scripts/rename-sample.md` (the rule, written before the first run)
- Modify: `.github/workflows/ci.yml` is not edited: these tests need the real indexer and a virtual environment, and are run by hand

**Interfaces:**
- Consumes: the corpora of `crates/leyline-cli/tests/common/corpora.rs`; the variables `LEYLINE_SCIP_PYTHON`, and `LEYLINE_HTTPX_PYTHON`, the Python of a virtual environment that holds httpx's test dependencies.

The sample rule, fixed here: the definitions of the pinned commit that are functions, classes, constants or methods, outside the paths `tests.toml` calls tests, whose name the language does not call, sorted by address. Methods are those whose container is a class. From each of the two groups, `n` are taken evenly spaced: the one at index `floor(j * len / n)` for `j` in `0..n`. The new name is the old name followed by `_renamed`.

- `httpx_renames_pass_its_tests` (ignored): a clone under `target/`, the project's tests run once first and required to pass; then 40 of the first group and 20 methods, one at a time. For each: the dry run's status and JSON; when it would write, the rename, then the project's tests with `LEYLINE_HTTPX_PYTHON -m pytest -x -q`, then `git restore .`. **A rename that passed both checks and fails the tests fails the test**, naming the definition. It prints one line per rename (address, status, edits, each list's count, each check's time, tests passed or not, or the refusal's reason) and the totals of the design's bar 3, methods apart.
- `django_renames_pass_the_checks` (ignored): 14 and 6 by the same rule on the Django clone under `target/corpora/django`, dry runs only; the same line per rename and totals.
- `a_rename_twice_gives_the_same_bytes` (ignored): five of httpx's sample, each run twice in two clones; the edited files and the output are equal.

**No builder runs these three tests**: they run the real indexer. The builder writes them, checks that they compile and that the sample rule's own unit test passes on a planted list, and hands back. The controller runs them and resumes the builder with any failure of the harness itself.

- [ ] **Step 1: Write `scripts/rename-sample.md`** with the rule above, and the unit test `the_sample_is_evenly_spaced` on a list of ten.
- [ ] **Step 2: Write the three ignored tests.**
- [ ] **Step 3: Run the suite** (the ignored tests are not run). **Commit.**

---

## After the tasks

A review of the whole branch on the most capable model. Then, on frozen code, by the controller: the suite; the four histories indexed from nothing, every event compared with `target/working-folder/after/*.db`; every step of the CI job `corpus`; the three tests of task 9, with a throwaway virtual environment for httpx; the planted package of `spikes/2026-12-rename-probe` renamed by hand with the real indexer. Then the outcome document, a `docs/decisions.md` entry, and the design's status line.
