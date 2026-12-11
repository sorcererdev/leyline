# Engine M1, Part 2: Lineage and Semantic Diff — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `leyline lineage` follows one definition through every rename, move and edit in a repository's history, and `leyline diff` says what actually changed between two commits once formatting, renames and moves are set aside.

**Architecture:** Part 1 gives every definition at every file version two content hashes. This part walks the commit graph parents-first, matches the definitions that disappear and appear in each commit in three passes (same content, same content after the commit's renames, similarity), and stores each definition's lineage and events in the SQLite store. Lineage ids are derived from the creating commit and address, so they are the same on every machine.

**Tech Stack:** As part 1 (Rust 1.98.1, tree-sitter 0.27, gix 0.90, rusqlite 0.42, blake3, rayon, clap), plus `regex` 1 and `ignore` 0.4 (gitignore matching only).

**Spec:** `docs/design/2026-11-14-engine-m1-lineage-and-diff.md`. This plan implements sections 5.5, 6.2, 6.3, 7 (without the dependency category), the `index`, `lineage`, `diff` and `dupes` rows of 10.1, the lineage half of 10.2, section 11's scripted histories, properties and real histories, the three open decisions of section 14 as decided in `docs/decisions.md` items 7 and 8, and 15.3's first and third bullets. Read those sections and `docs/plans/2026-11-14-engine-m1-part1-outcome.md` ("Carried into part 2") before any task.

**This is part 2 of 4.** Part 3 adds the dependency half (`meaning`, "changed through a dependency"). Part 4 adds test coverage and duplication families.

**Two stages.** Tasks 1 to 4 are groundwork that changes what part 1 produces (and so must land before any lineage is stored). Tasks 5 to 14 build lineage and diff. The branch is in a working state after Task 4 and again after Task 14.

## Global Constraints

Everything in part 1's Global Constraints still binds (toolchain 1.98.1, edition 2024, `publish = false`; fmt, clippy `-D warnings` and tests pass at every commit; BLAKE3; deterministic output; no network; the core never names a language and `scripts/check-language-neutral.sh` passes; every command takes `--json`, documented in `docs/json.md`; nothing may panic, hang or overflow the stack on arbitrary input). In addition:

- **A hash-affecting change bumps `normalization_version`** for that language and updates `crates/leyline-lang/tests/pinned_hashes.rs`. `shape` and `skeleton` of existing definitions must not change in this part except where a task says so (Task 2, Haskell only).
- **Lineage ids are derived, not allocated:** the first 16 bytes of BLAKE3 over `lineage`, `0x00`, the creating commit's raw id, `0x00`, the path, `0x00`, the name at creation. Shown as 32 hex characters in JSON and the first 12 in human output.
- **Output depends only on the history and the ignore file.** The same commits and the same ignore patterns give byte-identical `--json` on any machine, with any thread count, and whatever order the history was indexed in (`index A` then `index B`, or both at once).
- **A link the engine is not sure of is a guess** and is marked so, with its score, wherever it is shown (design goal 4; anti-goal "a confidently wrong lineage").
- **A commit's record is written atomically.** A run that is killed leaves every earlier commit stored and no partial commit; the next run resumes.
- **Constants, each defined once** in `crates/leyline-history/src/params.rs`: `MIN_SIZE = 8` (items; below it a definition is tiny), `SIMILARITY_THRESHOLD = 0.6`, `SKELETON_FLOOR = 0.8`, `MODULE_OVERLAP = 0.5`, `SHINGLE = 3`, `DUPES_MIN_SIZE = 20`. Task 14 may tune the first four on the tuning half of the labelled sets and must then record the values in the design.
- **Event kinds**, exactly these strings in JSON: `created`, `body_changed`, `identifiers_changed`, `references_updated`, `renamed`, `moved`, `moved_with_parent`, `reordered`, `deleted`.
- Work on a new branch `engine-m1-part2` cut from `main` after part 1's pull request is merged (or from `engine-m1-part1` if it is not yet merged). Pushing and opening a pull request are the owner's call.

## Review Focus

Inputs the design implies but does not spell out, most likely first. Each has a test in the task named.

1. **An interrupted index.** A run killed part-way, then run again, gives the same store and output as one uninterrupted run, with no duplicated events. Task 9.
2. **Merges that are not clean two-parent merges:** an octopus merge, a merge whose resolution wrote new code, and a merge of two histories with no common root. Events land on the merge only for what no parent explains. Task 9, Task 13.
3. **A shallow clone.** History stops at commits whose parents are missing. The earliest available commit is treated as a root; nothing panics; the output says the history is shallow. Task 6, Task 10.
4. **Commits that touch nothing the engine reads:** only non-language files, only ignored files, a mode change, a submodule bump, an empty commit. They are processed, produce no events, and cost no parsing. Task 9.
5. **Awkward paths in addresses:** a case-only rename, a file replaced by a directory of the same name, spaces and non-ASCII characters. Lineages continue across them and human output stays escaped. Task 13.

## File Structure

```
crates/leyline-lang/src/
  budget.rs        Budget, OverBudget
  parsed.rs        ParsedFile: one parse, many questions
  renames.rs       Renames; applying them in the walker; module names
  similarity.rs    shingles and multiset Jaccard
  extract.rs       (modified) attached nodes; tree hash; size
crates/leyline-store/src/
  oid.rs           Oid: a git object id as raw bytes
  lineage.rs       LineageId, Event, EventKind, FileState, CommitRecord, LineageStore
  sqlite_lineage.rs  the SQLite implementation of LineageStore
crates/leyline-history/src/
  params.rs        the constants
  ignore.rs        IgnoreSet (.leyline/ignore)
  walk.rs          commit order, changed paths
  matching.rs      match_commit: the three passes, pure
  lineage.rs       index_history, lineages_at, events_of
  diff.rs          semantic_diff, pure over two states
crates/leyline-cli/src/
  index.rs, lineage.rs, diff.rs, dupes.rs     one file per command
crates/leyline-cli/tests/
  history.rs       scripted histories with golden output
  corpus.rs        (modified) real-history acceptance
  corpus-expected/olifant-lineage-facts.toml, httpx-lineage-facts.toml
docs/json.md       (modified) the new shapes
```

---

## Stage A: groundwork

### Task 1: An ignore file and a per-file budget

Decision 8 in `docs/decisions.md`. A crafted file inside the 1 MB limit can take a quarter of an hour to analyse, and part 2 reads every file version in history. The answer is a wall-clock budget per file that **fails the command** naming the file, and a way to exclude files. Because a run either completes or fails, output that is produced does not depend on the machine.

**Files:**
- Create: `crates/leyline-lang/src/budget.rs`, `crates/leyline-history/src/ignore.rs`
- Modify: `crates/leyline-lang/src/{extract,normalize,lib}.rs`, `crates/leyline-history/src/{lib,repo,syntactic}.rs`, `crates/leyline-cli/src/{main,render}.rs`, `docs/json.md`, `README.md` ("Known limits")
- Test: `crates/leyline-lang/tests/budget.rs`, `crates/leyline-history/tests/ignore.rs`, `crates/leyline-cli/tests/cli.rs`

**Interfaces:**
- Produces, in `sorcerer_leyline_lang`:

```rust
#[derive(Clone, Copy)]
pub struct Budget { /* a deadline, or none */ }
impl Budget {
    pub fn unlimited() -> Budget;
    pub fn seconds(s: f64) -> Budget;     // the clock starts when this is called
    pub fn exceeded(&self) -> bool;
}
#[derive(Debug, PartialEq, Eq)]
pub struct OverBudget;
/// As `analyze`, but gives up once the budget is exceeded.
pub fn analyze_within(lang: &Language, source: &[u8], budget: Budget) -> Result<FileDefs, OverBudget>;
```

`analyze` stays, as `analyze_within` with `Budget::unlimited()`.

- Produces, in `sorcerer_leyline_history`:

```rust
pub struct IgnoreSet { /* compiled patterns and their fingerprint */ }
impl IgnoreSet {
    pub fn empty() -> IgnoreSet;
    /// Patterns in gitignore syntax, one per line.
    pub fn parse(text: &str) -> Result<IgnoreSet, Error>;
    pub fn is_ignored(&self, path: &str) -> bool;
    /// BLAKE3 of the pattern lines after trimming, with blank lines and comments removed.
    pub fn fingerprint(&self) -> [u8; 32];
}
pub struct Options { pub ignore: IgnoreSet, pub file_budget_seconds: f64 }
impl Default for Options { /* empty ignore, 10.0 seconds */ }
```

`index_tree` and `defs_at` gain a trailing `options: &Options` parameter. `IndexSummary` and `TreeListing` gain `skipped_ignored: u32`. `Error` gains:

```rust
#[error("{path} took longer than {seconds} s to analyse; add it to .leyline/ignore, or raise --file-budget")]
OverBudget { path: String, seconds: f64 },
#[error("cannot read the ignore file {0}: {1}")]
IgnoreFile(String, String),
```

- CLI: global options `--ignore-file PATH` and `--file-budget SECONDS` (default `10`; `0` means no limit and maps to `Budget::unlimited()`, whereas `Budget::seconds(0.0)` in the library is a budget already spent). Without `--ignore-file`, the file `.leyline/ignore` at the root of the working tree is read if it exists; a bare repository has none. The stderr summary line gains `, I ignored` at its end, and `skipped` in `defs --json` gains `ignored` as its last key.

- [ ] **Step 1: Write the failing tests**

```rust
// budget.rs
#[test] fn an_unlimited_budget_matches_analyze()        // analyze_within(.., unlimited) == Ok(analyze(..)) on a 40-line source
#[test] fn an_exhausted_budget_stops_at_once()          // Budget::seconds(0.0) on a 200 KB ordinary source: Err(OverBudget), returned within 2 s
#[test] fn a_hostile_python_file_is_stopped()           // 300 KB of "x = " + "(" repeated: Budget::seconds(1.0) gives Err(OverBudget) within 10 s
#[test] fn a_hostile_haskell_file_is_stopped()          // 300 KB of "f = " + "do " repeated + "x": the same
// ignore.rs
#[test] fn gitignore_patterns_match_paths()             // "vendor/", "*.gen.py", "!keep.gen.py", "/top.py": the expected is_ignored for 8 paths
#[test] fn comments_and_blank_lines_do_not_change_the_fingerprint()
#[test] fn ignored_files_are_skipped_and_counted()      // index_tree with "gen/": files under gen/ absent from defs_at; skipped_ignored == their count
#[test] fn an_over_budget_file_fails_naming_it()        // Options{file_budget_seconds: 1e-9}: Err(Error::OverBudget{path}) with the first path in path order
#[test] fn work_finished_before_a_failure_is_kept()     // after that failure, a run with a generous budget parses only what the failed run did not store
// cli.rs
#[test] fn the_ignore_file_at_the_root_is_read()        // .leyline/ignore with "src/util.py": defs lists no src/util.py; stderr ends ", 1 ignored"
#[test] fn ignore_file_flag_overrides_it()
#[test] fn a_missing_ignore_file_flag_is_an_error()     // exit 1: "leyline: cannot read the ignore file nope: ..."
#[test] fn file_budget_failure_message()                // --file-budget 0.000000001: exit 1, stderr == "leyline: src/shop.py took longer than 0.000000001 s to analyse; add it to .leyline/ignore, or raise --file-budget\n"
```

- [ ] **Step 2: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline-lang --test budget && cargo test -p sorcerer-leyline-history --test ignore`

- [ ] **Step 3: Implement**

The budget must be able to interrupt the slow paths the final review of part 1 measured: tree-sitter's parse (use its progress callback), the tags query (its cursor's progress callback, or a check between matches if the installed version has none), and the engine's own passes (`Ancestry`, the normalising walker), which check `exceeded()` every 4,096 nodes. A cancelled parse or query returns `OverBudget`; nothing partial is returned.

`IgnoreSet` wraps the `ignore` crate's gitignore matcher, built from text, never from the file system; paths are matched as repository-relative files. In `index_tree`, when several files exceed the budget in one parallel batch, report the first in path order, after storing the batch's finished results.

- [ ] **Step 4: Run the tests; expect PASS. Run the corpus suite: `defs` stdout for both corpora is unchanged**

- [ ] **Step 5: Document and commit**

`README.md` "Known limits": replace the paragraph on hostile input with what now happens. `docs/json.md`: the new `skipped.ignored` key and the two options.

```bash
git add -A && git commit -m "feat: an ignore file and a per-file analysis budget"
```

---

### Task 2: Attach nodes to the definition they name

Decision 8. In Haskell, `{-# INLINE f #-}` written between `f`'s signature and its equations currently splits `f` into `f` and `f#2`, and the pragma hashes into the module. A generic mechanism: language data names a node kind and a pattern that extracts a name from the node's text; such a node joins the adjacent definition of that name.

**Files:**
- Modify: `crates/leyline-lang/src/{config,extract,rules}.rs`, `languages/haskell/language.toml`, `languages/haskell/SOURCES`, `crates/leyline-lang/tests/pinned_hashes.rs`
- Test: unit tests in `extract.rs` on a synthetic language; `crates/leyline-lang/tests/extract_haskell.rs`, `tests/rules_haskell.rs`

**Interfaces:**
- Produces, in `LanguageConfig`:

```rust
#[serde(default)]
pub attach: Vec<Attach>,

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attach {
    /// The kind of node that can be attached.
    pub node: String,
    /// A regular expression over the node's text; its first capture group is the name.
    pub name: String,
}
```

**The rule.** A node of an `attach` kind whose text matches, sitting among a container's members (its ancestors are transparent or containers, as for a definition), joins the definition under the same parent whose name (after `name_trim`) equals the captured name, **when it is adjacent to that definition's run**: between two of its nodes, directly before its first, or directly after its last. Comments, and other attachable nodes that name the same definition, do not break adjacency. A node that attaches does not break a `merge_adjacent` run. An attached node is one of the definition's nodes: it is inside its byte and line range, it is written in the definition's normalised text in source order, and it is no longer part of the enclosing container's text. A node that matches no adjacent definition stays where it is.

- [ ] **Step 1: Write the failing tests**

```rust
// synthetic language (Python grammar; attach a `comment` node whose text is "#@ NAME")
#[test] fn a_node_between_two_parts_of_a_run_attaches_and_does_not_split_it()   // names == ["", "f"]; f spans all three nodes
#[test] fn a_node_directly_before_or_after_attaches()
#[test] fn a_node_naming_a_distant_definition_stays_in_the_container()          // another definition lies between: not attached; the container's text contains it
#[test] fn a_node_naming_nothing_stays()
#[test] fn an_attached_node_is_in_the_definitions_text_and_not_the_containers()
#[test] fn an_invalid_pattern_or_unknown_kind_fails_at_registry_build()         // should_panic naming the field
// extract_haskell.rs
#[test] fn an_inline_pragma_between_signature_and_equations_keeps_one_definition()
    // "f :: Int\n{-# INLINE f #-}\nf = 1\n": names == ["", "f"]; f is lines 1-3
#[test] fn pragmas_before_and_after_attach()                                     // {-# NOINLINE g #-} before g's signature; {-# SPECIALIZE h :: Int -> Int #-} after h
#[test] fn a_language_pragma_is_not_attached()                                   // {-# LANGUAGE LambdaCase #-} stays in the module
// rules_haskell.rs: add to DIFFERENT
//   "f :: Int\n{-# INLINE f #-}\nf = 1\n"  against  "f :: Int\n{-# NOINLINE f #-}\nf = 1\n"      (definition f)
//   "f :: Int\n{-# INLINE f #-}\nf = 1\n"  against  "f :: Int\nf = 1\n"                           (definition f)
// and to EQUAL (definition "", the module):
//   "{-# INLINE f #-}\nf :: Int\nf = 1\ng = 2\n"  against  "f :: Int\n{-# INLINE f #-}\nf = 1\ng = 2\n"
```

- [ ] **Step 2: Run them; expect failures**

- [ ] **Step 3: Implement, and add Haskell's data**

```toml
[[attach]]
node = "pragma"
name = '^\{-#\s*(?:INLINE|NOINLINE|INLINABLE|OPAQUE|SPECIALI[SZ]E(?:\s+(?:NO)?INLINE)?)\b\s*(?:\[[^\]]*\]\s*)?(?:CONLIKE\s+)?(\S+)'
```

The tests are the authority: if the grammar's kind for a pragma is different, or the pattern needs adjusting for a spelling Olifant uses, change the data. Fixity declarations are not attached in this part; say so in `SOURCES` and remove the "pragma between a signature and its equations" entry from the known limits there.

Bump Haskell's `normalization_version` to 3 and regenerate its pinned list. Python's version and pinned list are unchanged.

- [ ] **Step 4: Check the change is confined**

Run `defs` on the Olifant corpus before and after, with Haskell's version held at 2 for the comparison: every line that differs is a module or a definition named by one of Olifant's attachable pragmas; count them, and confirm no address disappears except `f#2`-style splits (there should be none in Olifant). Then run the full suite and the corpus suite; the formatter-difference lists must not change (they hold addresses).

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(lang): attach nodes to the definition they name; Haskell pragmas"
```

---

### Task 3: A hash of a container with its members, and a size

Design 15.3. A class's `shape` covers its shell, so 57 test classes with one base and one method share it. `tree` identifies a definition by everything in it.

**Files:**
- Modify: `crates/leyline-lang/src/{extract,hash,normalize}.rs`, `crates/leyline-store/src/{lib,sqlite}.rs`, `crates/leyline-cli/src/render.rs`, `crates/leyline-lang/tests/pinned_hashes.rs`, `docs/json.md`
- Test: `crates/leyline-lang/tests/hash_python.rs`, `crates/leyline-store/tests/sqlite.rs`, `crates/leyline-cli/tests/cli.rs`

**Interfaces:**
- Produces: `Definition` gains two fields, after `skeleton`:

```rust
    /// BLAKE3 over this definition's `shape` and, in source order, the `tree` of each
    /// definition directly inside it. Equal `tree` means equal code all the way down.
    pub tree: Hash,
    /// The number of items in the `shape` text: tokens, leaves and placeholders.
    pub size: u32,
```

The `tree` input is the hash header with the flavour `tree`, then the 32 bytes of `shape`, then the 32 bytes of each direct child's `tree` in source order. `SCHEMA_VERSION` becomes 2 (an old store is rebuilt). `defs --json` and `show --json` gain `"tree"` and `"size"` after `"partial"`; human `show` gains `tree` and `size` lines after `skeleton`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn tree_changes_when_a_member_changes()         // SHOP with "return 1" -> "return 2": tree of Shop differs, shape of Shop equal
#[test] fn tree_is_equal_for_identical_classes()        // two classes with the same body under different names: equal tree
#[test] fn two_one_method_test_classes_differ_in_tree() // class A(T): def test_a(self): x()   /   class B(T): def test_b(self): y()  : equal shape, different tree
#[test] fn tree_sees_member_order()                     // swapping two methods: shape of the class equal, tree different
#[test] fn a_leaf_definitions_tree_is_not_its_shape()   // domain separation
#[test] fn size_counts_items()                          // "def add(a, b):\n    return a + b\n": size == the number of items in its Keep text (count them from normalized_text in the test)
#[test] fn the_store_round_trips_tree_and_size()
#[test] fn defs_json_ends_with_tree_and_size()          // key order: ..., "partial", "tree", "size"
```

Add `tree` and `size` to each row of `pinned_hashes.rs`. `shape` and `skeleton` in that file must not change.

- [ ] **Step 2: Run them; expect failures**
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the tests and the corpus suite; expect PASS**
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat: a tree hash over a definition and its members, and a size"
```

---

### Task 4: One parse, many questions

The matching passes need more than hashes: the hash a definition would have under a set of renames, its identifiers in order, and a measure of similarity. `ParsedFile` keeps the tree so each is one walk.

**Files:**
- Create: `crates/leyline-lang/src/{parsed,renames,similarity}.rs`
- Modify: `crates/leyline-lang/src/{config,normalize,rules,lib}.rs`, `languages/python/language.toml`, `languages/haskell/language.toml`
- Test: `crates/leyline-lang/tests/parsed_python.rs`, `tests/parsed_haskell.rs`, unit tests in `similarity.rs`

**Interfaces:**
- Produces:

```rust
pub struct ParsedFile<'s> { /* language, source, tree, definitions and their nodes */ }
pub fn parse_file<'s>(lang: &'s Language, source: &'s [u8], budget: Budget) -> Result<ParsedFile<'s>, OverBudget>;
impl<'s> ParsedFile<'s> {
    pub fn defs(&self) -> &FileDefs;
    pub fn normalized_text(&self, index: usize, idents: Idents) -> Result<Option<String>, OverBudget>;
    /// The `shape` this definition would have with the renames applied.
    pub fn shape_under(&self, index: usize, renames: &Renames) -> Result<Option<Hash>, OverBudget>;
    /// Its distinct identifiers in the order the skeleton numbers them ($1, $2, …).
    pub fn identifiers(&self, index: usize) -> Result<Option<Vec<String>>, OverBudget>;
    /// A hash of every run of SHINGLE (3) consecutive items of its `shape` text, sorted, with repeats.
    pub fn shingles(&self, index: usize) -> Result<Option<Vec<u64>>, OverBudget>;
}
// As built (amended after Task 4's review): `Ok(None)` means only "no such definition".
// A ParsedFile remembers its budget's duration, and each question runs under a fresh
// deadline of that length (`Budget::restarted`), so an answer never depends on when it is
// asked. Running out is `Err(OverBudget)`, never a silent `None`.

#[derive(Default, Clone, Debug)]
pub struct Renames {
    /// Identifier text to its replacement.
    pub names: std::collections::BTreeMap<String, String>,
    /// Dotted module names, old to new, longest old first.
    pub modules: Vec<(String, String)>,
}

/// Multiset Jaccard of two sorted shingle lists: |A ∩ B| / |A ∪ B|, 1.0 when both are empty.
pub fn similarity(a: &[u64], b: &[u64]) -> f64;

/// The dotted module names a path could have, one per leading directory dropped:
/// "src/a/b.py" gives ["src.a.b", "a.b", "b"]. Uses the language's `module_path` data.
pub fn module_names(lang: &Language, path: &str) -> Vec<String>;
```

`normalized_text(lang, source, index, idents)` and `analyze` remain as thin wrappers.

- Produces, in `LanguageConfig`:

```rust
/// Node kinds that hold a dotted name made of identifier-kind children.
#[serde(default)]
pub qualified: Vec<String>,
/// How a path becomes a module name: the separator, and file stems that are dropped.
#[serde(default)]
pub module_path: Option<ModulePath>,

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModulePath { pub separator: String, #[serde(default)] pub drop_stems: Vec<String> }
```

Python: `qualified = ["dotted_name"]`, `module_path = { separator = ".", drop_stems = ["__init__"] }`. Haskell: `qualified = ["module"]` (check the kind against the grammar), `module_path = { separator = "." }`.

**How renames apply in the walker** (Keep mode only):
- An identifier leaf that is not an own-name node and whose text is a key of `names` is written with the replacement text.
- A node of a `qualified` kind: join its identifier-kind children's texts with the separator. If that name equals an `old` in `modules`, or starts with `old` plus the separator, the matched prefix is replaced by `new`, and the node is written as its kind with one leaf per component of the result (each of the first component's kind) joined by the separator token. Otherwise it is written as usual, with `names` applying to its leaves.
- Text inside a `source`-rule node is never mapped.
- Sort keys are computed under the same renames (one walker per `Renames`).

- [ ] **Step 1: Write the failing tests**

```rust
// parsed_python.rs
#[test] fn parse_file_agrees_with_analyze()                 // defs() == &analyze(..) and normalized_text matches the free function, for the 8 corpus files
#[test] fn shape_under_no_renames_is_the_shape()
#[test] fn a_renamed_callee_is_explained()
    // old: "def f():\n    return fact(3)\n"   new: "def f():\n    return factorial(3)\n"
    // old.shape_under(f, {fact -> factorial}) == new shape of f; and != old shape of f
#[test] fn a_renamed_recursive_function_is_explained()
    // old: "def fact(n):\n    return n * fact(n - 1)\n"  new: the same with factorial; shape_under(fact, {fact -> factorial}) == new shape
#[test] fn renames_do_not_touch_the_own_name_strings_or_source_nodes()
    // "def fact():\n    return 'fact', f'{fact=}'\n" under {fact -> g}: the string and the f-string source are unchanged in the text
#[test] fn a_module_rename_rewrites_imports()
    // module "from pkg.old import x\nimport pkg.old.sub\n" under modules [("pkg.old", "pkg.new")] has the shape of
    // "from pkg.new import x\nimport pkg.new.sub\n"; "import pkg.older" is NOT rewritten
#[test] fn a_module_rename_can_change_the_number_of_components()   // ("a.b.c", "x") turns "import a.b.c.d" into the shape of "import x.d"
#[test] fn identifiers_are_in_skeleton_order()              // "def add(a, b):\n    return b + a\n" gives ["a", "b"]; own name excluded
#[test] fn module_names_drop_leading_directories_and_init()
    // "src/a/b.py" -> ["src.a.b", "a.b", "b"]; "a/__init__.py" -> ["a"]; "b.py" -> ["b"]
// parsed_haskell.rs
#[test] fn a_haskell_module_rename_rewrites_imports_and_qualified_uses()
    // "import Olifant.Server.Draft\nf = Olifant.Server.Draft.run\n" under [("Olifant.Server.Draft", "Olifant.Server.Conjure")]
#[test] fn haskell_module_names()                           // "src/Olifant/Server/Draft.hs" -> ["src.Olifant.Server.Draft", "Olifant.Server.Draft", "Server.Draft", "Draft"]
// similarity.rs
#[test] fn identical_lists_score_one_and_disjoint_score_zero()
#[test] fn repeats_count()                                   // [1,1,2] against [1,2,2]: 2 / 4 == 0.5
#[test] fn a_one_line_edit_in_a_twenty_line_function_scores_above_the_threshold()   // > 0.6
#[test] fn unrelated_functions_score_below_it()              // < 0.3
```

- [ ] **Step 2: Run them; expect a compile failure**
- [ ] **Step 3: Implement**

`ParsedFile` owns the tree-sitter tree and the extraction, so each method is one walk with no re-parse. Validate `qualified` kinds at registry build like every other kind list.

- [ ] **Step 4: Run the tests, the neutrality script and the corpus suite; expect PASS, with corpus `defs` output unchanged**
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(lang): ParsedFile, hashing under renames, identifier tables, similarity"
```

---

## Stage B: lineage and diff

### Task 5: The labelled sets, drafted before the matcher exists

Design section 11: the facts are written from `git log` and `git show` before any matching code, so they cannot be fitted to it. This task writes no product code. Its commit must come before Task 8's.

**Files:**
- Create: `crates/leyline-cli/tests/corpus-expected/olifant-lineage-facts.toml`, `httpx-lineage-facts.toml`

**The format:**

```toml
# How these were chosen, and how to check one by hand (git show --stat -M <commit>).

[[fact]]
set = "tune"            # or "held-out"; alternate them in file order
kind = "continues"      # continues | created | deleted
commit = "<full commit id>"      # the commit that proves it
from = "src/Olifant/Server/Draft.hs:conjure"     # address at the commit's first parent ("" for created)
to = "src/Olifant/Server/Conjure.hs:conjure"     # address at the commit ("" for deleted)
note = "file renamed Draft.hs -> Conjure.hs, 85% similar; function body unchanged"
```

- `continues`: the definition at `to` in `commit` is the same definition as `from` in its first parent, through a rename, a move, an edit, or all three.
- `created`: `to` is new in `commit` and continues nothing. Choose cases that could tempt a matcher: a new function added in the commit that deletes a different, unrelated one.
- `deleted`: `from` is gone in `commit` and nothing continues it.

- [ ] **Step 1: Draft the Olifant facts**

About thirty, from the corpus clone (`scripts/fetch-corpora.sh`), each checked by reading the commit's diff. They must include: definitions in `src/Olifant/Server/Draft.hs` continuing in `Server/Conjure.hs`; `BlockJev` to `BlockDecide` and `BlockDecide` to `Order`; definitions deleted by `7f845c3` ("delete the magic circle"); at least six `created` or `deleted` facts; at least four tiny definitions (under eight items); at least four that are renamed and edited in one commit; at least two across a merge commit.

- [ ] **Step 2: Draft the httpx facts**

About thirty, from the corpus clone's full history, the same mix, drawn from at least three of the large reorganisations in its history (find them with `git log --diff-filter=R --stat -M`).

- [ ] **Step 3: Commit**

```bash
git add crates/leyline-cli/tests/corpus-expected/*-lineage-facts.toml
git commit -m "test: labelled lineage facts for Olifant and httpx, drafted before the matcher"
```

The owner reviews these two files; the hand-over at the end of the plan asks for that.

---

### Task 6: Scripted histories, and walking the commit graph

**Files:**
- Create: `crates/leyline-store/src/oid.rs`, `crates/leyline-history/src/walk.rs`
- Modify: `crates/leyline-testkit/src/lib.rs`, `crates/leyline-history/src/{lib,repo,syntactic}.rs`, `crates/leyline-store/src/lib.rs`, `crates/leyline-cli/src/*.rs` (the id type)
- Test: `crates/leyline-history/tests/walk.rs`

**Interfaces:**
- Produces, in `sorcerer_leyline_store` (one representation for git object ids: raw bytes inside, hex at the edges):

```rust
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Oid(pub Vec<u8>);
impl Oid { pub fn to_hex(&self) -> String; pub fn from_hex(s: &str) -> Option<Oid>; pub fn short(&self) -> String /* 7 hex */; }
```

`sorcerer_leyline_history::CommitId` and `BlobId` become `pub struct CommitId(pub Oid)` and `pub struct BlobId(pub Oid)`; every use is updated.

- Produces, in `sorcerer_leyline_testkit::TestRepo`:

```rust
pub fn mv(&self, from: &str, to: &str) -> &Self;            // git mv, creating directories
pub fn branch(&self, name: &str) -> &Self;                  // create and switch
pub fn switch(&self, name: &str) -> &Self;
pub fn merge(&self, other: &str, message: &str) -> String;  // --no-ff; on conflict, takes the working tree as written by the caller: see merge_resolved
pub fn merge_resolved(&self, others: &[&str], message: &str, resolve: impl FnOnce(&TestRepo)) -> String;
```

- Produces, in `sorcerer_leyline_history`:

```rust
pub struct CommitInfo { pub id: CommitId, pub parents: Vec<CommitId>, pub author_time: i64 /* seconds since the epoch, UTC */, pub missing_parents: bool }
impl Repo {
    /// Every commit reachable from `tips`, parents before children. Among commits that are
    /// ready at the same time, the one with the smaller id comes first.
    pub fn walk(&self, tips: &[CommitId]) -> Result<Vec<CommitInfo>, Error>;
    /// The files that differ between two commits' trees, sorted by path. Regular files only.
    pub fn changed_paths(&self, from: Option<&CommitId>, to: &CommitId) -> Result<Vec<Change>, Error>;
    /// The blob at a path in a commit, if it is a regular file.
    pub fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error>;
}
pub struct Change { pub path: String, pub old: Option<BlobId>, pub new: Option<BlobId> }
```

`changed_paths(None, c)` lists every file of `c` as added (a root commit). A commit whose parents are absent from the object store (a shallow clone) is returned with `missing_parents: true` and no parents.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn walk_is_parents_first_and_deterministic()   // a history with a branch and a merge: every commit after all its parents; the same order on two runs and from tips in either order
#[test] fn walk_covers_every_tip_once()                // two tips sharing history: each commit once
#[test] fn changed_paths_lists_adds_edits_and_deletes()
#[test] fn changed_paths_skips_unchanged_subtrees()    // 2,000 files in 40 directories, one edited: exactly one Change (and, measured, far fewer tree reads than files)
#[test] fn a_mode_change_or_submodule_bump_is_not_a_change()
#[test] fn a_root_commit_adds_everything()
#[test] fn blob_at_finds_a_nested_file_and_misses_a_directory()
// Review Focus 3
#[test] fn a_shallow_clone_ends_at_its_boundary()      // git clone --depth 2 file://…: walk returns 2 commits; the older has missing_parents == true
#[test] fn an_octopus_merge_has_three_parents()
```

- [ ] **Step 2: Run them; expect a compile failure**
- [ ] **Step 3: Implement**

`changed_paths` compares trees top-down and does not descend into subtrees whose ids are equal. `walk` is iterative.

- [ ] **Step 4: Run the whole suite; expect PASS**
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(history): one id type, scripted histories, the commit walk"
```

---

### Task 7: Storing lineages

**Files:**
- Create: `crates/leyline-store/src/{lineage,sqlite_lineage}.rs`
- Modify: `crates/leyline-store/src/{lib,sqlite}.rs`
- Test: `crates/leyline-store/tests/lineage.rs`

**Interfaces:**
- Produces, in `sorcerer_leyline_store`:

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LineageId(pub [u8; 16]);
impl LineageId {
    pub fn derive(creating_commit: &Oid, path: &str, name: &str) -> LineageId;   // Global Constraints
    pub fn to_hex(&self) -> String;      // 32 hex
    pub fn short(&self) -> String;       // 12 hex
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EventKind { Created, BodyChanged, IdentifiersChanged, ReferencesUpdated, Renamed, Moved, MovedWithParent, Reordered, Deleted }
impl EventKind { pub fn as_str(&self) -> &'static str; pub fn parse(s: &str) -> Option<EventKind>; }

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub lineage: LineageId,
    pub commit: Oid,
    /// Position among this lineage's events in this commit, from 0.
    pub seq: u32,
    pub kind: EventKind,
    /// The definition's path and name after the event (before it, for Deleted).
    pub path: String,
    pub name: String,
    /// The path and name before, for Renamed, Moved and MovedWithParent.
    pub from: Option<(String, String)>,
    /// Old and new identifier pairs, for IdentifiersChanged.
    pub renaming: Vec<(String, String)>,
    /// For Created: the lineage it was copied from.
    pub copied_from: Option<LineageId>,
    /// Set when the link that produced this event was a similarity guess.
    pub guess: Option<f64>,
}

/// The lineages of a file's definitions, index for index with its `FileDefs::defs`.
#[derive(Clone, PartialEq, Debug)]
pub struct FileState { pub path: String, pub blob: Oid, pub lineages: Vec<LineageId> }

pub struct CommitRecord {
    pub commit: Oid,
    pub parents: Vec<Oid>,
    pub author_time: i64,
    /// One per language file whose blob differs from the first parent's at that path (all of them, for a root).
    pub states: Vec<FileState>,
    pub events: Vec<Event>,
}

pub trait LineageStore {
    /// The parameters lineages were computed under. A store holding lineages computed
    /// under different parameters has them cleared (the blob cache is kept).
    fn begin_lineages(&mut self, params: &[u8; 32]) -> Result<(), StoreError>;
    fn has_commit(&self, commit: &Oid) -> Result<bool, StoreError>;
    /// Writes the record in one transaction. Writing a commit that is present is a no-op.
    fn put_commit(&mut self, record: &CommitRecord) -> Result<(), StoreError>;
    fn commit_parents(&self, commit: &Oid) -> Result<Option<(Vec<Oid>, i64)>, StoreError>;
    /// The state recorded at exactly this commit for this path.
    fn file_state(&self, commit: &Oid, path: &str) -> Result<Option<FileState>, StoreError>;
    /// The commits that recorded a state for this path with this blob.
    fn states_of(&self, path: &str, blob: &Oid) -> Result<Vec<Oid>, StoreError>;
    /// A lineage's events, in commit processing order then `seq`.
    fn events(&self, lineage: LineageId) -> Result<Vec<Event>, StoreError>;
}
impl LineageStore for SqliteStore { /* ... */ }
```

`SCHEMA_VERSION` becomes 3. Events are returned in the order their commits were written (an increasing counter stored with each commit), so the order does not depend on SQLite.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn derive_is_stable_and_separates_its_fields()   // a pinned 32-hex value for fixed inputs; ("a", "bc") != ("ab", "c")
#[test] fn a_commit_round_trips()                        // put, then has_commit, commit_parents, file_state, states_of, events all return what was put
#[test] fn putting_a_commit_twice_changes_nothing()
#[test] fn a_put_is_all_or_nothing()                     // while one connection puts a record with 1,000 events, a second connection polling `events` and `has_commit` sees none of it or all of it, never some
#[test] fn events_come_back_in_processing_order()        // three commits, events interleaved across lineages
#[test] fn changing_params_clears_lineages_and_keeps_blobs()
#[test] fn states_of_lists_every_commit_for_a_path_and_blob()
#[test] fn event_kinds_round_trip_as_strings()           // the nine strings of Global Constraints
```

- [ ] **Step 2: Run them; expect a compile failure**
- [ ] **Step 3: Implement.** The physical schema is the implementer's; index events by lineage and states by `(path, blob)` and by `(commit, path)`.
- [ ] **Step 4: Run the tests; expect PASS**
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(store): lineages, events and per-commit file states"
```

---

### Task 8: Matching within one commit

The heart of the plan: design section 6.3, plus the decisions since (containers matched by `tree`, the reordered event). It is a pure function over two sets of files, with no git and no store, so every rule can be tested with a few lines of source.

**Files:**
- Create: `crates/leyline-history/src/{params,matching}.rs`
- Test: `crates/leyline-history/tests/matching.rs`

**Interfaces:**
- Consumes: `ParsedFile`, `Renames`, `similarity`, `module_names`, `LineageId`, `EventKind`.
- Produces:

```rust
/// One side of a comparison: the files that differ, as they are on that side.
pub struct Side<'a> { pub files: Vec<SideFile<'a>> }
pub struct SideFile<'a> {
    pub path: String,
    pub parsed: ParsedFile<'a>,
    /// On the old side: the lineage of each definition. Empty on the new side.
    pub lineages: Vec<LineageId>,
}

/// What became of one definition of the new side.
pub struct Outcome {
    pub file: usize, pub index: usize,           // into new.files[file].parsed.defs().defs
    pub origin: Origin,
    /// Events for this definition's lineage in this commit, in the order given under
    /// "Events for each continued definition" below.
    pub events: Vec<EventDraft>,
}
pub enum Origin {
    Continues { old_file: usize, old_index: usize, guess: Option<f64> },
    Created { copied_from: Option<(usize, usize)> /* an old definition that survives */ },
}
pub struct EventDraft { pub kind: EventKind, pub renaming: Vec<(String, String)> }
pub struct Matching {
    pub outcomes: Vec<Outcome>,                  // one per new definition, in (file, index) order
    pub deleted: Vec<(usize, usize)>,            // old definitions nothing continues, in order
    pub renames: Renames,                        // what this commit renamed
}
pub fn match_commit(old: &Side, new: &Side) -> Result<Matching, MatchError>;
/// The same, starting from pairs already known (each an old (file, index) and a new one) and
/// renames already known. `match_commit` is this with neither. Used by the diff (Task 11).
pub fn match_with(old: &Side, new: &Side, paired: &[((usize, usize), (usize, usize))], renames: Renames) -> Result<Matching, MatchError>;
/// A question to a ParsedFile ran out of budget; `path` is the file it was asked of.
pub enum MatchError { OverBudget { path: String } }
```

**The algorithm.** "Kind" below means `Definition::kind`; a pair is only ever formed between definitions of the same kind. "Tiny" means `size < MIN_SIZE`.

1. **Kept.** A definition whose path and name exist on both sides continues. Call the rest of the old side *gone* and the rest of the new side *came*.
2. **Same content, containers first.** Take *gone* and *came* definitions in order of depth (modules, then their direct members, and so on). A pair matches when their `tree` hashes are equal. When a container is matched (here or in any later pass), each member of the old container whose name exists in the new container is matched to it, as `moved_with_parent`; those members leave *gone* and *came*.
3. **Same content, single definitions.** Among what is left, a pair matches when their `shape` hashes are equal.
4. **Renames so far.** Build `Renames`: for each matched pair whose own name changed, the old last name segment to the new one; for each matched pair of modules whose path changed, every pair of `module_names(old path)` and `module_names(new path)` that drop the same number of leading directories and differ.
5. **Same content after renames.** A pair matches when `old.shape_under(renames + {old name -> new name})` equals the new `shape`. Add each match's rename to `Renames` and repeat this pass until it finds nothing new.
6. **Similarity.** Score every remaining pair with `similarity(shingles)`, raised to `SKELETON_FLOOR` when their `skeleton` hashes are equal and it is lower. (Equal skeletons are strong evidence but not proof: in Haskell operators and constructors are identifiers, so `f = Just x` and `g = Left y` share one.) For modules, the score is instead the number of member `shape` hashes they share divided by the number either has, and the threshold is `MODULE_OVERLAP`. Take pairs at or above the threshold (`SIMILARITY_THRESHOLD`) in descending score and match each if both ends are still free. Every such match is a guess carrying its score. Matched containers bring their members as in step 2.
7. **Left over.** A *came* definition nothing matched is `Created`; if its `shape` equals that of an old definition that survives (it is kept, or was matched to something else), it is `copied_from` that one. A *gone* definition nothing matched is deleted.

**Amended during the build.** The steps above linked unrelated code when a container was compared by its own `shape`, which covers its shell only (57 one-method test classes share one). Where this block differs from the steps above, this block wins.

- *Containers with members are matched by their members, never by their shell.* Step 3 skips them. Step 5 matches one only when it is equal all the way down under the renames. In step 6 every container with members (not only a module) is scored by member overlap: the direct members the two share, divided by the number either has, against `MODULE_OVERLAP`. A member with no members of its own is shared on equal name and `shape`; a member that is itself a container with members is shared only when equal all the way down. The shared members' sizes must sum to at least `MIN_SIZE`. `copied_from` for a container needs an equal `tree`.
- *Step 6b, following the members.* After step 6, a container still unmatched continues into the unmatched container of the same kind that received its direct members by earlier steps, scored and thresholded as in step 6, deepest containers first, each target taking one source. Always a guess. Its unmatched same-named members are carried as in step 2, as guesses with its score.
- *The tiny rule compares the full name within the file* (`Alpha.__init__`, not `__init__`). A tiny member reaches its link through its container.
- *Renames from step 6 and 6b are never recorded* in `Renames`; mutually recursive renames therefore stay guesses.
- *Members carried by a guessed container are guesses with the container's score.*
- *`match_with` runs step 1 too*, on what the given pairs leave unpaired.
- *Work is linear.* Equal-hash buckets are linked class by class (same name, then same path, then common leading path) without listing every pair, and step 5's self-reference case is one walk per definition joined on a hash with the own name replaced by a sentinel. Both are held to brute-force references in the tests, and the scaling tests count work, not time.

**Choosing among candidates** (steps 2, 3, 5 and 6, when one definition could pair with several): prefer the same name; then the same path; then the longest common leading path; then the smaller `(path, index)` on the old side, then on the new. In step 6 this ordering breaks ties in score.

**Rules that keep it honest:**
- A definition that is still present on the new side under its old address is never the source of a move (it is *kept*, so it is not in *gone*).
- In steps 2 and 3, a tiny definition pairs only with one that has the same name or the same path. In step 6, tiny definitions are not scored at all.
- Step 6 never pairs definitions whose kinds differ, and never pairs a module with a non-module.
- A rename is not used for a definition that already contains its target: before calling `shape_under` for a definition, drop from the renames every `a -> b` where `b` is in that definition's `identifiers()` and `a` is too. (Otherwise two different identifiers collapse into one and a changed definition looks explained.)
- Module renames come from `module_names` pairs. A pair whose old name has a single component also rewrites other qualified names equal to it (in Python, the name imported by `from x import b`); that is accepted, because it can only explain a change that really was made in the same commit.

**Events for each continued definition**, in this order:
- `moved` when its path, or its container's name, changed and it was not carried by a matched container; `moved_with_parent` when it was.
- `renamed` when its own last name segment changed.
- Then one content event at most. None when the `shape` hashes are equal. Otherwise `references_updated` when `old.shape_under(renames)` equals the new `shape`; otherwise `identifiers_changed` when the `skeleton` hashes are equal, with `renaming` being the pairs of `identifiers()` that differ position by position, less those already in `renames`; otherwise `body_changed`.
- `reordered`, for a container, when the definitions directly inside it that continue from the old container appear in a different relative order.

- [ ] **Step 1: Write the failing tests**

A helper builds the two sides from `(path, source)` lists and gives old definitions made-up lineage ids. Each test states its sources inline and asserts the outcome of the named definitions.

```rust
// step 1
#[test] fn an_untouched_definition_in_an_edited_file_continues_with_no_events()
#[test] fn an_edited_body_is_body_changed()
#[test] fn a_consistent_local_rename_is_identifiers_changed_with_the_pairs()   // total -> amount: renaming == [("total", "amount")]
// steps 2 and 3
#[test] fn a_renamed_function_with_the_same_body_is_renamed()
#[test] fn a_function_moved_to_another_file_is_moved()
#[test] fn moved_and_renamed_gives_both_events_in_that_order()
#[test] fn a_moved_file_carries_its_definitions_as_moved_with_parent()         // module: moved; its functions: moved_with_parent, no other event
#[test] fn a_renamed_class_carries_its_methods()                               // class A -> B: B renamed; B.m moved_with_parent
#[test] fn a_class_moved_with_one_method_edited_reports_the_edit()             // tree differs, so it falls to a later pass; B.m gets moved_with_parent then body_changed
// steps 4 and 5
#[test] fn callers_of_a_renamed_function_are_references_updated()
#[test] fn a_renamed_recursive_function_is_found()                             // fact -> factorial with a self call: renamed, no content event
#[test] fn importers_of_a_moved_module_are_references_updated()                // a/old.py -> a/new.py; b.py: "from a.old import x" -> "from a.new import x": module b references_updated
#[test] fn a_rename_found_in_pass_5_explains_another()                         // two mutually recursive functions both renamed
// step 6
#[test] fn renamed_and_edited_is_a_guess_with_its_score()                      // Origin::Continues{guess: Some(s)} with 0.6 <= s < 1.0; events: renamed, body_changed
#[test] fn equal_skeletons_score_at_least_the_floor()             // every identifier renamed and the function renamed: guess with score >= 0.8
#[test] fn unrelated_functions_are_created_and_deleted_not_linked()            // one function removed, a different one added: Created and deleted
#[test] fn a_file_moved_and_half_rewritten_continues_by_member_overlap()       // 3 of 5 members identical: module matched as a guess with score 0.6
// step 7
#[test] fn a_copy_is_created_copied_from_and_the_original_continues()
// choosing
#[test] fn the_same_name_wins_a_tie()                                          // two identical gone functions f and g, came: g in another file -> pairs with g
#[test] fn the_same_path_wins_next() 
#[test] fn ties_fall_back_to_address_order_and_are_stable()                    // run twice, and with the sides' files in reversed input order: the same pairing
// honesty
#[test] fn tiny_definitions_do_not_link_across_a_rename_and_a_move()           // "X = 0" deleted in a.py, "Y = 0" added in b.py: Created and deleted
#[test] fn a_tiny_definition_renamed_in_place_is_renamed()                     // same file: allowed
#[test] fn kinds_never_cross()                                                 // a function and a class with the same shingles are not paired
// reordered
#[test] fn swapping_two_methods_is_reordered_on_the_class()                    // class shape equal, tree different: Reordered on the class; the methods have no events
#[test] fn adding_a_method_is_not_a_reorder()
#[test] fn swapping_two_top_level_functions_is_reordered_on_the_module()
// both languages
#[test] fn a_haskell_function_renamed_across_signature_and_equations()
#[test] fn a_haskell_module_move_updates_qualified_imports()                   // Server/Draft.hs -> Server/Conjure.hs; an importer is references_updated
```

- [ ] **Step 2: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline-history --test matching`

- [ ] **Step 3: Implement `params.rs` and `match_commit`**

Everything that orders candidates sorts explicitly; no result may depend on map iteration or input order. Parse nothing here: the sides arrive parsed.

- [ ] **Step 4: Run the tests; expect PASS**
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(history): match a commit's definitions in three passes"
```

---

### Task 9: Walking history into lineages

**Files:**
- Create: `crates/leyline-history/src/lineage.rs`
- Modify: `crates/leyline-history/src/lib.rs`
- Test: `crates/leyline-history/tests/lineage.rs`

**Interfaces:**
- Consumes: Tasks 1, 4, 6, 7, 8.
- Produces:

```rust
#[derive(Default, PartialEq, Eq, Debug)]
pub struct HistorySummary { pub commits: u32, pub processed: u32, pub already_done: u32, pub events: u32, pub shallow: bool }

/// Makes sure every commit reachable from `tips` has its lineage record in the store.
pub fn index_history<S: Store + LineageStore>(repo: &Repo, store: &mut S, tips: &[CommitId], options: &Options) -> Result<HistorySummary, Error>;

pub struct Tracked { pub def: DefAt, pub lineage: LineageId }
/// Every definition at a commit with its lineage, sorted by (path, index). Requires index_history.
pub fn lineages_at<S: Store + LineageStore>(repo: &Repo, store: &S, commit: &CommitId, options: &Options) -> Result<Vec<Tracked>, Error>;
/// The lineages of one file's definitions at a commit.
pub fn file_lineages<S: Store + LineageStore>(repo: &Repo, store: &S, commit: &CommitId, path: &str) -> Result<Option<FileState>, Error>;
```

`Error` gains `#[error("history not indexed: {0}")] HistoryNotIndexed(String)`.

**How a commit is processed.**

- *Parameters.* `index_history` first calls `begin_lineages` with BLAKE3 of: the constants of `params.rs`, the ignore fingerprint, and each language's name and `normalization_version`.
- *Order.* `repo.walk(tips)`; commits the store already has are skipped.
- *A root* (no parents, or `missing_parents`): every language file not ignored is a state; every definition is `created` with a lineage derived from this commit, its path and its name.
- *One parent.* `changed_paths(parent, commit)`, restricted to language files not ignored. The old side is the parent's blobs for those paths with the lineages from `file_lineages(parent, path)`; the new side is this commit's blobs. Run `match_commit`. A new definition that continues takes the old lineage; a created one derives a new id. Write one `FileState` per changed path present in this commit, and the events (including `deleted`).
- *A merge.* Take `changed_paths(first parent, commit)`, restricted as above; files equal to the first parent's inherit silently. For each changed file: if another parent has the same blob at that path, the file's state is that parent's, a `FileState` is written for it, and there are no events. A path that is gone from the commit and also absent from some other parent produces no events (the deletion was recorded on that parent's side). The files left over, which no parent explains, are compared against the **first** parent with `match_commit`, exactly as for one parent; but a new definition whose address and `shape` equal a definition at that address in any other parent takes that parent's lineage with no event. If two parents hold different lineages at one address with that `shape`, the first of them in parent order wins.

**Finding a file's state at any commit** (`file_lineages`): a state is recorded only where a file's blob differs from the first parent's. So take the blob at `path` in `commit`, ask `states_of(path, blob)` for the commits that recorded it, and use the one reached first by walking **first parents only** back from `commit` (a commit that leaves a file alone inherits it from its first parent, and a merge whose file differs from its first parent's always writes a state). The walk uses the stored parents and stops once past the earliest candidate. *Amended during the build:* the first draft said "the one written last", which depended on the order tips were indexed in.

