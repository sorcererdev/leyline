# Which file a module reference means. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A name the index says is a module is given the file the import statement that binds it means, so that a module is never matched to a project file by its name alone.

**Architecture:** The positions stop turning a module's symbol into a file and keep what the index said (a module, its name, where the index defines it). The language crate tells the level, the module and the imported names of each import statement, from node kinds and fields named in the data file. The graph step, which has the syntax, resolves the module by six ordered rules; the star re-export lookup uses the first of them. An oracle built on Python's own import machinery is written first and judges the result.

**Tech Stack:** Rust stable, the existing workspace, no new crate; one Python script, standard library only, for the oracle.

**Spec:** `docs/design/2026-11-18-module-files.md` ("the design"). It changes section 8.3 of `docs/design/2026-11-17-engine-m1-part3-dependency-half.md` ("the part 3 design") and section 13 of `docs/design/2026-11-17-star-reexports.md` ("the star design").

## Global Constraints

- **Frozen:** no change to `crates/montjoie-history/src/params.rs`, to anything under `crates/montjoie-history/src/matching/`, to `EVENTS_VERSION`, to `languages/*/language.toml` or `tags.scm`. `crates/montjoie-lang/tests/pinned_hashes.rs` passes untouched. `MEANING_VERSION` stays as it is.
- **`POSITIONS_VERSION` becomes 2 and the positions' encoding byte becomes 2**, in Task 4 and nowhere else. Positions of encoding 1 are refused, not read.
- **Only module references change.** A name the index does not call a module is classified exactly as today. Every test of the star design passes unchanged, except the tests of how a star import's module is found, named in Task 4.
- **No language name in the core.** `scripts/check-language-neutral.sh` passes: no file under `crates/*/src` except `crates/montjoie-lang/src/registry.rs` contains `python` or `haskell`, in any case, comments included. What a level is and where an import statement's module and names are is data in `languages/python/deps.toml`.
- **Nothing derived from syntax is stored.** The six rules run on every call, like the graph.
- **Determinism:** nothing in the graph depends on file order, thread count or map iteration order.
- **The engine installs and fetches nothing**; `scip-python` is the copy at `spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python` (0.6.8). No new crate.
- **Other repositories are read-only**; stores, exports and reports for them go under this repository's `target/`.
- **No personal names** in any committed file. The second project is "a 582-file Django project"; none of its paths, names or commit ids is committed.
- **The oracle is not a source for the engine.** Builders of Tasks 2 to 5 may run `spikes/2026-11-module-files/oracle.py`; they do not port its code.
- **Checks before every commit:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-language-neutral.sh`.
- **Commits** end with the trailer your session specifies.

## Review Focus

1. **An import statement laid out over several lines** (names in parentheses, a comment between them, `from . \` continued). Level, module and imported names come from the nodes, not from counting bytes. (Task 2)
2. **A level that goes above the tree's root** (`from .... import x` in a file two directories deep). No file, no panic, no path outside the tree. (Task 3)
3. **A module whose file the tree has but the engine does not read** (ignored, too large), as the target of a relative import and as a module the index defines. No file; the name is an outside reference; nothing panics. (Task 4)
4. **One name bound twice** (`try: import a as j` / `except ImportError: import b as j`; the same name imported in two functions). Rule 2's order decides, the same way in any file order. (Task 4)
5. **A package and a module file of one name, and a package that has only a stub.** The candidate order of the design decides. (Task 3)

## File Structure

| File | Responsibility |
|---|---|
| `spikes/2026-11-module-files/oracle.py` | The oracle: which file Python imports for a module reference at a position |
| `spikes/2026-11-module-files/expected-module-refs.tsv` | The probe's module references and their right files |
| `languages/python/deps.toml` | The node kind of a level, the two fields, the candidate order |
| `crates/montjoie-lang/src/parsed.rs` | Level, module and imported names of an import statement |
| `crates/montjoie-deps/src/config.rs` | The new data keys |
| `crates/montjoie-deps/src/modules.rs` (new) | `file_of`; what a file's import statements bind; rules 1, 2 and 5 |
| `crates/montjoie-deps/src/positions.rs` | `What::Module`; version 2; the walk and the suffix match removed |
| `crates/montjoie-deps/src/graph.rs`, `exports.rs` | Rules 3, 4 and 6 where a name is classified; the star import's module by rule 1; `module_references` |
| `crates/montjoie-deps/src/testing.rs` | Module symbols a test chooses |
| `crates/montjoie-cli/tests/deps_corpus.rs` | The probe with the real indexer; the listing for the oracle |

## The listing

One format is shared by the oracle (Task 1), the probe's expectations (Task 1) and the engine (Task 5). A tab-separated file, one module reference a line, sorted by path, line, column:

```
path<TAB>line<TAB>column<TAB>end_column<TAB>name<TAB>file
```

`line` counts from 1; `column` and `end_column` are bytes of UTF-8 from the start of the line, from 0, end exclusive; `name` is the module's name as the index writes it (`base`, `kit.tool`), or `*` when not given; `file` is the path of the file the module is, or `-` for none.

---

### Task 1: The oracle, and the state before (run by the controller)

**Files:**
- Create: `spikes/2026-11-module-files/oracle.py`, `spikes/2026-11-module-files/expected-module-refs.tsv`, `spikes/2026-11-module-files/oracle-on-probe.txt`

**Interfaces:**
- Produces: `python3 -I spikes/2026-11-module-files/oracle.py TREE LISTING [--names]`. For each row of the listing it answers a file, `-`, or `?` (not decided), and compares with the row's `file`. It prints, with `--names`, one line a row: `agree|DISAGREE|undecided<TAB>path:line:column<TAB>name<TAB>the listing's file<TAB>the oracle's answer`; and always a last line `decided D, agree A, disagree X, undecided U; bar: MET` or `NOT MET`, the bar being `X <= max(2, D / 1000)`. Exit status 0 whatever the bar.

- [ ] **Step 1: The oracle is written** by a writer who is given this task's text, design section 8 and the probe tree, and reads nothing under `crates/` and no other section of the design. Rules it follows:
  - Import statements are found with `ast`, anywhere in the file. A row is *inside* a statement when its line and columns lie in the statement's span.
  - The file of a module at level `L` with dotted path `P` from a file: `importlib.util.resolve_name` for the level arithmetic on package names made from the directories; then, component by component from the tree's root, `importlib.machinery.FileFinder` over one directory at a time (source suffixes only), never importing or executing a file of the tree. A package is its `__init__.py`. A namespace package (a directory with no `__init__`) has no file. Where the finder finds nothing for the last component, `<name>/__init__.pyi` then `<name>.pyi` are tried. A level above the root: no file.
  - Inside `from <L><M> import a [as b]`: a row on the module part is `file(L, M)`. A row on an imported name `a` (or its clause): the sub-module `file(L, M.a)` if that file exists and the top level of `file(L, M)` binds no `a` (an assignment, `def`, `class`, `import`, `for`, `with` target, read with `ast`); the module `file(L, M)` if only such a binding exists; `?` if both do, or neither.
  - Inside `import a.b.c [as d]`: `file(0, the leading names of the path that the row covers)`; a row covering the whole clause or the whole path: `file(0, a.b.c)`.
  - Outside import statements: the row's text, if it does not follow a `.` and is an identifier bound by import statements of the file (an imported name without an alias, an alias, or the first name of `import a.b`): the answer of that binding, as above; if several statements bind it, the answer only if all give the same file, else `?`. Any other row: `?`.
- [ ] **Step 2: The probe's expectations.** `expected-module-refs.tsv` lists, by hand, every module reference of the probe tree that design section 2's table shows and their right files, with `name` as the table gives it: in `proj/sub/user.py` the module part and both later uses of each of the three `base` (the parent's twice, the sibling's once: `proj/base.py`, `proj/base.py`, `proj/sub/base.py`, never the root's `base.py`); in `proj/usekit.py` `.kit`, `tool` (import and use: `proj/kit/tool.py`, not `proj/tool.py`), `logging` absolute (`-`) and `logging as mylog` (`proj/logging.py`); in `proj/tasks.py` `json` (`-`) and `celery` (`-`) at import and use; in `proj/deep/x.py` `base` (`proj/base.py`); in `top.py` `proj.base` (`proj/base.py`).
- [ ] **Step 3: Run** the oracle on the probe with that listing and `--names`; save the output as `oracle-on-probe.txt`. Expected: no `DISAGREE`. Every `undecided` is explained in the commit message.
- [ ] **Step 4: Review** by a second reader given the oracle, this task's text and the probe: does each rule above hold; does the oracle anywhere decide what Python's machinery does not settle.
- [ ] **Step 5: The state before.** With the engine as it is on `main`, run `list_edge_sample` and `second_project_report` (release, real indexer, `MONTJOIE_EDGES_OUT=target/measurement/modfile/before`); keep `httpx-edges.tsv` and `second-edges.tsv` there. Record the SHA-256 of `httpx-edges.tsv` in the commit message.
- [ ] **Step 6: Commit** (`test: an oracle for which file Python imports, and the probe's module references`).

