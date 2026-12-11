# Engine M1 part 3: the dependency half. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** For a commit the user asks about, store which Python definition uses which, give every definition a `meaning` hash, and list in `leyline diff` the definitions changed through a dependency, grouped by cause.

**Architecture:** A new crate, `sorcerer-leyline-deps`, in two layers: a core that turns a tree's parsed files and an index into names by position, a graph and `meaning` hashes; and a runner that exports a tree and runs the language's indexer. What the index says is cached by tree in a second store file; everything else is derived when asked. The diff's new category is an overlay computed after the syntactic diff, which it never changes.

**Tech Stack:** Rust stable (edition 2024), the existing workspace; new crates `scip` and `petgraph` from crates.io; `scip-python` 0.6.8 as an outside tool; SQLite through `rusqlite` as today.

**Spec:** `docs/design/2026-11-17-engine-m1-part3-dependency-half.md` ("the design"). It builds section 8 of `docs/design/2026-11-14-engine-m1-lineage-and-diff.md` ("the main design"). Section numbers below are the design's unless they say "main".

## Global Constraints

- **Frozen:** no change to `crates/leyline-history/src/params.rs`, to anything under `crates/leyline-history/src/matching/`, to `EVENTS_VERSION`, or to any stored event. `lineage --json` output must not change.
- **No existing hash moves:** nothing in `languages/*/language.toml` or `languages/*/tags.scm` changes; `crates/leyline-lang/tests/pinned_hashes.rs` passes untouched.
- **The syntactic lists do not depend on the dependency half:** with `--no-deps`, with no indexer and with one, `added`, `removed`, `changed`, `reordered`, `moved`, `references_updated` and `formatting_only_files` of `diff --json` are byte-identical.
- **No language name in the core.** `crates/leyline-lang/src/registry.rs` stays the only file that names a language. What the dependency half knows about Python is in `languages/python/deps.toml`.
- **The engine installs and fetches nothing.** It never calls `npm`, `npx`, `pip` or `uv` and never uses the network. The only program it runs is the indexer the user installed.
- **Determinism:** the export path, the machine, the thread count and map iteration order must not reach any output. Sort before writing; use `BTreeMap`/`BTreeSet`.
- **New dependencies:** `scip` and `petgraph` only, from crates.io. Ask before adding any other.
- **`scip-python`** is the copy at `spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python` (0.6.8). Never install globally, never `npx`.
- **Other repositories are read-only.** Stores, exported trees and reports for them go under this repository's `target/`.
- **No personal names** in any committed file. The second project is "a 582-file Django project"; none of its paths, names or commit ids is committed.
- **The fact files are not yours to read.** Nothing under the directory `LEYLINE_DEPS_FACTS_DIR` names is opened by a builder or reviewer before Task 13.
- **Checks before every commit:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`.
- **Commits** end with the trailer your session specifies.

## Review Focus

Inputs the design implies and no golden path exercises. Each has a test in the task named.

1. **A tree with a symlink, a submodule, or a crafted entry name (`..`, a name containing `/`, `.git`).** The export writes regular files only and never outside its directory. (Task 7)
2. **An index that is not what was expected:** empty, truncated, not protobuf, with documents for files not in the tree, with a column past the end of its line. The dependency half is unavailable with a reason, or the occurrence is counted and ignored; nothing panics and nothing is cached. (Tasks 4, 7 and 8)
3. **A file the engine does not read** (over 1 MB, matched by `.leyline/ignore`) that other files refer to. References into it are "not a definition"; changing the ignore set costs no indexer run. (Task 8)
4. **A run that was interrupted**, leaving an exported tree behind. The next run removes what it finds at its export path before writing. (Task 8)
5. **`A` and `B` with the same tree, or with no file of an indexed language.** One indexer run at most, an empty category, and a `dependency_half` entry that says so. (Task 10)

## File Structure

| File | Responsibility |
|---|---|
| `languages/python/deps.toml` | The indexer, its isolation, `binds`, `implied_members`, the column unit |
| `crates/leyline-lang/src/registry.rs` | Also embeds each language's `deps.toml`, if it has one |
| `crates/leyline-lang/src/names.rs` | A definition's identifier leaves and own-name ranges; the `meaning` walk |
| `crates/leyline-deps/src/index.rs` | The index model, reading SCIP, columns to bytes |
| `crates/leyline-deps/src/positions.rs` | What the index says, by position (8.3, 8.6); its byte encoding |
| `crates/leyline-deps/src/graph.rs` | Names classified against definitions; edges; counts (8.3, 8.4) |
| `crates/leyline-deps/src/meaning.rs` | `meaning` hashes, cycles, hashing under renames (8.5, 8.7) |
| `crates/leyline-deps/src/config.rs` | `deps.toml` parsed |
| `crates/leyline-deps/src/runner.rs` | Finding and running the indexer (8.2) |
| `crates/leyline-deps/src/tree.rs` | The dependency half of one commit: cache, export, run, derive |
| `crates/leyline-deps/src/through.rs` | Changed through a dependency, with causes (8.7) |
| `crates/leyline-deps/src/testing.rs` | Hand-made indexes, behind the feature `testing` |
| `crates/leyline-store/src/deps.rs`, `sqlite_deps.rs` | `DepsStore` and its SQLite file |
| `crates/leyline-history/src/repo.rs` | `Repo::export_tree` |
| `crates/leyline-history/src/diff.rs` | `SemanticDiff` also carries its pairs and renames |
| `crates/leyline-cli/src/deps.rs`, `doctor.rs` | Shared command plumbing; `leyline doctor` |
| `crates/leyline-cli/tests/deps.rs` | Scripted histories with a fake indexer |
| `crates/leyline-cli/tests/deps_corpus.rs` | The real indexer on httpx; the measurement harness |

Dependency order of crates: `lang` ← `store` ← `history` ← `deps` ← `cli`.

---

### Task 1: The spike

Throwaway code and a findings document. No product code.

**Files:**
- Create: `spikes/2026-11-part3-resolution/isolate.sh`, further scripts as needed there
- Create: `docs/spikes/2026-11-17-engine-m1-part3.md`
- Modify: `docs/design/2026-11-17-engine-m1-part3-dependency-half.md` (section 12 results; replace each ASSUMPTION it settles)

Reuse `target/spike/` (the httpx clone, the three exported tags, `scip2json`, `empty-env.json`) as `spikes/2026-11-engine-m1/README.md` describes. `uv` may be used only to reproduce the old recipe as the baseline.

- [ ] **Step 1: Isolation the engine can make itself.** Find a way to run `scip-python index` that needs no program but the indexer (and whatever it needs itself, such as `node`) and that gives, on httpx `0.23.0`, `0.25.0` and `0.28.1`, exactly the set of in-repository references the first spike's recipe gives (compare with `spikes/2026-11-engine-m1/scip_compare.py`; recall 1.0000 and 0 extra). Try, in this order: (a) `--environment` plus a child `PATH` holding only the directories of the indexer and of `node`; (b) a hand-made environment directory (`pyvenv.cfg`, `bin/`) first on `PATH` with `VIRTUAL_ENV` set; (c) either with a `python3` found on the user's `PATH`. Record the first that passes, as the exact child environment and arguments. If only (c) passes, say which interpreter properties matter. If none passes: stop and report BLOCKED.
- [ ] **Step 2: Two paths.** Index one tag exported at two different directories with the recipe; show that documents, relative paths, ranges and symbols are identical once `project_root` is set aside.
- [ ] **Step 3: The column unit.** Index a small file with a line such as `é = f("😀"); g()` and record whether columns count bytes, UTF-16 units or code points, and whether the index says so (`position_encoding`).
- [ ] **Step 4: Module references.** On httpx 0.28.1, list every occurrence of a symbol ending in `/__init__:` outside import statements, and every form of symbol string seen for one module (definition, absolute import, relative import, attribute use). State a rule that maps each to its file, and how many it leaves unmatched.
- [ ] **Step 5: Small facts.** Record: what `scip-python --version` prints; what the indexer does and exits with on an empty tree and on a tree with a syntax error; whether an occurrence can span lines; the symbol of a keyword argument's name at a call site.
- [ ] **Step 6: Write the findings** into `docs/spikes/2026-11-17-engine-m1-part3.md` (method, numbers, the recipe) and the results into the design's section 12 table, in the form the main design's section 12 uses ("**Spike result (date): passed, ...**").
- [ ] **Step 7: Commit** (`spike: part 3 isolation, columns and module references`).

---

### Task 2: The blind facts (run by the controller, not an implementer)

Section 9, "Facts, written blind" and "Who does what". Nothing of Tasks 3 to 13 may exist when the writers read.

- [ ] **Step 1:** Dispatch one writer agent for httpx (`target/corpora/httpx` at `26d48e0634e6ee9cdc0533996db289ce4b430177`) and one for the second project (a read-only clone under `target/`, at the commit the controller pins). Each gets section 9's rules verbatim, may read source only, and writes `httpx-dependency-facts.toml` or `second-dependency-facts.toml` into the facts directory the controller holds outside the repository.
- [ ] **Step 2:** Dispatch an address checker per file: every `from` and `to` is an address `leyline defs --at COMMIT --json` prints (store under `target/`). The writer corrects addresses that do not exist and nothing else.
- [ ] **Step 3:** `shasum -a 256` both files into `crates/leyline-cli/tests/corpus-expected/dependency-facts.sha256` (file names only, no paths) and commit it (`test: hashes of the blind dependency facts`). Tag the commit `base-deps` locally.

---

### Task 3: The lang crate: names and the `meaning` walk

**Files:**
- Create: `crates/leyline-lang/src/names.rs`
- Modify: `crates/leyline-lang/src/normalize.rs` (a third way to write identifier leaves), `parsed.rs`, `hash.rs` (`Flavor::Meaning`), `registry.rs`, `lib.rs`
- Test: `crates/leyline-lang/tests/names_python.rs`

**Interfaces (produces):**

```rust
/// One identifier leaf of a definition's own nodes, nested definitions excluded.
pub struct Name {
    pub range: Range<usize>,   // bytes in the file
    /// The `shape` walk writes it as an identifier. False for a leaf inside a node
    /// written as source, dropped, or otherwise never reached.
    pub written: bool,
    /// Inside a node whose kind is in `binds`.
    pub binds: bool,
}