**A lineage's events as seen from a commit** (added during the build). `LineageStore::events` returns events from every indexed commit, in processing order, including branches not merged into the commit being asked about. Nothing shown to a user may come from it directly. Instead:

```rust
/// The events of `lineage` at `at` and its ancestors, oldest first: ordered by the
/// commit's position in `repo.walk(&[at])`, then by `seq`. Requires index_history.
pub fn events_at<S: Store + LineageStore>(repo: &Repo, store: &S, lineage: LineageId, at: &CommitId) -> Result<Vec<Event>, Error>;
```

**Merges, as built.** An old definition nothing continues gets no `deleted` event at a merge when its file is gone and absent from some other parent, when its lineage is still present in the merge, or when another parent's side already deleted it. A file gone at the merge and absent from another parent stays on the old side of the match with its deletions silenced, so a file moved on one branch and edited on the other keeps its lineages. Known limits: a lineage that loses its address to another parent's lineage ends with no event; a lineage deleted on a branch, kept by one merge and dropped by a later merge's resolution gets no event.

**Parsing.** Definitions and hashes come from the blob cache. A blob is parsed (`parse_file`, under the file budget) only when `match_commit` needs its tree: build the sides with every changed file parsed, but skip the commit entirely, with no parsing, when no changed path is a language file.