---

### Task 2: What an import statement says

**Files:**
- Modify: `crates/montjoie-lang/src/parsed.rs`, `lib.rs`; `languages/python/deps.toml`; `crates/montjoie-deps/src/config.rs`, `graph.rs` (`Rules`), `exports.rs` (its call)
- Test: `crates/montjoie-lang/tests/names_python.rs`, `crates/montjoie-deps/tests/runner.rs`, `tests/common/mod.rs`

**Interfaces:**
- Produces:

```rust
// montjoie-lang
/// Where the parts of an import statement are, from the language's data.
#[derive(Clone, Copy, Debug)]
pub struct ImportShape<'a> {
    pub binds: &'a [String],
    pub star: &'a [String],
    pub alias: &'a [String],
    /// Node kinds whose text is levels: one for each separator in it.
    pub level: &'a [String],
    pub separator: &'a str,
    /// The field of a statement that holds its module.
    pub module_field: &'a str,
    /// The field of a statement that holds each imported name.
    pub name_field: &'a str,
}
pub struct ImportStatement {
    /* range, owner, star, names: as today */
    /// How many levels up its module starts; 0 for an absolute one.
    pub level: usize,
    /// The identifier leaves of its module, in order; empty when it has none.
    pub module: Vec<Range<usize>>,
    /// Its imported names, in order; empty for a star import.
    pub imported: Vec<Imported>,
}
pub struct Imported {
    /// The whole clause: `a.b`, or `a.b as c`.
    pub range: Range<usize>,
    /// The identifier leaves of the name's path.
    pub path: Vec<Range<usize>>,
    /// The alias leaf, if it has one.
    pub alias: Option<Range<usize>>,
}
impl ParsedFile<'_> {
    pub fn import_statements(&self, shape: ImportShape) -> Result<Vec<ImportStatement>, OverBudget>;
}
// montjoie-deps
pub struct DepsConfig { /* ... */ pub level: Vec<String>, pub module_field: String, pub name_field: String }
pub struct Rules<'a> { /* ... */ pub level: &'a [String], pub module_field: &'a str, pub name_field: &'a str }
impl Rules<'_> { pub fn import_shape(&self) -> ImportShape<'_>; }
```