/// How the `meaning` walk writes one identifier leaf.
pub enum Written {
    Keep,           // as `shape` writes it
    As(String),     // as `shape` would write a leaf with this text
    Mark(String),   // `(` kind ` @` json `)`: a form no source text can produce
}

impl ParsedFile<'_> {
    /// The identifier leaves of definition `index` other than its own name, in source order.
    pub fn names(&self, index: usize, binds: &[String]) -> Result<Option<Vec<Name>>, OverBudget>;
    /// The byte ranges of the definition's own-name nodes (and attached name spans). Empty for a module.
    pub fn own_name_ranges(&self, index: usize) -> Option<Vec<Range<usize>>>;
    /// The innermost definition whose nodes contain `byte`; a file's module is index 0.
    pub fn owner_of(&self, byte: usize) -> Option<usize>;
    /// The `meaning` text: the `shape` text with each written identifier leaf written as `write` says.
    pub fn meaning_text(&self, index: usize, write: &mut dyn FnMut(Range<usize>) -> Written) -> Result<Option<String>, OverBudget>;
    /// BLAKE3 over the header (`montjoie`, language, normalisation version, `meaning`, then
    /// `version` in decimal, each followed by a zero byte), the same walk, and then each
    /// item of `trailer` preceded by a zero byte.
    pub fn meaning_hash(&self, index: usize, version: u32, write: &mut dyn FnMut(Range<usize>) -> Written, trailer: &[String]) -> Result<Option<Hash>, OverBudget>;
}

impl Language {
    /// The text of the language's `deps.toml`, if it has one. Not part of `data_fingerprint`.
    pub fn deps_toml(&self) -> Option<&'static str>;
}
```

`registry.rs`: `Entry` gains `deps_toml: Option<&'static str>`; Python's is `Some(include_str!("../../../languages/python/deps.toml"))`, Haskell's `None`. Create `languages/python/deps.toml` holding only a comment line for now; Task 7 fills it. Sort keys (`SortChildren`) stay the `shape` keys under every `write`.

- [ ] **Step 1: Write the failing tests** in `names_python.rs` (use `sorcerer_leyline_lang::by_name("python")` and `parse_file`):
  - `names_are_the_leaves_in_source_order`: for `def f(a):\n    return g(a) + h.k\n`, `names(1, &[])` texts are `a, g, a, h, k`, all `written`, none `binds`; `f` is absent.
  - `a_nested_definition_keeps_its_own_names`: for a class with a method, the class's names exclude every leaf of the method; the method's exclude the class's bases.
  - `a_decorator_belongs_to_its_definition`: `@deco\ndef f(): pass` gives `deco` among `f`'s names and not the module's.
  - `a_leaf_in_a_source_node_is_not_written`: for `def f(x):\n    return f'{x=}'\n` the second `x` has `written == false`.
  - `binds_marks_import_leaves`: with `binds = ["import_statement", "import_from_statement"]`, in `from a import b as c\nimport d\nx = b\n` the leaves `a, b, c, d` are `binds` and the last `b` is not.
  - `own_name_ranges_and_owner_of`: the range of `f` in `def f(): pass` is its own name; `owner_of` at a byte of a method body is the method, at a class-level statement the class, at a top-level statement 0.
  - `meaning_text_with_keep_is_the_shape_text`: equals `normalized_text(index, Idents::Keep)`.
  - `as_and_mark_cannot_collide`: writing a leaf `As("x")` equals the shape text of the same code with that leaf spelled `x`; writing it `Mark("x")` differs from both, and from a source that contains the text `@"x"` in a string.
  - `meaning_hash_separates_version_and_trailer`: versions 1 and 2 differ; trailers `[]`, `["a"]`, `["a",""]` and `["", "a"]` are four different hashes.
  - `deps_toml_is_registered_for_python_only`.
- [ ] **Step 2: Run** `cargo test -p sorcerer-leyline-lang --test names_python`. Expected: does not compile.
- [ ] **Step 3: Implement.** The walk is `Walker::walk` with a third identifier mode that calls `write` at `Step::Identifier` with the leaf's byte range. `names` walks the definition's nodes in the tree (not the normalised walk) to list every identifier-kind leaf, skips holes and own names, and marks as `written` those the normalised walk reaches (collect their ranges with a sink).
- [ ] **Step 4: Run** the new tests, then `cargo test -p sorcerer-leyline-lang`. Expected: all pass, `pinned_hashes` included.
- [ ] **Step 5: Commit** (`feat(lang): a definition's names, and the walk the meaning hash is made from`).