- [ ] **Step 1: Write the failing tests**

Each builds a scripted history with `TestRepo` and asserts lineages and events.

```rust
#[test] fn a_root_commit_creates_every_definition()
#[test] fn an_edit_continues_the_lineage()               // same lineage id across two commits; one body_changed event at the second
#[test] fn a_rename_keeps_the_lineage_id()               // the id is the one derived from the creating commit and the ORIGINAL address
#[test] fn a_deletion_ends_it_and_a_later_same_name_is_a_new_lineage()
#[test] fn lineage_ids_do_not_depend_on_indexing_order() // index branch A then B, or [A, B] at once, or B then A: events(...) for every lineage are equal
#[test] fn indexing_twice_does_nothing()                 // second summary: processed == 0, already_done == commits
// Review Focus 1
#[test] fn an_interrupted_index_resumes()                // index the first half of the walk (tips = an early commit), then the full tip: the store's events equal a one-shot index into a fresh store
// merges; Review Focus 2
#[test] fn a_clean_merge_produces_no_events()            // both branches' events exist at their own commits; none at the merge
#[test] fn a_definition_created_on_a_branch_keeps_its_id_after_the_merge()   // file_lineages(merge, path) gives the branch's lineage
#[test] fn a_merge_that_writes_new_code_has_events_at_the_merge()            // merge_resolved edits a function: body_changed at the merge commit
#[test] fn an_octopus_merge_takes_states_from_each_parent()
#[test] fn merging_unrelated_histories_keeps_both_sets_of_lineages()
// Review Focus 4
#[test] fn commits_that_touch_nothing_readable_produce_no_events_and_no_parsing()
    // a README-only commit, an ignored-file-only commit, a chmod, an empty commit: events == 0 for each; a parse counter (test-only) stays at its value
// lookups
#[test] fn file_lineages_at_an_unchanged_commit_finds_the_earlier_state()    // file edited at c2, read at c9
#[test] fn the_same_content_re_added_later_is_a_different_state()            // delete at c3, identical re-add at c5: lineages at c6 are c5's, not c1's
#[test] fn lineages_at_before_indexing_is_an_error()     // Error::HistoryNotIndexed
#[test] fn an_ignored_path_has_no_lineages_and_changing_the_ignore_set_recomputes()
#[test] fn a_shallow_history_sets_shallow()
```