The data file gains, after `star`, all three required: `level = ["import_prefix"]`, `module_field = "module_name"`, `name_field = "name"`. `import_statements` replaces its two-list form; every caller passes a shape. Nothing that is computed today changes: `range`, `owner`, `star` and `names` are what they were.

- [ ] **Step 1: Write the failing tests.**
  - `names_python.rs`, `an_import_statement_says_its_level_module_and_names`: for each of these sources, the level, the texts of `module`, and for each imported name the texts of `path`, the alias text and the clause text:
    `import os` → 0, [], [(os)]; `import a.b.c` → 0, [], [(a,b,c)]; `import a.b as c` → 0, [], [(a,b) alias c, clause `a.b as c`]; `from a.b import f, g as h` → 0, [a,b], [(f), (g) alias h]; `from . import x` → 1, [], [(x)]; `from .kit import tool` → 1, [kit], [(tool)]; `from ..base import alpha` → 2, [base], [(alpha)]; `from ... import y as z` → 3, [], [(y) alias z]; `from .a import *` → 1, [a], [], `star`. A `from __future__ import annotations` statement is listed with its imported name; the test pins what the grammar gives for its module.
  - `an_import_over_several_lines_is_the_same`: `from .kit import (\n    tool,  # one\n    other as o,\n)` and `from . \\\n    import x` give what the one-line forms give.
  - `import_statements_lists_each_import_once` keeps every assertion, called with a shape.
  - `runner.rs`, `config_parses_pythons_file`: the three keys have those values, and the file is refused when each is removed in turn.