---

### Task 4: The deps crate: the index, and what it says by position

**Files:**
- Create: `crates/leyline-deps/Cargo.toml`, `src/lib.rs`, `src/index.rs`, `src/positions.rs`, `src/testing.rs`
- Test: `crates/leyline-deps/tests/positions.rs`

`Cargo.toml`: depends on `sorcerer-leyline-lang`, `scip`, `blake3`, `thiserror`; feature `testing = []`; dev-depends on itself with `features = ["testing"]` and on `tempfile`. This task's modules use nothing of `store` or `history`.

**Interfaces (produces):**

```rust
// index.rs
pub struct Index { pub tool: String, pub tool_version: String, pub documents: Vec<Document>, pub multi_line: u32 }
pub struct Document { pub path: String, pub occurrences: Vec<Occurrence> }
pub struct Occurrence { pub line: u32, pub start: u32, pub end: u32, pub symbol: String, pub definition: bool }
pub enum Columns { Utf8, Utf16, Utf32 }
#[derive(thiserror::Error, Debug)] pub enum IndexError { #[error("the index cannot be read: {0}")] Unreadable(String) }
/// An occurrence that spans lines is dropped and counted in `multi_line`.
pub fn read_scip(bytes: &[u8]) -> Result<Index, IndexError>;
/// The byte range in `source` of columns `start..end` on `line`; None when the line or a column is not there.
pub fn byte_range(source: &[u8], line: u32, start: u32, end: u32, unit: Columns) -> Option<Range<usize>>;

// positions.rs: depends on the tree and the indexer alone (8.6)
pub struct Place { pub path: String, pub range: Range<usize> }   // 0..0 is the file's module
pub enum What { Local(u32), Defined(Vec<Place>), Outside(String) }
pub struct NameAt { pub range: Range<usize>, pub what: What }
pub struct FilePositions { pub path: String, pub names: Vec<NameAt> }   // by range.start
pub struct Positions { pub files: Vec<FilePositions>, pub off_leaf: u32 }  // files by path
/// `source(path)` is the file's bytes at the tree, None if the engine does not read it.
pub fn positions(index: &Index, source: &dyn Fn(&str) -> Option<Vec<u8>>, unit: Columns) -> Positions;
impl Positions { pub fn encode(&self) -> Vec<u8>; pub fn decode(bytes: &[u8]) -> Result<Positions, IndexError>; }

// testing.rs (feature `testing`)
pub struct At<'a>(pub &'a str, pub &'a str, pub usize);   // path, leaf text, which one (1-based)
pub struct FakeIndex { /* private */ }
impl FakeIndex {
    /// Every definition's own name and every file's module get a definition occurrence, with a symbol made from the address.
    pub fn new(language: &'static sorcerer_leyline_lang::Language, files: &[(&str, &str)]) -> FakeIndex;
    pub fn refer(self, at: At, to_address: &str) -> Self;
    pub fn local(self, at: At, id: u32) -> Self;
    pub fn outside(self, at: At, descriptors: &str) -> Self;
    /// A repository symbol that is not a definition: `at` refers to the symbol defined at the leaf `defined_at`.
    pub fn other(self, at: At, defined_at: At) -> Self;
    pub fn index(&self) -> Index;
    pub fn scip(&self) -> Vec<u8>;
}
```