- [ ] **Step 2: Run them; expect a compile failure**
- [ ] **Step 3: Implement**

Process commits one at a time in walk order (the matcher inside a commit may parse its files in parallel). Each commit is one `put_commit`. A `MatchError::OverBudget { path }` from the matcher becomes `Error::OverBudget { path, seconds }`, and the commit is not written.

- [ ] **Step 4: Run the tests; expect PASS**
- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(history): walk the commit graph into lineages"
```

---

### Task 10: `leyline index` and `leyline lineage`

**Files:**
- Create: `crates/leyline-cli/src/{index,lineage}.rs`
- Modify: `crates/leyline-cli/src/{main,show,render,defs}.rs`, `docs/json.md`, `README.md`
- Test: `crates/leyline-cli/tests/cli.rs`, `crates/leyline-cli/tests/history.rs`

**Interfaces:** the commands.

```
leyline index [REV...]
leyline lineage TARGET [--at REV] [--all] [--json]
```

**`index`** indexes the history reachable from the revisions (default `HEAD`). It prints nothing on stdout in human form; with `--json`, `{"commits": N, "processed": P, "already_done": D, "events": E, "shallow": false}`. On stderr, always: `indexed history: N commits (P processed, D already done), E events`, followed by `; the history is shallow` when it is.

**`lineage`** resolves `TARGET` among the definitions at `REV` (default `HEAD`) exactly as `show` does, after indexing the history reachable from `REV`. Its events come from `events_at(.., REV)` (Task 9), never from the store's `events` directly, so an edit on an unmerged branch is not shown and the order depends only on the history of `REV`. Human output:

```
lineage 3f9a1c0b27de  src/billing/commands.py:cancel_invoice
2026-03-02  a41f9c2  created as src/invoices/service.py:void_invoice
2026-04-17  7be0d31  body changed
2026-06-08  c93a5e0  moved to src/billing/commands.py
2026-06-08  c93a5e0  renamed void_invoice -> cancel_invoice
2026-10-30  e8840ab  identifiers changed: total -> amount
```

- The first line is `lineage`, the short id, two spaces, the address at `REV`.
- One line per event, oldest first: the commit's author date in UTC as `YYYY-MM-DD`, two spaces, the commit's 7-hex id, two spaces, the text.
- Event text: `created as ADDRESS` (with `, copied from ADDRESS` when it was); `body changed`; `identifiers changed: a -> b, c -> d`; `references updated`; `renamed OLD -> NEW` (last name segments); `moved to PATH` (or `moved to ADDRESS` when only its container changed); `moved with its container to ADDRESS`; `members reordered`; `deleted`.
- A guess appends two spaces and `(guess 0.82)`, the score to two decimals.
- `references updated` and `moved with its container` lines are shown only with `--all`.
- Every string passes through `render::clean`.

`--json`:

```json
{
  "lineage": "<32 hex>",
  "address": "src/billing/commands.py:cancel_invoice",
  "commit": "<full id of REV>",
  "events": [
    {
      "commit": "<full id>", "time": "2026-03-02T09:14:00Z", "kind": "created",
      "address": "src/invoices/service.py:void_invoice", "from": null,
      "renaming": [], "copied_from": null, "guess": null
    }
  ]
}
```

`from` is an address or null; `renaming` is a list of `[old, new]` pairs; `copied_from` is a lineage id in hex or null. JSON always carries every event, whatever `--all`.

**`show`** gains a `lineage` line after `address` (the short id, or `-` when the history is not indexed) and a `"lineage"` key at the end of its JSON object (32 hex or null). *Deviation from design 10.1, the plan author's call:* `show` and `defs` do not index history themselves, because that would turn a quarter-second command into a full history walk on first use; `lineage`, `diff` and `dupes` do.

Also fix the path defect parked in part 1: an absolute `PATH` for `defs` through a symlinked directory to a file that is in the commit but not on disk must resolve (canonicalise the longest existing ancestor, append the rest).

- [ ] **Step 1: Write the failing tests**

`history.rs` holds scripted histories with golden output, written inline as expected strings. For this task:

```rust
#[test] fn lineage_of_a_renamed_moved_and_edited_function()   // the six-event history above, built with TestRepo: stdout equals the expected text exactly (dates come from the test kit's fixed clock)
#[test] fn lineage_hides_references_updated_without_all()
#[test] fn lineage_json_matches_the_contract()                // key order; every event present; kind strings
#[test] fn lineage_at_an_older_revision()                     // --at HEAD~2 shows only the events up to it and the address there
#[test] fn lineage_of_an_ambiguous_name_exits_2()
#[test] fn a_guess_is_marked()                                // "(guess 0." in the line of a renamed-and-edited function
#[test] fn index_reports_and_is_idempotent()                  // stderr line; a second run: "(0 processed, N already done)"
#[test] fn index_json()
#[test] fn index_two_revisions()                              // leyline index main feature
#[test] fn show_has_the_lineage_once_indexed_and_a_dash_before()
// Review Focus 3
#[test] fn a_shallow_clone_says_so()                          // stderr ends "; the history is shallow"; the oldest event of a lineage is `created` at the boundary commit
// the parked path defect
#[test] fn an_absolute_path_through_a_symlink_to_a_deleted_file_resolves()
```

- [ ] **Step 2: Run them; expect failures**
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the tests; expect PASS**
- [ ] **Step 5: Document and commit**

`docs/json.md`: the two new shapes and `show`'s new key. `README.md`: a `lineage` example that is real output from a fixture.

```bash
git add -A && git commit -m "feat(cli): montjoie index and montjoie lineage"
```

---

### Task 11: `leyline diff`

Design section 7, without the dependency category, with the reordered category from decision 7.

**Files:**
- Create: `crates/leyline-history/src/diff.rs`, `crates/leyline-cli/src/diff.rs`
- Modify: `crates/leyline-history/src/lib.rs`, `crates/leyline-cli/src/{main,render}.rs`, `docs/json.md`, `README.md`
- Test: `crates/leyline-history/tests/diff.rs`, `crates/leyline-cli/tests/history.rs`

**Interfaces:**
- Produces, in `sorcerer_leyline_history`:

```rust
pub struct SemanticDiff {
    pub added: Vec<String>,                       // addresses at B
    pub removed: Vec<String>,                     // addresses at A
    pub changed: Vec<ChangedDef>,
    pub reordered: Vec<String>,                   // containers, addresses at B
    pub moved: Vec<(String, String)>,             // (address at A, address at B), content identical
    pub references_updated: Vec<String>,          // addresses at B
    pub formatting_only_files: u32,
}
pub struct ChangedDef {
    pub address: String,                          // at B
    pub from: Option<String>,                     // at A, when it differs
    pub kind: EventKind,                          // BodyChanged or IdentifiersChanged
    pub renaming: Vec<(String, String)>,
    pub guess: Option<f64>,
}
pub fn semantic_diff<S: Store + LineageStore>(repo: &Repo, store: &mut S, a: &CommitId, b: &CommitId, options: &Options) -> Result<SemanticDiff, Error>;
```

**Amended during the build.** The interface and the category table below were changed after the first review, which showed the table could hide a rename or a move behind another category. Where this block differs from the text below it, this block wins.

```rust
pub struct SemanticDiff {
    pub added: Vec<String>, pub removed: Vec<String>,
    pub changed: Vec<ChangedDef>,
    pub reordered: Vec<ReorderedDef>,
    pub moved: Vec<MovedDef>,
    pub references_updated: Vec<String>,        // address unchanged, or carried by its container
    pub formatting_only_files: u32,
}
pub struct ReorderedDef { pub address: String, pub from: Option<String>, pub guess: Option<f64> }
pub struct MovedDef { pub from: String, pub to: String, pub references_updated: bool, pub guess: Option<f64> }
```

- *Moved* takes a pair whose address differs, that is not carried by its container, and whose content event is none or `references_updated`; the flag is true when the event is `references_updated`, or when there is no event and the two `shape` hashes differ.
- *Carried* (`moved_with_parent`) suppresses only the moved category: a carried definition is still reported under changed or reordered, with `from`, and counted under references updated.
- A pair's `guess` is the matcher's score, or for a pair that shares a lineage the lowest guess among that lineage's events in the history of exactly one end. Guessed pairs are given to `match_with` as guesses and supply no rename (Task 11b).
- `members_changed` (Task 11b) is not a content change.
- JSON: `reordered` objects have `address`, `from`, `guess`; `moved` objects have `from`, `to`, `references_updated`, `guess`. Human: `members reordered, was ADDRESS`; `A -> B  (references updated)`; `1 file` in the singular.

**Pairing** (design 7). Index the history reachable from both commits. Take `changed_paths(a, b)` restricted to language files not ignored. Definitions at `a` and `b` in those files that share a lineage are paired. What is left unpaired on each side goes through `match_commit`'s steps 1 to 7 between the two trees (step 1 pairs a definition whose address exists at both ends but whose lineages differ, such as one deleted and later restored), with the renames implied by the lineage pairs as the starting `Renames`. (This second step is what pairs a function deleted and later restored.) This is `match_with` from Task 8, given the lineage pairs.

**Categories.** Each pair, and each unpaired definition, lands in exactly one, tested in this order:

| Category | Rule |
|---|---|
| added, removed | unpaired |
| changed | the content event between the two versions is `body_changed` or `identifiers_changed` (computed as in Task 8, under the diff's renames) |
| reordered | a container whose continuing members are in a different order |
| moved | the address differs and the `shape` hashes are equal |
| references updated | the content event is `references_updated` |
| unchanged | none of the above; not reported |

A definition carried by a moved or renamed container is reported only if it lands in *changed*; the container itself is reported in *moved*. `formatting_only_files` counts changed language files in which no definition is added, removed, changed, reordered, moved or reference-updated.

**Human output** of `leyline diff A [B] [--all] [--json]` (`B` defaults to `HEAD`):

```
Added (2)
  src/billing/refunds.py:refund_total
  src/billing/refunds.py:RefundPolicy