- [ ] **Step 2: Run them.** Expected: fail to compile.
- [ ] **Step 3: Implement.** Levels are counted as occurrences of `separator` in the text of the statement's nodes of a `level` kind. `module` and `imported` are read through the two fields; a field's node of an `alias` kind gives a path and an alias (its last identifier leaf); any other gives a path. Under the file's budget, like the rest of `import_statements`.
- [ ] **Step 4: Run** the checks. `pinned_hashes` untouched.
- [ ] **Step 5: Commit** (`feat(lang): the level, module and imported names of an import statement`).

---

### Task 3: The file of a module, and what a file's imports bind

**Files:**
- Create: `crates/montjoie-deps/src/modules.rs`
- Modify: `crates/montjoie-deps/src/lib.rs` (`mod modules;`, private)
- Test: unit tests in `modules.rs` (the module is private to the crate)

**Interfaces:**
- Consumes: `ImportStatement`, `Imported` (Task 2).
- Produces, all `pub(crate)`:

```rust
/// The candidate files of the module `path` (names joined by `separator`) at `level`
/// from the file `from`, in the order of `candidates`: design 6.3. `has` says whether
/// a path is a file of the tree and gives what the caller wants for it.
pub(crate) fn file_of<T>(
    level: usize,
    path: &str,
    from: &str,
    separator: &str,
    candidates: &[String],
    has: impl Fn(&str) -> Option<T>,
) -> Option<T>;

/// One way an import statement names a module: design 6.3, rule 1.
pub(crate) enum Named<'s> {
    /// The statement's module.
    Module { level: usize, path: String },
    /// An imported name of a statement that has a module or a level.
    Imported { level: usize, module: String, name: &'s str },
    /// A name of a statement with neither: its whole dotted path.
    Dotted { path: String },
}

/// The import statements of one file, for the rules of design 6.3.
pub(crate) struct Imports<'s> { /* private */ }
impl<'s> Imports<'s> {
    pub(crate) fn of(statements: &'s [ImportStatement], source: &'s [u8], separator: &str) -> Imports<'s>;
    /// Rule 1: what the statement names at `range`, a name of the index inside an
    /// import statement (a leaf, a dotted path, a clause with its alias, or a module
    /// with its levels). None when `range` is in no statement or on no part of one.
    pub(crate) fn at(&self, range: &Range<usize>) -> Option<Named<'s>>;
    /// Rule 2: what binds `text` for a name starting at `start` whose definition is
    /// `owner`, `ancestors` being the definitions that contain it, nearest first, the
    /// module (0) last.
    pub(crate) fn binding(&self, text: &[u8], start: usize, owner: usize, ancestors: &[usize]) -> Option<Named<'s>>;
    /// Rule 5: the top-level star imports whose module path is `name`, the last first.
    pub(crate) fn stars_named(&self, name: &str) -> impl Iterator<Item = Named<'s>> + '_;
}

/// What rule 1 gives.
pub(crate) enum Resolved<T> {
    /// The index's own definition of the module decides, as rule 4 gives it.
    AsDefined,
    File(T),
    None,
}

/// The file `named` is, for a module the index names `n`; `defined` says whether the
/// index defines that module anywhere: design 6.3 rule 1, each of its three cases.
pub(crate) fn resolve<T>(
    named: &Named,
    n: &str,
    defined: bool,
    from: &str,
    separator: &str,
    candidates: &[String],
    has: impl Fn(&str) -> Option<T>,
) -> Resolved<T>;
```