Rules, from 8.3 and the spike:
- `What` for an occurrence that is not a definition: `Local(n)` for `local n`; `Defined(places)` when the symbol has definition occurrences in the index (every one, sorted by path then start; a module's is `0..0`); else `Outside` with the symbol's descriptors, the package version removed. Module symbols are matched to files by the rule in the spike's findings (Task 1, step 4).
- An occurrence that is itself a definition records nothing. An occurrence whose range is not there, or whose document `source` does not give, adds one to `off_leaf`, which starts at `index.multi_line`. Whether a range is an identifier leaf is not this module's question (Task 5 asks it).
- `encode` is deterministic and versioned by its first byte; `decode(encode(p)) == p`.

- [ ] **Step 1: Write the failing tests** in `positions.rs`, each building a `FakeIndex` over small sources:
  - `a_reference_is_defined_at_its_target`: `refer(At("b.py","f",1), "a.py:f")` gives `Defined([Place{path:"a.py", range: <own name of f>}])`.
  - `a_module_is_the_empty_range`: a reference to address `a.py` gives `Place{path:"a.py", range: 0..0}`.
  - `a_name_defined_twice_has_two_places`: `x = 1\nx = 2\n` referred to once gives both places, in order.
  - `locals_outside_and_other`: each of `local`, `outside("os/path/join().")`, `other` gives `Local(3)`, `Outside("os/path/join().")`, and `Defined` at the parameter's leaf.
  - `columns_after_non_ascii`: `byte_range(b"\xc3\xa9 = f(\"\xf0\x9f\x98\x80\"); g()", 0, ..)` finds `g` under each `Columns` with the columns that unit gives (`Utf8` 16..17, `Utf16` 13..14, `Utf32` 12..13).
  - `what_is_not_there_is_counted`: a column past the end of the line, a line past the end of the file, and a document `source` returns `None` for, each add one to `off_leaf` and no name.
  - `read_scip_round_trips_the_fake` (`read_scip(&fake.scip())` equals `fake.index()`); `read_scip_refuses_garbage` (empty input gives an `Index` with no documents; `b"not protobuf \xff"` and a truncated real encoding give `Unreadable`).
  - `positions_encode_round_trips` and `decode_refuses_an_unknown_version`.
- [ ] **Step 2: Run** `cargo test -p sorcerer-leyline-deps`. Expected: does not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the tests. Expected: pass.
- [ ] **Step 5: Commit** (`feat(deps): reading an index, and what it says by position`).

---

### Task 5: The graph: names against definitions

**Files:**
- Create: `crates/leyline-deps/src/graph.rs`
- Test: `crates/leyline-deps/tests/graph.rs`

**Interfaces:**
- Consumes: `Positions`, `What`, `Place` (Task 4); `ParsedFile::{defs, names, own_name_ranges, owner_of}` (Task 3).
- Produces:

```rust
pub struct TreeFile<'a> { pub path: &'a str, pub parsed: &'a sorcerer_leyline_lang::ParsedFile<'a> }
pub type DefId = u32;                              // index into Graph::defs
pub struct GraphDef { pub file: u32, pub index: u32, pub address: String }
pub enum Use {
    Binds,
    Local(u32),            // numbered from 1 by first occurrence in the definition
    Defs(Vec<DefId>),      // targets in address order; a container is followed by its implied members
    Outside(String),
    Text,                  // defined in the repository, not a definition
    Unresolved,
}
pub struct DefNames { pub written: Vec<(Range<usize>, Use)>, pub hidden: Vec<Use>, pub names: u32, pub unresolved: u32 }
pub struct Graph {
    pub defs: Vec<GraphDef>,             // by (path, index)
    pub names: Vec<DefNames>,            // index for index with `defs`
    pub uses: Vec<Vec<DefId>>,           // sorted, without duplicates; a definition that refers to itself is in its own list
    pub used_by: Vec<Vec<DefId>>,
    pub outside: Vec<Vec<String>>,       // sorted, without duplicates
    pub off_leaf: u32,
}
pub fn graph(files: &[TreeFile], positions: &Positions, binds: &[String], implied_members: &[String]) -> Result<Graph, OverBudget>;
impl Graph { pub fn id(&self, address: &str) -> Option<DefId>; pub fn totals(&self) -> (u64, u64); /* names, unresolved */ }
```

Rules (8.3, 8.4), in this order for each leaf of `ParsedFile::names`:
1. `binds` → `Use::Binds`, whatever the index says.
2. No `NameAt` with exactly this range → `Unresolved`.
3. `What::Local(n)` → `Local`; `What::Outside(s)` → `Outside`.
4. `What::Defined(places)`: each place that is the own-name range of a definition of its file, or `0..0`, is that definition (a place in a file not in `files` is none). If none is a definition → `Text`. Otherwise `Defs`: the definitions in address order, each container (a definition with members) followed by its direct members whose own name is in `implied_members`, in address order.
- A `NameAt` whose range is no leaf of any definition adds one to `off_leaf` (on top of `positions.off_leaf`).
- `names` counts every leaf, written or hidden; `unresolved` counts `Unresolved` ones.
- `uses[d]` is every `DefId` in a `Defs` of `d`, written or hidden, including `d` itself when it refers to itself.

- [ ] **Step 1: Write the failing tests** in `graph.rs` (sources with `FakeIndex`, parsed with the Python language; `binds = ["import_statement","import_from_statement","future_import_statement"]`, `implied_members = ["__init__","__new__"]`):
  - `a_call_is_an_edge_both_ways`: `g` calls `f` → `uses[g] == [f]`, `used_by[f] == [g]`.
  - `the_referrer_is_the_innermost_definition`: a decorator's name is a use of the decorated function; a base class is a use of the class, not the module; a top-level statement's is the module's.
  - `an_import_is_not_a_use`: `from a import f` adds no edge from the module of `b.py`, and the leaf is `Binds` even though the index resolves it; a later `f()` in a function is an edge to `a.py:f`.
  - `a_class_implies_init_and_new`: a reference to `C` with `__init__` and a method `run` gives `Defs([C, C.__init__])`; without `__init__`, `Defs([C])`.
  - `a_module_is_a_container`: `import a` then `a.f()` in a function gives an edge to module `a.py` and to `a.py:f`.
  - `a_name_assigned_twice_is_two_targets`: `Defs([x, x#2])`; and `an_overload_group_is_all_its_members`: three `def f` under `@overload` give `Defs([f, f#2, f#3])`.
  - `not_a_definition_is_text`: a keyword argument naming a parameter, `self.x` naming an attribute set in `__init__`, and a call of a function nested in the caller, are `Text` and add no edge.
  - `nothing_at_the_leaf_is_unresolved`: counts are `names == 3, unresolved == 1` for the given source.
  - `a_hidden_leaf_keeps_its_edge`: `f'{g()=}'` gives `g` in `hidden` and in `uses`.
  - `a_reference_into_a_file_not_read_is_text`: the target's file is left out of `files`.
  - `an_occurrence_on_no_leaf_is_counted`: `off_leaf == 1`.
  - `the_graph_is_the_same_in_any_file_order`: `files` reversed gives an equal `Graph`.
- [ ] **Step 2: Run** `cargo test -p sorcerer-leyline-deps --test graph`. Expected: fails to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run.** Expected: pass.
- [ ] **Step 5: Commit** (`feat(deps): the reference graph of a tree`).

---

### Task 6: `meaning`

**Files:**
- Create: `crates/leyline-deps/src/meaning.rs`
- Modify: `crates/leyline-deps/Cargo.toml` (`petgraph`)
- Test: `crates/leyline-deps/tests/meaning.rs`

**Interfaces:**
- Consumes: `Graph`, `Use`, `TreeFile` (Task 5); `ParsedFile::meaning_hash`, `Written` (Task 3); `sorcerer_leyline_lang::Renames`.
- Produces:

```rust
pub const MEANING_VERSION: u32 = 1;
/// One hash per definition, index for index with `graph.defs`. Under `renames`, a leaf
/// written as text (`Use::Text`, `Use::Unresolved`) whose text is a key of `renames.names`
/// is written as its replacement.
pub fn meanings(files: &[TreeFile], graph: &Graph, renames: Option<&Renames>) -> Result<Vec<Hash>, OverBudget>;
```

The algorithm (8.5), which the tests do not fully determine:

```text
components = strongly connected components of `uses`, each visited after everything it uses
a component is recursive when it has more than one member or its member uses itself
for a member d, text(d, fellow) = meaning_hash of d with each written leaf as:
    Binds -> Mark("b")            Local(n) -> Mark("l" + n)       Outside(s) -> Mark("o" + s)
    Text, Unresolved -> Keep, or As(renamed) under `renames`
    Defs(ts) -> Mark("d" + for each t: "s" if t is in `fellow`, else hex(meaning[t]), joined by ",")
  and `trailer` = the hidden leaves in order, each written as the same strings without Mark
not recursive:  meaning[d] = text(d, {})
recursive:      local[d] = text(d, members)
                order the distinct local hashes; position(d) = rank of local[d] among them
                component = BLAKE3("montjoie\0meaning-component\0" + the distinct local hashes in order)
                meaning[d] = BLAKE3("montjoie\0meaning-member\0" + component + position(d) as decimal)
```

- [ ] **Step 1: Write the failing tests** in `meaning.rs`. A helper `hashes(files, build: impl FnOnce(FakeIndex) -> FakeIndex) -> BTreeMap<String, Hash>` maps address to meaning.
  - `renaming_a_definition_changes_nothing`: `f`/`g` calls `f`, against the same code with `f` spelled `h` everywhere: the hashes of the two callees are equal and of the two callers are equal.
  - `moving_a_definition_changes_nothing`: `f` in `a.py` against `f` in `b.py`, importer updated.
  - `renaming_a_local_changes_nothing`, and `renaming_a_parameter_changes_its_function` (a parameter is `Text`).
  - `editing_reaches_every_user_and_no_one_else`: `h` calls `g` calls `f`; `k` calls nothing. Changing a literal in `f` changes `f`, `g`, `h` and not `k`.
  - `a_class_reference_sees_the_shell_and_init_only`: changing `C.run` leaves a function that mentions `C` unchanged; changing `C.__init__` or `C`'s bases changes it.
  - `an_import_line_does_not_carry_its_target`: a module with `from a import f` and no other statement keeps its meaning when `a.py:f` is edited.
  - `outside_names_are_part_of_the_meaning`: `os.path.join` against `os.path.split`, both resolved, differ; two spellings of an unresolved name differ.
  - `a_hidden_reference_still_counts`: editing `g` changes `def f(): return f'{g()=}'`.
  - `mutual_recursion_of_two_and_three`: the hashes are stable when the members are renamed, and when the files are given in another order; editing one member changes all.
  - `equal_members_share_a_meaning`: `a` calls `b`, `b` calls `a`, identical bodies up to the names: equal hashes.
  - `self_recursion`: `f` calls `f`; renaming `f` keeps its hash.
  - `formatting_changes_nothing`: the same two files with blank lines, comments, a docstring, other quotes and a parenthesised expression added (the `FakeIndex` built over each text with the same references) give the same hashes.
  - `under_renames_text_follows`: an unresolved `x.frob()` hashed under `{frob: zap}` equals the same code spelled `zap` hashed under none.
- [ ] **Step 2: Run** `cargo test -p sorcerer-leyline-deps --test meaning`. Expected: fails to compile.
- [ ] **Step 3: Implement** with `petgraph::algo::tarjan_scc` (it yields components in reverse topological order: check and rely on it, or sort).
- [ ] **Step 4: Run.** Expected: pass.
- [ ] **Step 5: Commit** (`feat(deps): the meaning hash`).

---

### Task 7: The indexer's data file, the export, the runner

**Files:**
- Modify: `languages/python/deps.toml`
- Create: `crates/leyline-deps/src/config.rs`, `src/runner.rs`
- Modify: `crates/leyline-deps/Cargo.toml` (`serde` and `toml`, at the versions `sorcerer-leyline-lang` uses), `crates/leyline-history/src/repo.rs`
- Modify: `crates/leyline-testkit/src/lib.rs` (`fake_indexer`)
- Test: `crates/leyline-deps/tests/runner.rs`, `crates/leyline-history/tests/repo.rs`

**Interfaces (produces):**

```rust
// config.rs
pub struct DepsConfig {
    pub indexer: String,            // "scip-python"
    pub program: String,            // looked up on PATH
    pub program_env: String,        // "LEYLINE_SCIP_PYTHON": a path that overrides the lookup
    pub version_args: Vec<String>,
    pub run_args: Vec<String>,      // `{output}` and `{empty_list}` are replaced by paths the runner makes
    pub columns: Columns,
    pub binds: Vec<String>,
    pub implied_members: Vec<String>,
    /* plus what the spike's isolation recipe needs */
}
impl DepsConfig { pub fn parse(toml: &str) -> Result<DepsConfig, String>; pub fn fingerprint(toml: &str) -> [u8; 32]; }
/// The config of a registered language, parsed once; None for a language without `deps.toml`.
pub fn config_of(language: &sorcerer_leyline_lang::Language) -> Option<&'static DepsConfig>;

// runner.rs
pub enum Unavailable {
    NoIndexer,                               // the language has no deps.toml
    Skipped,                                 // --no-deps
    NotStored,                               // asked not to run, and nothing is cached
    NotFound { program: String },
    Failed { reason: String },               // one line
    OverBudget { seconds: u64 },
}
impl Unavailable { pub fn status(&self) -> &'static str; /* "none" | "skipped" | "unavailable" */ pub fn reason(&self) -> String; }
pub struct Found { pub program: PathBuf, pub version: String }
pub fn find(config: &DepsConfig) -> Result<Found, Unavailable>;
/// Runs the indexer in `tree_dir`, isolated, and returns the bytes of the index it wrote. `scratch` is a directory the runner may fill and must empty.
pub fn run(config: &DepsConfig, found: &Found, tree_dir: &Path, scratch: &Path, budget: Duration) -> Result<Vec<u8>, Unavailable>;

// history: repo.rs
impl Repo {
    /// Writes every regular file of the commit's tree under `dir`, which must be empty or absent.
    /// Symlinks and submodules are not written. An entry whose name is empty, `.`, `..` or `.git`,
    /// or contains `/`, `\` or a zero byte, fails with `Error::Git`. Returns the number of files written.
    pub fn export_tree(&self, commit: &CommitId, dir: &Path) -> Result<u32, Error>;
}

// testkit (unix only)
/// Writes an executable script that stands in for an indexer and returns its path. Asked for its
/// version it prints `fake 1.0`. Run in a tree, it copies `DIR/<key>.scip` to the `--output` path,
/// where `<key>` is the content of the tree's file `.fake-index` (trimmed).
pub fn fake_indexer(dir: &Path, indexes: &[(&str, Vec<u8>)]) -> PathBuf;
```

`languages/python/deps.toml` gets the spike's recipe (Task 1), `binds = ["import_statement", "import_from_statement", "future_import_statement"]`, `implied_members = ["__init__", "__new__"]`, the column unit the spike found, project name `repo` and version `0` in `run_args`.

Runner rules (8.2): the program is `program_env`'s value when set and not empty, else the first `program` on `PATH`; a path that is not an executable file is `NotFound`. The version is the trimmed first line of the version command's output. The child gets only the environment the recipe names. A non-zero exit, a missing or empty output file, or a spawn error is `Failed` with the last non-empty line of stderr (cleaned of control characters, at most 200 characters). After `budget` the child is killed and the result is `OverBudget`.

- [ ] **Step 1: Write the failing tests.**
  - `repo.rs`: `export_writes_regular_files_only` (a `TestRepo` with a file, a nested file, an executable, a symlink and a submodule entry made with `git update-index --cacheinfo 160000`: the two files and the executable are written with their bytes, the others are absent); `export_refuses_a_directory_that_is_not_empty`; `export_refuses_a_crafted_name` (build a tree object with an entry named `..` with `git mktree` or `git hash-object -t tree --literally`; the call fails and nothing is written outside `dir`).
  - `runner.rs` (unix): `config_parses_pythons_file` (the registered Python config has the three `binds` kinds and the two implied members); `finds_the_program_env_names`; `not_found_when_absent` (empty `PATH`, no env); `runs_the_fake_and_reads_its_index`; `a_failing_program_is_failed_with_its_last_line` (a script that prints two lines to stderr and exits 3); `no_output_is_failed`; `a_slow_program_is_over_budget_and_is_killed` (a script that sleeps 30 s, budget 1 s; the call returns within 5 s); `the_child_sees_only_the_recipes_environment` (a script that writes `env` to its output; `HOME` and a variable set in the test are absent); `the_core_names_no_language` (no file under `crates/leyline-deps/src` contains `python`, `haskell` or `scip`, in any case).
- [ ] **Step 2: Run** `cargo test -p sorcerer-leyline-deps --test runner` and `cargo test -p sorcerer-leyline-history --test repo`. Expected: fail to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run.** Expected: pass.
- [ ] **Step 5: Commit** (`feat(deps): the indexer's data file, exporting a tree, running the indexer`).

---

### Task 8: The cache, and the dependency half of one commit

**Files:**
- Create: `crates/leyline-store/src/deps.rs`, `src/sqlite_deps.rs`; modify `src/lib.rs`
- Create: `crates/leyline-deps/src/tree.rs`; modify `Cargo.toml` (`sorcerer-leyline-store`, `sorcerer-leyline-history`)
- Modify: `crates/leyline-history/src/repo.rs` (`Repo::tree_id`)
- Modify: `docs/store.md`
- Test: `crates/leyline-store/tests/deps.rs`, `crates/leyline-deps/tests/tree.rs`

**Interfaces:**
- Consumes: Tasks 4 to 7; `Repo::{files_at, read_blob, export_tree}`, `Options`, `for_path`, `parse_file`, `MAX_FILE_BYTES` handling as `syntactic.rs` has it.
- Produces:

```rust
// store
pub struct DepsKey { pub tree: Oid, pub language: String, pub indexer: String, pub version: String, pub mode: String, pub config: [u8; 32] }
pub trait DepsStore {
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError>;
    /// The first entry for a key is kept.
    fn put_positions(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError>;
}
pub const DEPS_SCHEMA_VERSION: u32 = 1;
pub struct SqliteDepsStore { /* private */ }
impl SqliteDepsStore {
    /// `store_path` is the lineage store's file; this one is beside it with the extension `deps.db`.
    pub fn path_beside(store_path: &Path) -> PathBuf;
    pub fn open(path: &Path) -> Result<SqliteDepsStore, StoreError>;
}

// deps: tree.rs
pub struct IndexerId { pub name: String, pub version: String, pub mode: String }   // mode is "isolated"
pub struct TreeDeps {
    pub language: &'static str,
    pub indexer: IndexerId,
    pub files: Vec<(String, BlobId)>,          // the language's files the engine read, by path
    pub graph: Graph,
    pub meanings: Vec<Hash>,
    pub meanings_renamed: Option<Vec<Hash>>,   // under `Ask::renames`, when given and not empty
}
pub struct Ask<'a> { pub run: bool, pub budget: Duration, pub renames: Option<&'a Renames> }
pub fn deps_at<D: DepsStore>(repo: &Repo, deps: &mut D, commit: &CommitId, language: &'static Language, options: &Options, ask: &Ask) -> Result<Result<TreeDeps, Unavailable>, Error>;
impl Repo { pub fn tree_id(&self, commit: &CommitId) -> Result<Oid, Error>; }   // in history
```

Rules (8.2, 8.6):
- The second file has its own `application_id` and `user_version`; a file with another version is deleted and created; a file that is not this kind of store is refused, as `SqliteStore::open` does. It has one table, keyed by every field of `DepsKey`. It is never touched by the lineage store's rebuilds.
- `deps_at`: no config → `Err(NoIndexer)`. `find` fails → that error (before any cache lookup, since the version is in the key). Cached → decode. Else, if `!ask.run` → `NotStored`; otherwise export to `<directory of the deps file>/export-<tree hex>`, removing whatever is there first, run with a scratch directory beside it, remove both afterwards whatever happened, compute `positions` and store them. A failed run stores nothing.
- Derived data is never stored: the language's files at the commit (`files_at` with the ignore set, size limit as `syntactic.rs`) are read and parsed with the file budget (`Error::OverBudget` as elsewhere), then `graph`, `meanings`, and `meanings` again under `ask.renames` when given and not empty.
- `positions`' `source` gives the bytes of every file of the language at the tree that the engine reads; a document for any other path is counted in `off_leaf`.

`docs/store.md` gains a section "The dependency file": where it is, what it holds, its key, that only a change of key costs an indexer run, that it is safe to delete.

- [ ] **Step 1: Write the failing tests.**
  - `store/tests/deps.rs`: `put_then_get`; `the_first_entry_is_kept`; `keys_differ_by_every_field` (six variants of one key are six entries); `a_new_schema_version_recreates_the_file`; `a_foreign_database_is_refused`; `path_beside` (`/x/store.db` → `/x/store.deps.db`).
  - `deps/tests/tree.rs` (unix; `TestRepo` + `fake_indexer`; each commit writes `.fake-index`): `the_first_call_runs_and_the_second_does_not` (the fake appends a line to a log file each run: one line after two calls); `two_commits_with_one_tree_share_a_run`; `not_asked_to_run_and_not_stored`; `a_failed_run_stores_nothing_and_leaves_no_directory`; `a_garbage_index_is_failed_and_stores_nothing` (the fake writes `not protobuf`); `rebuilding_the_lineage_store_costs_no_run` (delete the lineage store's file between two calls: still one line in the log); `a_stale_export_is_removed_first` (create `export-<tree>` with a file in it beforehand); `an_ignored_target_is_text_and_costs_no_run` (index once; then with an ignore set matching the target's file, `uses` of the caller is empty and the log still has one line); `a_file_over_the_limit_is_not_read`; `renames_give_a_second_set_of_meanings`; `a_language_without_a_config_has_none` (ask for Haskell).
- [ ] **Step 2: Run** both test files. Expected: fail to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** them, then `cargo test --workspace`. Expected: pass.
- [ ] **Step 5: Commit** (`feat(deps): the dependency half of a commit, cached by tree`).

---

### Task 9: Changed through a dependency

**Files:**
- Modify: `crates/leyline-history/src/diff.rs`, `src/lib.rs`
- Create: `crates/leyline-deps/src/through.rs`
- Test: `crates/leyline-history/tests/diff.rs` (additions), `crates/leyline-deps/tests/through.rs`

**Interfaces:**
- Consumes: `TreeDeps` (Task 8).
- Produces:

```rust
// history: diff.rs
pub struct PairedDef { pub from: String, pub to: String, pub guess: Option<f64>, pub changed: bool }
pub struct SemanticDiff {
    /* the existing fields, unchanged */
    /// Every definition of `b`, in a file that differs, that continues one of `a`: by `to`.
    /// `changed` when it is in the list `changed`.
    pub pairs: Vec<PairedDef>,
    /// What the matcher is sure was renamed between the two ends.
    pub renames: Renames,
}

// deps: through.rs
pub struct Affected { pub address: String, pub from: Option<String>, pub direct: bool, pub guess: Option<f64> }
pub struct Cause { pub cause: String, pub affected: u32, pub direct: u32, pub definitions: Vec<Affected> }
pub struct Through { pub total: u32, pub causes: Vec<Cause>, pub unattributed: Vec<Affected> }
pub fn through_dependency(a: &TreeDeps, b: &TreeDeps, diff: &SemanticDiff) -> Through;
```

`pairs` and `renames` come from what `semantic_diff` already computes (`matching.outcomes`, `matching.renames`); no list it returns today changes, and nothing under `matching/` is touched.

Rules (8.7):
- Pairs: `diff.pairs` with `changed == false`, restricted to addresses both graphs have; plus, for every file with the same blob at the same path in `a.files` and `b.files`, each of its definitions with itself (`from == to`, no guess).
- A pair is affected when `meaning_b != meaning_a`, where `meaning_a` is from `a.meanings_renamed` when present.
- Causes of an affected definition, at `b`: breadth first over `b.graph.uses`; a target whose address is in `diff.changed` or `diff.added` is a cause and is not walked past; a target that is itself affected is walked through; any other target ends the path. `direct` is true under a cause the definition uses itself.
- No cause → `unattributed` (`direct` false).
- Order: `causes` by `affected` descending then `cause`; `definitions` and `unattributed` by `address`. `total` counts each affected definition once. `from` is `Some` when the two addresses differ.

- [ ] **Step 1: Write the failing tests.**
  - `history/tests/diff.rs`: `pairs_list_every_continuing_definition` (a file with one function edited, one untouched, one renamed: three pairs, `changed` true for the first only, the rename's `from` and `to` differ); `renames_are_the_sure_ones` (`renames.names` holds the rename; with the guessed class of `common::guessed_class` it does not hold that one); `the_lists_are_what_they_were` (an existing golden diff still equals its expected value).
  - `deps/tests/through.rs` (two `TestRepo` commits with `fake_indexer`, `deps_at` for each, `semantic_diff` for the diff): `a_caller_in_an_unchanged_file_is_listed_with_its_cause`; `a_cause_two_steps_away` (`h`→`g`→`f`, `f` edited: both under `f`, `g` direct, `h` not); `two_causes_count_under_each_and_once_in_total`; `a_new_definition_is_a_cause` (`g` calls `f`; at `b`, `a.py:f` is gone and a new `c.py:f` with another body is what `g`'s unchanged call resolves to: `g` is listed under `c.py:f`); `a_removed_dependency_is_unattributed`; `a_rename_lists_nothing`, also with one reference left unresolved; `a_moved_module_lists_nothing`; `a_changed_definition_is_not_listed_as_affected` (it is in `changed`); `a_moved_definition_can_also_be_affected` (`from` is `Some`); `a_guessed_pair_carries_its_score`; `the_same_tree_lists_nothing`.
- [ ] **Step 2: Run** both. Expected: fail to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** them, then `cargo test --workspace`.
- [ ] **Step 5: Commit** (`feat(deps): changed through a dependency, grouped by cause`).

---

### Task 10: `leyline diff`

**Files:**
- Create: `crates/leyline-cli/src/deps.rs`
- Modify: `crates/leyline-cli/src/main.rs`, `diff.rs`, `render.rs`, `Cargo.toml` (`sorcerer-leyline-deps`; dev: `sorcerer-leyline-deps` with `testing`)
- Modify: `docs/json.md`, `README.md`
- Test: `crates/leyline-cli/tests/deps.rs`, `tests/common/mod.rs`

**Interfaces:**
- Consumes: `deps_at`, `Ask`, `Unavailable`, `through_dependency`, `SqliteDepsStore`.
- Produces (for Task 11): in `src/deps.rs`,

```rust
pub struct DepsArgs { pub run: bool, pub budget_seconds: u64 }
/// One entry per language that has a file at `commit`, in name order.
pub fn half(env: &Env, deps: &mut SqliteDepsStore, commit: &CommitId, args: &DepsArgs, renames: Option<&Renames>) -> Result<Vec<(&'static str, Result<TreeDeps, Unavailable>)>, Failure>;
pub fn language_json(language: &str, half: &Result<TreeDeps, Unavailable>) -> DepLanguageJson;
```

Command line: `diff` gains `--no-deps` and `--indexer-budget SECONDS` (default `600`, a whole number of 1 or more). `Env::open_deps_store()` opens `SqliteDepsStore::path_beside(&self.store_path)`.

JSON (8.7), all keys always present, `null` where they do not apply:

```json
"dependency_half": { "languages": [
  { "language": "haskell", "status": "none", "reason": "no indexer for this language",
    "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null },
  { "language": "python", "status": "ok", "reason": null,
    "indexer": "scip-python", "version": "0.6.8", "mode": "isolated", "names": 14870, "unresolved": 1204 } ] },
"through_dependency": { "total": 2,
  "causes": [ { "cause": "a.py:f", "affected": 2, "direct": 1,
                "definitions": [ { "address": "b.py:g", "from": null, "direct": true, "guess": null } ] } ],
  "unattributed": [] }
```

There is one entry per language with a file at `a` or `b`. `status` is `ok` only when both ends have the half; otherwise it is the status and reason of the end that has not, `a` first. `names` and `unresolved` are `b`'s totals. Reasons, exactly: `no indexer for this language`; `--no-deps was given`; `<program> was not found; set <PROGRAM_ENV> or put it on PATH`; `<indexer> failed: <line>`; `<indexer> took longer than <n> s (--indexer-budget)`. `through_dependency` is `null` unless some language is `ok`.

Human output: the line `Not reported yet: changes through a dependency (part 3).` goes. After `Changed` and `Reordered` and before `Moved or renamed`, when some language is `ok`:

```
Changed through a dependency (2)
  because a.py:f changed: 2 definitions, 1 of them direct
  no changed definition found: 1
```

(`1 definition`, singular; `--all` lists each cause's definitions under it, indented, with `, was <from>` and the guess suffix as elsewhere; the `no changed definition found` line and its definitions appear only when there are some.) The last lines of every diff are one per language, `Dependencies: <language> by <indexer> <version>, <mode>; <unresolved> of <names> names not resolved.` when `ok` (numbers with `,` every three digits) and `Dependencies: <language>: <reason>.` otherwise:

```
Dependencies: python by scip-python 0.6.8, isolated; 1,204 of 14,870 names not resolved.
Dependencies: haskell: no indexer for this language.
```

- [ ] **Step 1: Write the failing tests** in `tests/deps.rs` (unix; `common::History` gains `fake(&self, key, index)` and a way to run with `LEYLINE_SCIP_PYTHON` set to the fake):
  - `diff_lists_a_caller_with_its_cause`: the JSON equals the expected value above for a two-file history; the human output has the three lines.
  - `all_lists_the_definitions_under_each_cause`.
  - `the_syntactic_lists_do_not_depend_on_the_half`: for three histories (an edit with callers, a rename, a module move), the seven syntactic keys of `diff --json` are byte-identical under `--no-deps`, with `LEYLINE_SCIP_PYTHON` naming a file that does not exist and `PATH` without the program, and with the fake.
  - `no_deps_says_skipped`; `a_missing_indexer_says_how_to_get_it`; `a_failing_indexer_gives_the_syntactic_answer_and_the_reason` (exit code 0); `an_indexer_over_budget` (`--indexer-budget 1` with a sleeping fake).
  - `the_second_diff_does_not_run_the_indexer` (the fake's log).
  - `the_same_tree_at_both_ends` (`diff HEAD HEAD`: `total` 0, one run) and `no_file_of_an_indexed_language` (a Haskell-only history: `python` is absent from `languages`, `through_dependency` is `null`).
  - `diff_json_is_the_same_from_two_stores_and_thread_counts` (`RAYON_NUM_THREADS=1` and unset; two `--store` paths in different directories).
  - `a_bad_budget_is_refused` (`--indexer-budget 0`, exit code 2).
- [ ] **Step 2: Run** `cargo test -p sorcerer-leyline --test deps`. Expected: fails.
- [ ] **Step 3: Implement.** The diff computes the syntactic diff first, then asks for `a` (with `diff.renames`) and `b`, then `through_dependency` per `ok` language, merged.
- [ ] **Step 4: Run** it, then the whole workspace: every existing diff test that asserts `"dependency_half": false` or the removed line is updated to the new value under `--no-deps` or without an indexer, and nothing else in those tests changes.
- [ ] **Step 5: Document** the two keys and the human lines in `docs/json.md`; replace the README's "Not reported yet" paragraph.
- [ ] **Step 6: Commit** (`feat(cli): diff lists what changed through a dependency`).

---

### Task 11: `index --deps`, `show`, `doctor`

**Files:**
- Create: `crates/leyline-cli/src/doctor.rs`
- Modify: `crates/leyline-cli/src/main.rs`, `index.rs`, `show.rs`, `render.rs`; `docs/json.md`, `README.md`
- Test: `crates/leyline-cli/tests/deps.rs` (additions)

**Interfaces:** consumes `half`, `language_json`, `DepsArgs` (Task 10); `find`, `config_of` (Task 7).

- `index [REV...] --deps [--indexer-budget N]`: after indexing, runs the half for each named revision (not its history). JSON gains `"dependency_half": [ { "commit": hex, "languages": [...] } ]`; human output one `Dependencies:` line per revision and language, prefixed by the revision as given.
- `show ADDRESS [--at REV] [--deps] [--indexer-budget N]`: without `--deps` it asks with `run: false`. When the half is there, JSON gains `"meaning": hex`, `"uses": [addresses]`, `"uses_outside": [strings]`, `"used_by": [addresses]`, `"names": n`, `"unresolved": n`; otherwise those are `null`. Always `"dependency_half": {language entry}` for the definition's language. Human output adds `meaning`, `uses`, `used by` and `names: 85, 12 not resolved`, or one line: `dependencies: not stored for this commit; run leyline show --deps, or leyline index --deps REV`.
- `doctor [--json]`: the git common directory; the store's path and state (`absent`, `schema N`, or `not a Leyline store`), without creating or changing it; the same for the dependency file; then for each language in name order: `no indexer`, or the indexer's name with `found at PATH, version V`, or `not found; set ENV or put PROGRAM on PATH`. Exit code 0 always when the repository is found.

- [ ] **Step 1: Write the failing tests:** `index_deps_runs_for_the_named_revisions_only` (two commits, `index --deps HEAD`: one run); `show_without_deps_says_how` and does not run the indexer; `show_deps_lists_uses_and_users` (JSON equals an expected value: `uses` holds a class and its `__init__`, `uses_outside` one stdlib symbol, `used_by` one caller, `names` and `unresolved` exact); `show_after_a_diff_has_them_without_deps`; `doctor_reports_a_found_and_a_missing_indexer`; `doctor_creates_no_file` (neither store file exists afterwards); `doctor_names_a_foreign_database`.
- [ ] **Step 2: Run.** Expected: fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the workspace tests.
- [ ] **Step 5: Document** in `docs/json.md` and the README's command table.
- [ ] **Step 6: Commit** (`feat(cli): index --deps, show's references, and doctor`).

---

### Task 12: The real indexer on httpx, and the measurement harness

**Files:**
- Create: `crates/leyline-cli/tests/deps_corpus.rs`, `crates/leyline-cli/tests/corpus-expected/httpx-through-dependency.txt`
- Modify: `.github/workflows/ci.yml` (corpus job), `crates/leyline-cli/Cargo.toml` (dev: `blake3`, `toml` if not there)

Every test here is `#[ignore]`, needs `target/corpora/httpx` (`scripts/fetch-corpora.sh`) and the indexer named by `LEYLINE_SCIP_PYTHON`, and keeps its stores and clones under `target/`. With `LEYLINE_REQUIRE_TOOLS=1` a missing indexer fails the test; otherwise it prints why it skipped.

- [ ] **Step 1: Write the tests.**
  - `httpx_indexes_and_has_edges`: the half at the pinned commit is `ok`; prints definitions, edges, names, unresolved and `off_leaf`; asserts edges > 1,000 and `off_leaf` below 1 percent of names.
  - `httpx_two_export_paths_agree`: two stores in different directories give equal `Positions` bytes and equal `show --deps --json` for 20 fixed definitions.
  - `httpx_rename_changes_no_meaning`: in a throwaway clone under `target/`, for the first five functions in address order whose name is at least 8 characters and whose every word-bounded occurrence in `*.py` files is resolved to it by the index, rename it everywhere (`<name>_renamed`), commit, and diff: `through_dependency.total == 0`.
  - `httpx_edit_changes_exactly_its_reach`: for the first five functions in address order that contain an integer literal and have at least one user, add one to the first such literal, commit, and diff: the set of affected addresses equals the definitions that reach it over `Graph::used_by`, computed in the test by a plain worklist, minus those in `changed`.
  - `httpx_formatting_changes_no_meaning`: reformat the clone with `ruff format --line-length 60`, commit, and diff: `unattributed` is empty and every cause is in `changed` (the formatter's known differences); when `changed` is empty, `total == 0`.
  - `httpx_release_diff_shows_causes`: `diff 0.27.0 0.28.1 --json` on a bare clone; the file `httpx-through-dependency.txt` pins `total`, the number of causes, the unattributed count, and the first ten causes with their two counts (`LEYLINE_BLESS=1` rewrites it, as `corpus.rs` does).
  - `report_dependency_timings`: prints, for httpx, the two indexer runs' time, the diff's time cold and warm; asserts nothing.
  - `dependency_facts_hold`: reads `httpx-dependency-facts.toml` from `LEYLINE_DEPS_FACTS_DIR`, or from `corpus-expected/` when that is unset; skips (prints) when neither has it. Checks the file's SHA-256 against `dependency-facts.sha256`. Prints one line per fact (`found` or `MISSING`, with `from`, `to`, `kind`), the share found, and `bar 0.90: MET` or `NOT MET`. When read from `corpus-expected/` it fails if the set of missing facts differs from the constant `PINNED_MISSING` in the test (empty until Task 13).
  - `list_edge_sample`: writes to the directory `LEYLINE_EDGES_OUT` names (it must be under `target/`) `httpx-edges.tsv` (every edge, `from<TAB>to`, sorted) and `httpx-edge-sample.tsv`: the 100 edges with the smallest `blake3("montjoie-edge-sample-1\0" + from + "\0" + to)`, in that order.
  - `second_project_report`: when `LEYLINE_SECOND_PROJECT` (a path) and `LEYLINE_SECOND_COMMIT` are set, the same counts, facts (`second-dependency-facts.toml`, from the facts directory only) and sample for that repository, written under `LEYLINE_EDGES_OUT`; it prints counts and shares only, never an address, and asserts nothing.
- [ ] **Step 2: Run** `LEYLINE_SCIP_PYTHON=$PWD/spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python cargo test --release -p sorcerer-leyline --test deps_corpus -- --ignored --nocapture --skip dependency_facts_hold --skip second_project_report`. Expected: pass; bless the release diff once and read the pinned file for sense (a cause with thousands of definitions, or a total near the number of definitions, is reported to the controller before committing: design section 12, "module shells still carry noise").
- [ ] **Step 3: CI.** In the corpus job add a step that installs the indexer and exports its path, and a step that runs this test file:

```yaml
      - name: Install scip-python 0.6.8
        run: |
          npm install --prefix "$RUNNER_TEMP/scip" @sourcegraph/scip-python@0.6.8
          echo "LEYLINE_SCIP_PYTHON=$RUNNER_TEMP/scip/node_modules/.bin/scip-python" >> "$GITHUB_ENV"
      - run: cargo test --release -p sorcerer-leyline --test deps_corpus -- --ignored --nocapture
        env:
          LEYLINE_REQUIRE_TOOLS: "1"
```

- [ ] **Step 4: Commit** (`test: the dependency half on httpx with the real indexer, and the measurement harness`).

---

### Task 13: Freeze, one measurement, the outcome (run by the controller)

Section 9, "Freeze, then one measurement". After the final whole-branch review and its fix wave.

- [ ] **Step 1:** Tag the commit `frozen-deps` locally. From here nothing under `crates/` or `languages/` changes because of what follows, except the pins of step 5.
- [ ] **Step 2: Found.** Run `dependency_facts_hold` with `LEYLINE_DEPS_FACTS_DIR` set, and `second_project_report` with the second project's variables. Keep both logs under `target/`.
- [ ] **Step 3: Wrong.** Run `list_edge_sample`. Dispatch a judge per project who gets the sample and the source at the pinned commit and nothing else, and writes for each edge `right`, `wrong` or `unclear` with the line that shows it. httpx's labels go to `docs/measurements/2026-11-17-dependency-half/httpx-edge-labels.tsv`; the second project's stay under `target/`.
- [ ] **Step 4: Timings.** Run `report_dependency_timings` alone, and time `diff` on the second project cold and warm.
- [ ] **Step 5:** Commit httpx's fact file to `corpus-expected/`, set `PINNED_MISSING` to the facts found missing, and run the test once more without the directory variable.
- [ ] **Step 6: Write** `docs/plans/2026-11-17-engine-m1-part3-outcome.md`: both bars for httpx with every miss and every wrong edge listed; the second project's counts only; names and unresolved names for both; timings against the estimates of design section 10; what the final review found and left; what is left for the owner. Add the MEASURED lines to the design (sections 9 and 10) and to the main design's section 11, criterion 4. Record the decisions in `docs/decisions.md`.
- [ ] **Step 7:** Commit, merge into `main` locally, run the workspace tests on `main`, push `main`, delete the merged branch.