Removed (1)
  src/billing/legacy.py:old_total
Changed (3)
  src/billing/commands.py:cancel_invoice        body changed
  src/billing/ports.py:InvoiceRepository.save   identifiers changed: row -> record
  src/billing/totals.py:net_total               body changed, was src/invoices/totals.py:total  (guess 0.74)
Reordered (1)
  src/billing/commands.py                       members reordered
Moved or renamed, content identical (2)
  src/invoices/service.py:void_invoice -> src/billing/commands.py:void_invoice
  src/billing/util.py:fmt -> src/billing/util.py:format_amount
References updated only: 9
Formatting, comments and docs only: 41 files
Not reported yet: changes through a dependency (part 3).
```

- A section with nothing in it is omitted, except the last three lines, which are always printed.
- Within a section, lines are sorted by address at `B` (at `A` for Removed). The second column is padded to the widest address in that section plus two spaces.
- `--all` lists the addresses under `References updated only`, indented two spaces.
- Identical commits print only the last three lines, with zeros.

`--json`: one object with keys in this order: `from`, `to` (full commit ids), `added`, `removed`, `changed` (objects with `address`, `from`, `kind`, `renaming`, `guess`), `reordered`, `moved` (objects with `from`, `to`), `references_updated`, `formatting_only_files`, `dependency_half` (`false`).

- [ ] **Step 1: Write the failing tests**

```rust
// diff.rs (history crate)
#[test] fn each_category_gets_its_definitions()             // one history exercising all six; assert each list exactly
#[test] fn a_reformatted_file_counts_as_formatting_only()   // quotes and blank lines changed: formatting_only_files == 1, every list empty
#[test] fn a_docstring_only_change_is_formatting_only()
#[test] fn deleted_then_restored_is_unchanged_between_the_ends()   // lineage differs; the second pairing step pairs them; nothing reported
#[test] fn renamed_across_several_commits_is_one_moved_pair()
#[test] fn a_moved_class_reports_the_class_not_its_methods()
#[test] fn a_moved_class_with_one_edited_method_reports_both()     // class in moved, the method in changed with `from`
#[test] fn the_diff_is_the_same_in_either_indexing_order()
#[test] fn diffing_a_commit_with_itself_is_empty()
#[test] fn b_before_a_is_the_mirror_image()                 // added and removed swap; moved pairs reverse
// history.rs (cli)
#[test] fn diff_human_output_is_exact()                     // a fixture history; stdout equals the expected text
#[test] fn diff_all_lists_reference_updates()
#[test] fn diff_json_matches_the_contract()
#[test] fn diff_of_identical_commits_prints_three_lines()
#[test] fn diff_with_an_unknown_revision_exits_1()
```

- [ ] **Step 2: Run them; expect a compile failure**
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the tests; expect PASS**
- [ ] **Step 5: Document and commit**

```bash
git add -A && git commit -m "feat: montjoie diff, the semantic diff between two commits"
```

---

### Task 11b: Event precision

Added during the build, from two concerns the diff's implementer raised and its reviewer
confirmed. Three changes to what a content event says, then their consequences in the
`lineage` and `diff` commands.

**Files:**
- Modify: `crates/leyline-lang/src/parsed.rs` (and `normalize.rs` if the walker needs a flag)
- Modify: `crates/leyline-store/src/lineage.rs` (`EventKind`), `sqlite_lineage.rs` if a schema version must move
- Modify: `crates/leyline-history/src/matching/{mod,events,state}.rs`, `src/params.rs`, `src/diff.rs`, `src/lineage/merge.rs` (the set of content events only), `src/lineage/commit.rs` only where it calls the matcher
- Modify: `crates/leyline-cli/src/{lineage,diff,render}.rs`, `docs/json.md`, `README.md`
- Test: `crates/leyline-lang/tests/` (or the unit tests beside `parsed.rs`), `crates/leyline-history/tests/{matching,lineage,diff}.rs`, `crates/leyline-cli/tests/history.rs`

#### Part A. A guessed link never supplies a rename

Today `match_with` treats every given pair as certain and records the rename it shows.
The diff gives it pairs that share a lineage, including pairs whose lineage was carried
across by a guess. So a rename the engine is not sure of (`total -> net_total`, a function
renamed and edited in one commit) is used to explain other definitions, and a definition
whose `obj.total` became `obj.net_total` lands under "references updated only", which is
a count. A real change is hidden on the strength of a guess. `match_commit` already has
the right rule for its own guesses: step-6 links record no rename.

```rust
/// A pair already known before matching.
pub struct GivenPair {
    pub old: (usize, usize),
    pub new: (usize, usize),
    /// Some when the link is a guess. A guessed pair records no rename, and its Outcome
    /// carries this score (the lower, if the matcher has its own).
    pub guess: Option<f64>,
}
pub fn match_with(old: &Side, new: &Side, paired: &[GivenPair], renames: Renames) -> Result<Matching, MatchError>;
```

`semantic_diff` passes each lineage pair with the guess it already computes for it (the
lowest guess among the lineage's events in the history of exactly one end), and takes the
pair's guess from the `Outcome`.

#### Part B. "References updated" is judged identifier by identifier

Today the event is `references_updated` only when substituting the renames everywhere in
the old text gives the new text. Renames are by name, so one unrelated identifier with the
same name defeats it: with `total -> net_total` recorded and a caller that still reads
`invoice.total` while its call to `fmt` became `format_amount`, the substitution turns
`invoice.total` into `invoice.net_total`, the texts differ, and the caller comes out
`identifiers_changed` with an empty list.

Rule, in `events.rs`'s content event, in this order:
1. shapes equal: no content event;
2. the existing own-rename check: no content event;
3. the old `shape_under(renames)` equals the new shape: `references_updated`;
4. **new:** the skeletons are equal, and every pair of `identifiers()` that differs
   position by position is a recorded name rename (`renames.names` holds old -> new):
   `references_updated`;
5. the skeletons are equal: `identifiers_changed`, with the differing pairs less those in
   `renames`, as now;
6. otherwise `body_changed`.

#### Part C. `members_changed`

A container's `shape` holds a `$hole` for each member, so a file or class that gains or
loses a member has a different `shape` and today gets `body_changed`. In `lineage` every
file reads "body changed" each time a function is added; in `diff` every such file is
listed under Changed, beside the added function itself.

- `sorcerer-leyline-lang`: a new question on `ParsedFile`,
  `pub fn shell_under(&self, index: usize, renames: &Renames) -> Result<Option<Hash>, OverBudget>`:
  the hash of the definition's `shape` text under the renames with every run of adjacent
  `$hole` siblings written as one. (Adjacent means consecutive in the normalised text; a
  comment between two members is already dropped, so they are adjacent.) It has its own
  hash flavour, so it never equals a `shape`. It is not stored.
- `sorcerer-leyline-store`: `EventKind::MembersChanged`, string `members_changed`.
- `events.rs`: for a definition that has members on either side and whose shapes differ,
  before rules 3 to 6 above: if the old `shell_under(no renames)` equals the new one, the
  content event is `members_changed`; if the old `shell_under(renames)` equals the new
  `shell_under(no renames)`, it is `references_updated`. Otherwise rules 3 to 6 as they
  are. A member added between two statements where no member stood changes the shell and
  stays `body_changed`: the interleaving of code and definitions did change.
- `lineage/merge.rs`: `members_changed` joins the content events that a merge drops when a
  parent already holds the lineage with that `shape`.
- `params.rs`: a new constant `EVENTS_VERSION: u32 = 2`, added at the end of
  `fingerprint()`, so stores built before this recompute their lineages.
- `leyline lineage`: prints `members changed`; like `references updated`, the line is
  shown only with `--all`. JSON carries every event as before.
- `leyline diff`: `members_changed` is not a content change. A pair whose only content
  event is `members_changed` is unchanged, or moved when its address differs and it is
  not carried. The moved entry's `references_updated` flag becomes: true when the content
  event is `references_updated`, or when there is no content event and the two `shape`
  hashes differ; false otherwise (so a moved container that only gained a member is not
  flagged).

#### Tests

```rust
// lang
#[test] fn shell_ignores_how_many_members_stand_together()     // class with 1 method vs 3 methods: equal shell, different shape
#[test] fn shell_sees_a_member_added_where_none_stood()        // stmt; stmt  ->  stmt; def; stmt : different shell
#[test] fn shell_sees_a_statement_moved_across_a_member()
#[test] fn shell_under_renames_follows_a_renamed_name()
#[test] fn shell_of_a_definition_without_members_changes_with_its_body()
// matching
#[test] fn adding_a_method_is_members_changed_on_the_class()
#[test] fn adding_a_function_is_members_changed_on_the_module()
#[test] fn adding_a_function_and_an_import_is_body_changed_on_the_module()
#[test] fn removing_a_member_is_members_changed()
#[test] fn a_guessed_given_pair_records_no_rename()             // Part A, through match_with
#[test] fn a_certain_given_pair_still_records_its_rename()
#[test] fn an_unrelated_identifier_of_the_same_name_does_not_defeat_references_updated()   // Part B: the invoice.total case
#[test] fn a_renamed_reference_beside_a_real_identifier_change_is_identifiers_changed()   // Part B must not swallow a real change: one pair is a rename, another is not -> identifiers_changed listing only the other
// lineage
#[test] fn a_file_gaining_a_function_records_members_changed()
#[test] fn changing_the_events_version_recomputes()             // or assert the fingerprint lists EVENTS_VERSION last
// diff
#[test] fn a_file_that_gains_a_function_is_not_listed_as_changed()      // only the function, under Added
#[test] fn a_guessed_rename_does_not_hide_a_reference_change()          // Part A end to end: obj.total -> obj.net_total is under changed
#[test] fn a_moved_class_that_gained_a_method_is_moved_and_not_flagged()
// cli
#[test] fn lineage_hides_members_changed_without_all()
```

Update every existing expected output these changes move (matching tests, lineage tests,
the CLI goldens, the README examples and the tests that assert them), and say in the
report which moved and why. An existing expectation that moves for a reason not in this
brief is a finding: stop and report it.

#### Measure and report (no assertions)

Release build, both corpora (`target/corpora/httpx`, `target/corpora/olifant`, read-only,
store under `target/`): full-history index time and event counts by kind before and after
(how many `body_changed` became `members_changed`; any other kind that moved, and why);
the httpx `0.23.0..0.28.1` diff's category counts before and after (Changed was 553).
Zero lost and zero shared lineages must still hold.

- [ ] Step 1: write the failing tests
- [ ] Step 2: run them; expect failures
- [ ] Step 3: implement, part by part (A, B, C), running the focused tests as you go
- [ ] Step 4: run the whole suite; expect PASS
- [ ] Step 5: document (`docs/json.md`: the new kind, the `lineage --all` rule, the moved flag's wording, which the last review found narrower than the rule: it is set when the text differs only by renamed names, the definition's own rename included; `README.md` examples regenerated) and commit

```bash
git add crates docs/json.md README.md && git commit -m "feat: members changed, and guesses never supply a rename"
```

**Amended after its review.** Part C's first rule (a "shell" hash with each run of adjacent holes written as one) let a statement move across a member unseen. It was replaced: `members_changed` means the two `shape` texts are equal once the holes of the members that came and went are left out (`ParsedFile::shape_without(index, without, renames)`, equal to `shape_under` when `without` is empty; a node left with no content is left out too). Under it, a member added between two statements is `members_changed`, and a statement moved across a member is `body_changed`.

---

### Task 12: `leyline dupes`

**Files:**
- Create: `crates/leyline-cli/src/dupes.rs`
- Modify: `crates/leyline-cli/src/{main,render}.rs`, `docs/json.md`, `README.md`
- Test: `crates/leyline-cli/tests/history.rs`

**Interfaces:** `leyline dupes [PATH] [--at REV] [--json]`.

A **group** is two or more definitions at `REV` with the same `tree` hash, of the same kind, not modules, each with `size >= DUPES_MIN_SIZE`, in different lineages. (`tree`, not `shape`: two classes are copies only if their members are.) A definition inside a container that is itself in a group is not listed again. `PATH` keeps groups with at least one member under it. Groups are ordered by `size * (members - 1)` descending, then by their first address; members by address.

```
3 copies, size 41  9f2c61d0a7be
  src/importers/north.py:parse_row
  src/importers/south.py:parse_row
  src/importers/west.py:parse_row