Decisions the design leaves open, fixed here:
- At level 0 a module the index defines is `AsDefined`, whether or not the caller can use the file it is defined in: the root is not asked. Rule 4 then gives the files of the definition that are among the files given, all of them, as a module's places are used today; none of them given: no file.
- `Dotted`: the leading names of the path, as many as `n` has parts.
- An empty path at level 1 or more: only the candidates that begin with `{name}/` are tried, without that beginning (`__init__.py`, `__init__.pyi` in the directory).
- A module's file "is a package's" (rule 3) when it is what a candidate beginning with `{name}/` gives.

- [ ] **Step 1: Write the failing tests** in `modules.rs`:
  - `file_of`: each level from a file three directories deep; an empty path at level 1 and 2 (the package's own file); a path of several names; level 0 from the root whatever `from` is; `a_level_above_the_root_is_no_file` (levels 4 and 9 from `a/b/c.py`); `the_first_candidate_that_is_a_file_wins` (with the candidates `{name}/__init__.py`, `{name}.py`, `{name}/__init__.pyi`, `{name}.pyi`: a package and a module file of one name give the package; only a stub package gives the stub).
  - `Imports::at`: for each statement of Task 2's list, the range of the module with its levels (`..base`), of the module leaves alone, of each imported leaf, of each clause, and of a dotted path, give the `Named` the design's rule 1 says; a range outside every statement gives None.
  - `Imports::binding`: an imported name without an alias binds its last leaf's text; an alias binds the alias and not the name; `import a.b` binds `a` as `Dotted("a.b")`; a star import binds nothing; `one_name_bound_in_two_functions` (each function's use gets its own function's statement); `a_name_bound_twice_at_the_top_level` (`try`/`except`: a use after both gets the later, a use between them the earlier); `a_use_before_every_binding_gets_the_first`.
  - `Imports::stars_named`: two top-level star imports of modules named `base` (levels 1 and 2) come the later first; one inside a function is not listed.
  - `resolve`: `Module` at level 1 ignores `defined`; at level 0 it is `AsDefined` when `defined`, the root's file otherwise; `Imported` with `n` = module + name (the sub-module), `n` = module (the module), and neither (`n` as a path in the directory of the file the statement's module is: `from p import tool` with `n = "kit.tool"` is `p/kit/tool.py`, and so are `from . import tool` in `p/sib.py` and `from .. import tool` in `p/sub/deep.py`; with no such file, `Resolved::None`, never the package); `from .version import version` with `n = "version"` is the module `version`, not `version/version`; `Dotted("a.b.c")` with `n = "a.b"` is `a/b`.
- [ ] **Step 2: Run them.** Expected: fail to compile.
- [ ] **Step 3: Implement.** No tree, no index: only statements, source bytes and strings.
- [ ] **Step 4: Run** the checks (the module is used only by its tests until Task 4: allow that with one `#[allow(dead_code)]` on the `mod` line, removed in Task 4).
- [ ] **Step 5: Commit** (`feat(deps): the file an import statement's module is`).