2 copies, size 28  51d0c3aa9e04
  ...
12 groups, 31 definitions, 1,204 items duplicated
```

The last line is always printed (`0 groups, 0 definitions, 0 items duplicated`); "items duplicated" is the sum over groups of `size * (members - 1)`, with thousands separators. `--json`: `{"commit": …, "groups": [{"tree": "<64 hex>", "size": 41, "definitions": ["…"]}], "items_duplicated": 1204}`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn copies_are_grouped_and_ordered()            // three copies of a 30-item function and two of a 60-item one: the 60-item group first
#[test] fn small_definitions_are_not_reported()        // two identical 5-item functions: 0 groups
#[test] fn classes_with_the_same_shell_and_different_methods_are_not_copies()
#[test] fn an_identical_class_is_one_group_not_one_per_method()
#[test] fn modules_are_not_reported()                  // two identical files: their functions group, the modules do not
#[test] fn the_path_filter_keeps_groups_touching_it()
#[test] fn dupes_json_matches_the_contract()
#[test] fn the_summary_line_is_always_printed()
```

- [ ] **Step 2: Run them; expect failures**
- [ ] **Step 3: Implement.** `dupes` needs the history indexed for `REV` (to tell lineages apart); it indexes it first.
- [ ] **Step 4: Run the tests; expect PASS**
- [ ] **Step 5: Document and commit**

```bash
git add -A && git commit -m "feat(cli): montjoie dupes"
```

---

**Task 12, amended during the build.** In `dupes` a definition's size is its whole size (its own plus everything inside it): the minimum, the ordering, the total and the display all use it, because a class's stored `size` covers only its header. A group is left out only when every member is inside a container that is itself in a group; otherwise all members are listed and the nested ones count as one in the weight. The summary line uses the singular for a count of one.

---

### Task 12b: A copy's source, wherever it is

Added during the build. Design 6.3: "A definition that still exists is never the source of
a move. If a new definition equals a surviving one, the new one is `created` with
`copied from`." The matcher only sees the files a commit touches, so today a copy is
recognised only when the commit also touches the file it was copied from. The usual copy
(a function pasted into a new file, the original's file untouched) is `created` with no
`copied_from`. This task finds the source among the files the commit did not touch.

**Files:**
- Modify: `crates/leyline-store/src/lib.rs` (the `Store` trait), `sqlite.rs` (an index on `tree`; the schema version moves, the store is a cache), `tests/`
- Create: `crates/leyline-history/src/lineage/copies.rs`
- Modify: `crates/leyline-history/src/lineage/{mod,commit}.rs`
- Test: `crates/leyline-history/tests/lineage.rs`, `crates/leyline-cli/tests/history.rs` (one test through the binary)

**Interfaces:**
- Produces, on `Store`:

```rust
/// Every cached definition with this `tree` hash, as (blob, language, index), in a fixed
/// order (blob bytes, then language, then index).
fn defs_with_tree(&self, tree: &Hash) -> Result<Vec<(Vec<u8>, String, u32)>, StoreError>;
```

(Use the crate's own id types where it has them; the shape above is the content.)

**The rule.** After a commit's definitions are matched (and, at a merge, after the merge
rules have run), for each definition that is `created` with no `copied_from` and that did
not take a lineage from another parent:

1. Candidates are the definitions whose `tree` equals its `tree`, of the same kind, that
   are **in the first parent's tree in a file this commit leaves unchanged**, not ignored,
   of a language the engine reads. (Files the commit changed were already seen by the
   matcher; their answer stands.) A module is never a candidate and never a copy.
2. A tiny definition (`size < MIN_SIZE`) is a copy only of a candidate with the same full
   name. This is the matcher's tiny rule; without it every `X = 0` would be a copy.
3. Among several candidates choose: the same full name; then the longest common leading
   path with the copy's path; then the smaller (path, index).
4. `copied_from` is the chosen candidate's lineage, read from the first parent's state of
   its file.

`tree` is used for every definition, with or without members: for a container it covers
the members (two classes are copies only if their members are); for a definition without
members equal `tree` means equal `shape`.

**Finding candidates without scanning the tree for nothing.** Ask the store for
`defs_with_tree` first. Only when it returns something other than the definition itself
does the commit need the first parent's path-to-blob listing (`files_at`, or whatever the
root commit already uses), read once per commit and only then. The store holds blobs from
every indexed commit, including branches that are not ancestors of this one; a candidate
counts only if its blob is at some path in the first parent's tree, so the answer does not
depend on what else has been indexed.

**The event.** The `created` event carries `copied_from` as it does today when the matcher
finds the source. Nothing else changes: the original has no event.

- [ ] **Step 1: Write the failing tests**