---

### Task 4: The stored form and the six rules

**Files:**
- Modify: `crates/montjoie-deps/src/positions.rs`, `graph.rs`, `exports.rs`, `tree.rs`, `testing.rs`, `lib.rs`; `languages/python/deps.toml` (`files` order); `docs/json.md` only if it describes the rule; the part 3 design (8.3) and the star design (section 13): one sentence each pointing at the design
- Test: `crates/montjoie-deps/tests/positions.rs`, `graph.rs`, `exports.rs`, new `tests/modules.rs`; `crates/montjoie-cli/tests/` where they pin the stored form

**Interfaces:**
- Consumes: Tasks 2 and 3.
- Produces:

```rust
// positions.rs
pub enum What {
    /* Local, Defined, Outside: as today; Defined is no longer used for a module */
    /// A module's symbol: its name as the index writes it; the files the index
    /// defines it in, by path (a path the tree does not have is kept); and how it is
    /// reported when it has no file (what `Outside` holds for any other symbol).
    Module { name: String, defined: Vec<String>, outside: String },
}
pub const POSITIONS_VERSION: u32 = 2;

// graph.rs
/// A name the index says is a module, and the file the engine gives it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ModuleRef {
    pub path: String,
    pub range: Range<usize>,
    pub name: String,
    pub file: Option<String>,
}
/// Every name of `positions`, in the files given, that the index says is a module,
/// inside import statements and outside, with the file the six rules give it: by
/// path, then range.
pub fn module_references(files: &[TreeFile], positions: &Positions, rules: Rules) -> Result<Vec<ModuleRef>, OverBudget>;

// testing.rs
impl FakeIndex {
    /// The leaf refers to a module the index names `name` and defines nowhere.
    pub fn module(self, at: At, name: &str) -> Self;
    /// The same at the `nth` place `text` occurs (`..base`, `base as sib`).
    pub fn module_text(self, path: &str, text: &str, nth: usize, name: &str) -> Self;
    /// The same, in another package (a standard-library module).
    pub fn outside_module(self, at: At, name: &str) -> Self;
}
```

The data file's `files` becomes `["{name}/__init__.py", "{name}.py", "{name}/__init__.pyi", "{name}.pyi"]`.