```rust
// store
#[test] fn defs_with_tree_finds_every_holder_in_a_fixed_order()
// lineage.rs
#[test] fn a_copy_into_a_new_file_names_its_untouched_source()        // a.py untouched, b.py new with the same function: created, copied_from a.py's lineage
#[test] fn a_copied_class_needs_the_same_members_to_be_a_copy()       // same header, one method differs: no copied_from
#[test] fn a_tiny_copy_needs_the_same_name()                          // X = 0 in a.py; Y = 0 added in b.py: none. X = 0 added in b.py: copied
#[test] fn a_source_in_an_ignored_file_is_not_a_source()
#[test] fn among_several_sources_the_same_name_then_the_nearest_path_wins()
#[test] fn a_source_on_an_unmerged_branch_is_not_a_source()           // the same function exists only on branch B; main adds it: no copied_from, whether B was indexed first or not
#[test] fn a_copy_made_at_a_merge_names_a_source_in_the_first_parents_tree()
#[test] fn a_moved_function_is_not_a_copy()                           // the source is gone in this commit: moved, as before
#[test] fn a_commit_with_nothing_created_reads_no_tree()              // a test-only counter of tree listings stays put
// cli
#[test] fn lineage_says_copied_from_an_untouched_file()               // exact output: created as b.py:f, copied from a.py:f
```

- [ ] **Step 2: Run them; expect failures**
- [ ] **Step 3: Implement**
- [ ] **Step 4: Run the whole suite, the generated histories included; expect PASS.** If the generated-history sweep fails, that is a finding: report the seed and script.
- [ ] **Step 5: Measure and report (no assertions).** Release build, both corpora, store under `target/`: full-history index time before and after, how many `created` events carry `copied_from` before and after, and how many commits needed the tree listing. If indexing slows by more than about a tenth, say where the time goes.
- [ ] **Step 6: Commit**

```bash
git add crates/leyline-store crates/leyline-history crates/leyline-cli && git commit -m "feat(history): a copy names its source in files the commit did not touch"
```

---

### Task 13: A history for every rule, and the properties

Design section 11: each rule in 6.3 has a scripted history; the rename and determinism properties hold. Tasks 8 to 11 tested the pieces; this task tests them through the binary on whole histories and closes the Review Focus items.

**Files:**
- Modify: `crates/leyline-cli/tests/history.rs`
- Create: `crates/leyline-cli/tests/properties.rs`

- [ ] **Step 1: Write the histories**

One test per row. Each builds a history with `TestRepo`, runs `leyline lineage … --json --all` or `leyline diff … --json`, and asserts the events or lists exactly. Use Python unless the row says Haskell.

| Test | History | Asserts |
|---|---|---|
| `pass_1_rename` | rename a function, body untouched | one `renamed` event |
| `pass_1_move` | `git mv` a file | module `moved`; functions `moved_with_parent` |
| `pass_2_recursive_rename` | rename a recursive function and its calls | `renamed` on it; `references_updated` on callers |
| `pass_2_module_move` | move a module and update three importers | importers `references_updated`; diff: 0 changed |
| `pass_3_rename_and_edit` | rename and edit in one commit | `renamed`, `body_changed`, both guesses with a score |
| `pass_3_file_split` | split a file in two, each half keeping its functions | every function `moved`; no `created` |
| `copy_rule` | copy a function to a new file | original untouched; the copy `created` with `copied_from` |
| `tiny_rule` | delete `A = 0`, add `B = 0` elsewhere | `deleted` and `created`, no link |
| `tie_break_same_name` | two identical functions; one moves | the same-named one is the one that moved |
| `merge_clean` | two branches edit different functions; merge | events on the branch commits; none on the merge |
| `merge_with_resolution` | both branches edit one function; the resolution differs from both | `body_changed` at the merge |
| `octopus` | three branches merged at once | lineages from all three continue |
| `unrelated_histories` | merge a repository with no common root | both sets of lineages present |
| `delete_and_restore` | delete a function, restore it three commits later | lineage: `deleted`, and a new lineage `created`; diff across the whole span: nothing |
| `reorder` | swap two decorated functions | `reordered` on the module; diff: Reordered (1) |
| `haskell_draft_to_conjure` | Haskell: move `Server/Draft.hs` to `Server/Conjure.hs`, rename the module in its header and in two importers | module `moved`; importers `references_updated` |
| `haskell_pragma` | Haskell: add `{-# INLINE f #-}` between `f`'s signature and equations | one lineage for `f`, `body_changed`; no `f#2` |
| `case_only_rename` | rename `util.py` to `Util.py` (use `git mv -f`; skip with a notice if the file system refuses) | module `moved` |
| `file_becomes_directory` | replace `a.py` with `a/__init__.py` holding the same functions | functions `moved`, or `moved_with_parent`; none `created` |
| `awkward_paths` | a file named `my dir/café.py`, then renamed to a name containing a tab | lineage continues; human output shows the tab escaped |

- [ ] **Step 2: Write the properties** (`properties.rs`)

```rust
#[test] fn mechanical_rename_property()
    // for each of 10 functions in the Python formatter corpus: build a history that renames it and every reference to it
    // (a whole-word replacement over the corpus files). diff reports it under moved, its callers under references updated, and 0 changed.
#[test] fn mechanical_module_move_property()
    // for each of 3 modules of a small package fixture: git mv it and rewrite its importers. 0 changed, 0 added, 0 removed.
#[test] fn output_is_identical_across_threads_and_indexing_orders()
    // a 60-commit generated history with two branches: `lineage --json` for every definition at HEAD and `diff --json` root..HEAD are byte-identical for
    // (1 thread | 8 threads) x (index HEAD | index branch-a then HEAD | index HEAD then branch-a), each into a fresh store
#[test] fn an_interrupted_index_matches_an_uninterrupted_one_through_the_binary()
    // run `leyline index <mid>` then `leyline index HEAD`; compare every lineage's JSON with a fresh one-shot index
```

- [ ] **Step 3: Run them; fix what fails in the code, not the tests**

Run: `cargo test -p sorcerer-leyline --test history --test properties`

If a row cannot pass without contradicting the design, stop and report it with the two outputs; do not weaken the row.

- [ ] **Step 4: Commit**

```bash
git add -A && git commit -m "test: a scripted history for every matching rule, and the properties"
```

---

### Task 14: The real histories

**Files:**
- Modify: `crates/leyline-cli/tests/corpus.rs`, `.github/workflows/ci.yml`, `docs/design/2026-11-14-engine-m1-lineage-and-diff.md` (sections 6.3 and 11), `crates/leyline-history/src/params.rs`
- Create: `docs/plans/2026-11-14-engine-m1-part2-outcome.md`

- [ ] **Step 1: Write the acceptance tests** (all `#[ignore]`, release binary, fresh stores under a temp directory)

```rust
#[test] #[ignore] fn full_histories_index_and_are_deterministic()
    // each corpus: `index` at the pinned commit with 1 and 8 threads into fresh stores; `diff --json <root>..<pinned>` and `lineage --json` for 50 fixed definitions are byte-identical
#[test] #[ignore] fn labelled_facts_hold()
    // for each corpus and each fact of set "held-out":
    //   continues: file_lineages at `commit` for `to` == file_lineages at commit^ for `from`
    //   created:   the lineage of `to` at `commit` has its `created` event at `commit` and no non-guess continuation
    //   deleted:   the lineage of `from` at commit^ has a `deleted` event at `commit`
    // assert: correct / total >= 0.90 for each corpus; and zero facts where the engine reports a link WITHOUT the guess mark that the fact says is wrong.
    // print every failing fact with what the engine reported.
#[test] #[ignore] fn the_named_olifant_facts_hold()
    // Draft.hs -> Conjure.hs continues; BlockJev -> BlockDecide -> Order continues; the magic circle's definitions are deleted at 7f845c3
#[test] #[ignore] fn report_history_timings()
    // prints, per corpus: commits, events, cold `index` time, warm `index` time, and the median `lineage` time over 50 definitions. Only reports.
```

- [ ] **Step 2: Run on the tuning half first**

A helper flag (`LEYLINE_FACTS=tune`) runs `labelled_facts_hold` on the tuning half. Adjust `MIN_SIZE`, `SIMILARITY_THRESHOLD`, `SKELETON_FLOOR` and `MODULE_OVERLAP` only against that half, and only if it is under the bar. Do not look at held-out failures while tuning.

- [ ] **Step 3: Run the acceptance tests**

Run: `scripts/fetch-corpora.sh && cargo test --release -p sorcerer-leyline --test corpus -- --ignored --nocapture`

**If the held-out bar is missed, or a wrong link is unmarked, stop and report** the failing facts; do not change the facts, the bar, or the held-out half. A fact that turns out to be wrong about the history is reported too, for the owner to correct.

- [ ] **Step 4: Check the design's timings**

Design section 11, criterion 3: Olifant's full history indexes in under two minutes, an index with nothing new takes under a second, and `lineage` answers in under 200 ms. Record the measured figures. If one is missed, report it with a profile of where the time goes; do not change the criterion.

- [ ] **Step 5: Record and commit**

In the design: replace criterion 3's ESTIMATE with the MEASURED figures; in 6.3 state the final values of the four tuned constants. Add the corpus job's new tests to CI. Write the outcome document in the form of part 1's: what exists, the measurements, the acceptance results on both corpora, every decision taken while building, and what is carried into part 3.

```bash
git add -A && git commit -m "test: lineage acceptance on Olifant and httpx; measurements recorded"
```

---

## When this plan is done

`leyline index`, `lineage`, `diff` and `dupes` work on any Python or Haskell repository. Hand over with: the acceptance results on the held-out facts, the timings, and a request that the owner review the two labelled-fact files (Task 5), since they were drafted by the builder. Then part 3.

---

## Amended after the final review

The whole-branch review found places where this plan was wrong or silent. The code
follows the corrections below; the task text above is left as it was written.

- **Task 11, `references_updated`.** The plan made it a list of addresses and said it
  carries no guess. A pairing made as a guess could then sit in a bare count. It is
  `Vec<UpdatedDef { address, guess }>`; in JSON, objects with `address` and `guess`; in
  human output an entry with a guess is always listed under the count, with its score.
- **Task 11, carried definitions.** "Carried suppresses only the moved category" hid a
  method renamed inside a file or class that moved. A definition is carried only when
  it has `moved_with_parent` and its own name is the same at both ends.
- **Task 10, hidden lines.** `references updated`, `members changed` and `moved with its
  container` lines are left out of `lineage` without `--all` only when they carry no
  guess.
- **Task 9, shallow clones.** A commit indexed while a parent was missing is marked; when
  its parents are present the stored lineages are cleared and computed again.
- **Task 9, merges.** A merge's container is `reordered` when its members' order
  differs from some parent's order of the members the two share, unless one parent, by
  itself, holds every member the merge did not create, in the merge's order. (The first
  fix wave's narrower rule, "every continuing member", hid real reorders and was
  replaced in the second fix round.)
- **Task 12b, copies.** "A module is never a copy" is withdrawn: a file can be a copy of
  a file. A tiny file never is.
- **Task 8, the follow pass.** Its score is the overlap capped by the lowest guess among
  the member links counted.
- **Task 8, similarity.** Each definition keeps its 64 best candidates
  (`SIMILAR_CANDIDATES`), so memory does not grow with the square of a commit's size.
- **Lineage parameters.** They also cover each language's `language.toml` and `tags.scm`
  and `MAX_FILE_BYTES`; `DUPES_MIN_SIZE` is not among them. `EVENTS_VERSION` is 4 and
  the rule for raising it is written at the constant and in `docs/store.md`. The store's
  schema version is 6: it records, per language, the fingerprint of the data files its
  cached definitions were extracted under, and drops them when it differs.
- **The ignore file.** `.leyline/ignore` is read only when it is a regular file, and no
  ignore file over 1 MB is read.
- **The acceptance test.** It also inspects a failing `continues` fact for a link made
  without a guess, and a `deleted` fact requires that no definition of the commit holds
  the lineage.