What changes, and nothing else:
- `positions` stores `What::Module` for every symbol with the module suffix; the directory walk (`nearest_module_file`, `module_file`) and the suffix match are deleted. `ModuleRule::files` is no longer read by `positions`.
- Where `classify` meets `What::Module` outside import statements, the name is, in order (design 6.3): rule 2 (`Imports::binding` then `resolve`), only when the name does not directly follow the separator (`after_separator`); rule 3, when the previous name of the definition ends exactly one separator before, is exactly one module, that module's file is a package's (Task 3), and that package's directory has a candidate file for `name` as a path or, failing that, for its last part; rule 4, the files of `defined` that are among the files given, all of them; rule 5 (`stars_named` then `resolve`, the first that has a file), only when the name does not directly follow the separator; rule 6, `Use::Outside(outside)`. A file found is `Use::Defs` of that file's module, as a module's place is today.
- In `exports.rs`: the module of a star import is `resolve(Named::Module{..})` of the statement, `defined` being whether the index names, inside the statement, exactly one module symbol and defines it (`AsDefined`: that module if its file is given and it is one file; two different module symbols there at level 0: no module, as today); `star_module`'s own reading and `spelled_module` are deleted. What the index says at an imported name (`said_at`) that is a `What::Module` is resolved by rule 1 (`Imports::at` on the name's range, then `resolve`).
- The bare-name rule of the star design (a bare name the index calls a module, looked up through the file's star imports) keeps its trigger: it fires when the name is `What::Module`, whatever file the six rules gave it, with its other guards unchanged; when it does not rewrite the name, the six rules' answer stands.

Tests of the star design that pinned how a star import's module is found are re-pointed, and only these: `a_spelled_module_that_is_no_file_of_the_tree_is_no_module`, the test of leaves not joined by the separator, the test of two modules named at a star import, `a_star_imported_module_outside_the_repository_is_not_spelled_again`, `a_star_imported_module_not_given_is_not_spelled_again`. Each keeps its point with an absolute import where the index's answer still decides, or is replaced by the relative case with the statement deciding. The report lists each with what it became.

- [ ] **Step 1: Write the failing tests.**
  - `tests/positions.rs`: `a_module_is_stored_as_the_index_names_it` (a defined module: its name and file; an undefined one: its name, no file, its outside form; a module the index defines in a file the tree lacks: the path is kept); `positions_of_the_old_encoding_are_refused`; the encode and decode round trip with a `Module`.
  - `tests/modules.rs`, through `graph` and `module_references`, one test for each row of design section 2 as the index gives it, with a tree shaped like the probe (`proj/base.py`, `proj/sub/base.py`, a root `base.py`, `proj/sub/user.py`): `the_parent_and_the_sibling_of_one_name_are_told_apart` (the three `base`, each use an edge to its own module; none to the root's); `a_sub_module_imported_by_name` (`kit.tool` → `proj/kit/tool.py` with a `proj/tool.py` present); `a_standard_library_module_is_not_a_local_file` (`import logging` with `outside_module`, `proj/logging.py` present: `Use::Outside`, no edge); `a_relative_import_of_a_file_named_like_one_is_the_file` (`from . import logging as mylog`, and `from .logging import setup` whose module the index marks `outside_module`: the file); `a_package_not_installed_is_not_a_local_file` (`import celery`, `proj/celery.py` present: outside); `an_absolute_import_the_index_defines_is_kept` (`import lib.mod` defined by the index in `src/lib/mod.py`: that file, the root not asked); `a_module_defined_in_a_file_not_given_has_no_file`; `a_relative_import_of_a_file_not_given_has_no_file` (the name is outside, nothing panics); `a_variable_imported_from_a_module_of_its_name` (`from .version import version`, the index writing `version` at the use: the module `proj/version.py`); `a_name_after_a_package` (`from . import kit` then `kit.tool.run()`, the index writing `kit.tool` at `tool`: `proj/kit/tool.py`; and with a root `tool.py` the index defines as `tool`: still `proj/kit/tool.py`); `a_name_after_a_module_file_is_not_a_sub_module` (rule 3 does not apply after `proj/base.py`; rule 4 or 6 decides); `a_bare_name_with_the_star_imported_modules_symbol` (after `from .base import *`, an assignment the index calls `base`: the module `proj/base.py`, by rule 5); `a_name_nothing_binds_is_outside`; `one_name_bound_twice` (Review Focus 4, both shapes); `the_graph_is_the_same_in_any_file_order` with module references.
  - `module_references`: lists the names inside import statements too (`..base`, `base as sib`), sorted, each once.
  - `tests/exports.rs`: `a_star_import_from_a_parent_package` (`from ..base import *` in `proj/sub/__init__.py` with `proj/sub/base.py` present: `sub.alpha` is `proj/base.py`'s); `a_star_import_the_index_poisoned` (a definition's symbol at the module name: the statement decides); the re-pointed tests above.
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the checks. Every existing test passes unchanged except: the re-pointed tests; tests that build or compare a `What::Defined` at `0..0` for a module (they compare a `What::Module`); tests whose fixture relied on the directory walk or the suffix match to give an undefined module a file (list each in the report with the rule that decides it now; if a fixture's module reference now has no file where the design gives it one, stop and report).
- [ ] **Step 5: Document.** In the part 3 design 8.3, after the paragraph that gives the rule for a module's symbol: "This rule is replaced: a module is given the file the import statement that binds its name means, `docs/design/2026-11-18-module-files.md`." In the star design section 13, after item 1: "Replaced by `docs/design/2026-11-18-module-files.md`, 6.4, which also removes items 6 and 10."
- [ ] **Step 6: Commit** (`feat(deps): a module is the file its import statement means`).

---

### Task 5: The real indexer, and the listing for the oracle

**Files:**
- Modify: `crates/montjoie-cli/tests/deps_corpus.rs`

Every test here is `#[ignore]` and follows the file's rules for the indexer, `MONTJOIE_REQUIRE_TOOLS` and `target/`.

- [ ] **Step 1: Write the tests.**
  - `the_module_probe_gives_every_row_its_file`: a repository made from `spikes/2026-11-module-files/` (read at test time, the `.tsv`, `.txt`, `.py` oracle and README left out), indexed with the real indexer; `module_references` holds every row of `expected-module-refs.tsv` with that row's file (rows are matched by path, line and columns; `name` is compared unless it is `*`). And in the graph: `proj/sub/user.py:t` uses `proj/base.py` and `proj/sub/base.py` and not `base.py`; `proj/tasks.py:t` uses neither `proj/json.py` nor `proj/celery.py`; `proj/usekit.py:t` uses `proj/kit/tool.py`, `proj/logging.py` (through `mylog`) and not `proj/tool.py`.
  - `list_module_references`: writes under `MONTJOIE_MODULES_OUT` (default `target/deps-corpus/modules`) `httpx-module-refs.tsv`, the listing (format above) of `module_references` for httpx at the pinned commit, and prints its count.
  - `second_project_report` also writes `second-module-refs.tsv` beside its edge lists, and prints its count.
  - `list_edge_sample` is unchanged.
- [ ] **Step 2: Run** the file with the real indexer (release; `MONTJOIE_DEPS_FACTS_DIR` and `MONTJOIE_SECOND_PROJECT` unset). Expected, and if any differs stop and report it without blessing anything: `dependency_facts_hold` 59 of 60, `reexport_facts_hold` 57 of 59, the release diff's expected file unchanged (583, 49, 4), the pinned commit at 5,012 edges, 4,998 unresolved, 712 recovered. Then run the oracle on the httpx listing (`python3 -I spikes/2026-11-module-files/oracle.py <the httpx export the test made> target/deps-corpus/modules/httpx-module-refs.tsv --names`) and put its last line and every `DISAGREE` line in the report.
- [ ] **Step 3: Commit** (`test: the module probe with the real indexer; the listing the oracle reads`).

---

### Task 6: Freeze, one comparison, the outcome (run by the controller)

After the final whole-branch review and its fix wave.

- [ ] **Step 1:** Run the engine once from the default store on a working tree of httpx (the corpus test that does so passes; one manual `diff`). Tag the commit `frozen-modules` locally.
- [ ] **Step 2: Agreement.** `list_module_references` and `second_project_report` with `MONTJOIE_MODULES_OUT=target/measurement/modfile/after`; the oracle on each listing with an export of each tree. Keep both outputs under `target/`.
- [ ] **Step 3: Edges.** `list_edge_sample` and the second project's edge list into `target/measurement/modfile/after`; compare with `before`. httpx: byte for byte the same. The second project: every edge that left or joined is read against the source by a judge given the edges and the source and nothing else.
- [ ] **Step 4: Write** `docs/plans/2026-11-18-module-files-outcome.md` (both bars with every disagreement and every wrong edge; the undecided references, listed for httpx and counted for the second project, each read; the counts of names and unresolved names before and after; what the final review found and left; the rulings; what is left for the owner), the MEASURED paragraph in the design's section 8, and the decision in `docs/decisions.md`.
- [ ] **Step 5:** Commit, merge into `main` locally, run the workspace tests on `main`, push `main`, delete the merged branch.
