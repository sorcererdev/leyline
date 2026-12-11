# Engine M1, Part 1: the Syntactic Layer — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A `leyline` command-line tool that lists every definition in a git repository at a commit, for Python and Haskell, each with its content hashes, cached in a store keyed by git blob.

**Architecture:** A Cargo workspace of four crates. `sorcerer-leyline-lang` turns source bytes into definitions with `shape` and `skeleton` hashes, driven by per-language data files. `sorcerer-leyline-store` caches those per blob in SQLite behind a trait. `sorcerer-leyline-history` reads git trees and fills the cache in parallel. `sorcerer-leyline` is the `leyline` binary.

**Tech Stack:** Rust 1.98.1 (edition 2024), tree-sitter 0.27 with `tree-sitter-python` 0.25 and `tree-sitter-haskell`, gix 0.90, rusqlite 0.42 (bundled SQLite), blake3 1.8, rayon 1.12, clap 4.6, serde, toml 1.2, globset 0.4, thiserror 2. Tests: assert_cmd 2.2, tempfile 3, insta 1.49.

**Spec:** `docs/design/2026-11-14-engine-m1-lineage-and-diff.md`. Read it before any task. Section numbers below refer to it.

**This is part 1 of 4.** The design's milestone is built as four plans, each ending in working software (part 4 was added on 14 November 2026, after this part was built):

| Part | Delivers | Design sections |
|---|---|---|
| 1 (this plan) | The spike; definitions and their two syntactic hashes; the blob cache; `leyline defs` and `leyline show` | 5.1 to 5.4, 6.1, 9, 10, 12 |
| 2 | The history walk, lineages and events, `index`, `lineage`, the syntactic `diff`, `dupes`, the labelled sets | 5.5, 6.2, 6.3, 7, 11 |
| 3 | The dependency half: running `scip-python`, `references` edges, `meaning`, "changed through a dependency", `doctor` | 8, and 7's dependency category |

| 4 | What the tests cover and how they overlap; affected tests; near-duplicate code grouped into families | 15 |

Parts 2 to 4 are written after this one lands, because they build on the interfaces it settles and on what the spike finds.

## Global Constraints

- Rust toolchain pinned to `1.98.1` in `rust-toolchain.toml`; every crate `edition = "2024"` and `publish = false`.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass at every commit.
- Hashes are BLAKE3, 256 bits. The hash input starts with the language name and its normalisation version (5.3).
- Output is deterministic: no thread scheduling, map iteration order, wall-clock time or locale reaches stdout (goal 3, section 4). Use `BTreeMap` or sorted vectors wherever order reaches output.
- No network access from the engine. It never installs a tool and never calls `npx` (section 4).
- Only tracked regular files matching a language's globs are read. Submodules, symlinks and files over 1 MB (`1_048_576` bytes) are skipped and counted (6.1).
- An address is `path:Qualified.name`; the module is `path` alone; repeated names get `#2`, `#3` (5.1).
- The core never tests a language's name. Rule kinds are named for what they do (section 9).
- A normalisation rule must never make two definitions that could behave differently hash the same (section 4). Parameter names are kept in Python.
- The store lives at `leyline/store.db` inside the git common directory; `--store` moves it. It is a cache: a schema or normalisation-version mismatch rebuilds it (10.2).
- Every command takes `--json`; JSON shapes are documented in `docs/json.md` (10.1).
- Work on branch `engine-m1-part1`. Pushing and opening a pull request are the owner's call.

## Review Focus

Inputs the design implies but does not spell out, most likely first. Each has a test in the task named.

1. **A source file that is not valid UTF-8** (an old Latin-1 file). It is hashed from its bytes and listed; nothing panics; JSON output stays valid. Task 3, Task 8.
2. **Run outside a repository, in a repository with no commits, with an unknown revision, or from a linked worktree.** The first three give a one-line error and exit code 1. A worktree uses the same store as its main checkout. Task 7, Task 8.
3. **CRLF line endings.** The same code with CRLF and LF endings has the same hashes, including inside multi-line strings. Task 4.
4. **Deeply nested code** (a generated file with thousands of nested brackets). No stack overflow. Task 4.
5. **An empty file, or a file of only comments.** It has exactly one definition, the module, and an empty file and a comments-only file hash the same. Task 3, Task 4.

## File Structure

```
Cargo.toml                      workspace
rust-toolchain.toml
.github/workflows/ci.yml
languages/python/               language.toml, tags.scm, SOURCES
languages/haskell/              language.toml, tags.scm, SOURCES
crates/leyline-lang/src/
  lib.rs                        re-exports
  config.rs                     LanguageConfig, Rule (serde)
  registry.rs                   the only file that names languages
  extract.rs                    tree -> definition nodes, names, containment
  normalize.rs                  definition nodes -> normalised text
  hash.rs                       Hash, hashing of normalised text
  address.rs                    address formatting and parsing
crates/leyline-store/src/
  lib.rs                        Store trait, StoreError
  sqlite.rs                     SqliteStore
crates/leyline-history/src/
  lib.rs                        Error, re-exports
  repo.rs                       Repo: discover, resolve, files_at, read_blob
  syntactic.rs                  index_tree, defs_at
crates/leyline-testkit/src/lib.rs   TestRepo (dev-dependency only)
crates/leyline-cli/src/
  main.rs                       argument parsing, exit codes
  defs.rs, show.rs              one file per command
  render.rs                     human and JSON output
docs/json.md                    the JSON contract
docs/spikes/2026-11-14-engine-m1.md
scripts/fetch-corpora.sh, scripts/check-language-neutral.sh
spikes/2026-11-engine-m1/       throwaway spike code, excluded from the workspace
```

---

### Task 1: The spike

Measures the two risks in section 12 before anything is built on them. Spike code is throwaway: no tests, kept under `spikes/` for reproducibility.

**Files:**
- Create: `spikes/2026-11-engine-m1/README.md`, `scip_compare.py`, `hs-partial/` (a standalone Cargo project)
- Create: `docs/spikes/2026-11-14-engine-m1.md`
- Modify: `docs/design/2026-11-14-engine-m1-lineage-and-diff.md` (sections 8 and 12)

- [ ] **Step 1: Create the branch and commit the documents already written**

```bash
git switch -c engine-m1-part1
git add docs/decisions.md docs/research docs/design docs/plans
git commit -m "docs: decisions, ecosystem review, engine M1 design and part 1 plan"
```

- [ ] **Step 2: Measure `scip-python` in isolation**

Install `@sourcegraph/scip-python` (npm, global) and the `scip` CLI (release binary from `scip-code/scip`). Clone `encode/httpx`. For each of the tags `0.23.0`, `0.25.0` and `0.28.1`:

1. Export the tree: `git archive <tag> | tar -x -C <dir>`.
2. **Isolated run:** index the export with no third-party packages visible. Try `--environment` with an empty package list first; if that is not enough, run inside an empty `uv venv`.
3. **Installed run:** index a second export inside a venv that has httpx's dependencies for that tag but not httpx itself (`uv pip install httpx==<tag>` then `uv pip uninstall httpx`).
4. Convert both with `scip print --json`.

`scip_compare.py` takes the two JSON files. An **in-repository reference** is an occurrence that is not a definition, whose symbol is not `local`, and whose symbol has a definition occurrence in some document of the same index. It is keyed by `(relative_path, range, symbol with any version stripped)`. Print the size of each set and `recall = |isolated ∩ installed| / |installed|`.

Also record: wall time per run, the `scip-python` version, the exact flags that gave isolation, what version strings appear in standard-library symbols, and whether two isolated runs of one tag are byte-identical.

**Pass:** recall is at least 0.95 on all three tags.

- [ ] **Step 3: Measure `tree-sitter-haskell` on Olifant**

Clone `sorcererdev/olifant` at `ea15e113f825e8219918bd155ea30e1372ee0e2f`. `hs-partial` parses every tracked `*.hs` file with the `tree-sitter-haskell` crate and counts, over the children of each file's `declarations` node, how many have `has_error()`. Print files parsed, files with any error, declarations, declarations with an error, and the rate. List the ten files with the most errors and what construct causes them.

Record which `tree-sitter-haskell` crate version loads under `tree-sitter` 0.27 (Olifant pins grammar 0.23.1).

**Pass:** the declaration error rate is at most 5 percent.

- [ ] **Step 4: Write up and update the design**

Write `docs/spikes/2026-11-14-engine-m1.md`: method, the numbers, pass or fail for each. In the design document, replace the ASSUMPTION in section 8 with the measured result marked MEASURED, and note in the section 12 table which answer now applies.

**If either measurement fails, stop here and report to the owner.** Section 12 says what changes; the owner decides.

- [ ] **Step 5: Commit**

```bash
git add spikes docs/spikes docs/design
git commit -m "spike: scip-python isolation and tree-sitter-haskell error rate"
```

---

### Task 2: Workspace and the language registry

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `.github/workflows/ci.yml`
- Create: `languages/python/language.toml`, `languages/python/tags.scm`, `languages/python/SOURCES`
- Create: `crates/leyline-lang/Cargo.toml`, `src/lib.rs`, `src/config.rs`, `src/registry.rs`
- Test: `crates/leyline-lang/tests/registry.rs`

**Interfaces:**
- Produces, in `sorcerer_leyline_lang`:

```rust
pub struct Language {
    pub name: &'static str,
    pub config: LanguageConfig,
    // private: the tree-sitter grammar and the compiled tags query
}
pub fn all() -> &'static [Language];                    // sorted by name
pub fn by_name(name: &str) -> Option<&'static Language>;
pub fn for_path(path: &str) -> Option<&'static Language>;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LanguageConfig {
    pub name: String,
    pub files: Vec<String>,            // globs
    pub ignore: Vec<String>,           // a path with any of these as a component has no language
    pub normalization_version: u32,
    pub identifiers: Vec<String>,      // node kinds
    pub comments: Vec<String>,         // node kinds
    pub containers: Vec<String>,       // definition kinds whose members are definitions
    pub transparent: Vec<String>,      // node kinds allowed between a container and a member
    pub widen_to: Vec<String>,         // parent node kinds a definition's extent grows to include
    pub merge_adjacent: Vec<String>,   // definition kinds where adjacent same-name siblings are one
    pub keep_name: Vec<String>,        // definition kinds whose own name is not replaced by $self
    #[serde(default)]
    pub name_trim: String,             // characters trimmed from both ends of a captured name
    #[serde(default)]
    pub rules: Vec<Rule>,              // Rule is defined in Task 5; an empty enum until then
}
```

- [ ] **Step 1: Scaffold the workspace**

Root `Cargo.toml` with `members = ["crates/*"]`, `exclude = ["spikes"]`, `resolver = "3"`, and `[workspace.package]` carrying `edition = "2024"`, `publish = false`, `version = "0.0.0"`. `rust-toolchain.toml` pins `channel = "1.98.1"` with `rustfmt` and `clippy`. Add `/target` to `.gitignore`.

- [ ] **Step 2: Add Python's data files**

Copy `library/queries/python/tags.scm` from Olifant at `ea15e113f825e8219918bd155ea30e1372ee0e2f` unchanged, with its two licence files. `SOURCES` names the Olifant commit, the grammar (tree-sitter-python 0.25.0, revision `293fdc02038ee2bf0e2e206711b69c90ac0d413f`) and the crate version used. `language.toml`:

```toml
name = "python"
files = ["**/*.py"]
ignore = [".venv", "__pycache__", ".pytest_cache", "node_modules"]
normalization_version = 1
identifiers = ["identifier"]
comments = ["comment"]
containers = ["class"]
transparent = ["module", "block", "decorated_definition", "expression_statement"]
widen_to = ["decorated_definition"]
merge_adjacent = []
keep_name = []
```

- [ ] **Step 3: Write the failing tests**

```rust
#[test] fn python_is_registered() {
    let py = sorcerer_leyline_lang::by_name("python").unwrap();
    assert_eq!(py.config.normalization_version, 1);
    assert_eq!(sorcerer_leyline_lang::all().iter().map(|l| l.name).collect::<Vec<_>>(), ["python"]);
}
#[test] fn paths_map_to_languages() {
    let lang = |p| sorcerer_leyline_lang::for_path(p).map(|l| l.name);
    assert_eq!(lang("src/app/models.py"), Some("python"));
    assert_eq!(lang("models.py"), Some("python"));
    assert_eq!(lang("README.md"), None);
    assert_eq!(lang(".venv/lib/site.py"), None);
    assert_eq!(lang("a/node_modules/b/c.py"), None);
}
#[test] fn unknown_config_keys_are_rejected() {
    assert!(toml::from_str::<sorcerer_leyline_lang::LanguageConfig>("name = 'x'\nbogus = 1").is_err());
}
```

- [ ] **Step 4: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline-lang`

- [ ] **Step 5: Implement `config.rs` and `registry.rs`**

`registry.rs` is the only file allowed to name a language. It holds one entry per language: the name, the grammar function from the grammar crate, and `include_str!` of `language.toml` and `tags.scm`. The registry is built once (`OnceLock`); a data file that fails to parse or a query that fails to compile panics at first use with the file named. If `tree-sitter-python` 0.25 does not load under `tree-sitter` 0.27, pin `tree-sitter` to the newest version that loads it and record that in `SOURCES`.

- [ ] **Step 6: Run the tests; expect PASS**

- [ ] **Step 7: Add CI and commit**

`.github/workflows/ci.yml`, one job `check` on `ubuntu-latest`: checkout, install the pinned toolchain, `pipx install ruff==0.15.4`, then `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` with `LEYLINE_REQUIRE_TOOLS=1`.

```bash
git add -A && git commit -m "feat(lang): workspace, CI and the language registry with Python"
```

---

### Task 3: Extracting definitions

**Files:**
- Create: `crates/leyline-lang/src/extract.rs`, `src/address.rs`, `src/hash.rs` (the `Hash` type only)
- Modify: `crates/leyline-lang/src/lib.rs`
- Test: `crates/leyline-lang/tests/extract_python.rs`

**Interfaces:**
- Consumes: `Language`, `LanguageConfig` (Task 2).
- Produces:

```rust
pub struct Definition {
    pub name: String,          // qualified within the file: "Shop.open", "top#2"; "" for the module
    pub kind: String,          // "module", or the tags capture after "definition.": "function", "class", "constant", ...
    pub parent: Option<u32>,   // index into FileDefs::defs
    pub start_byte: u32, pub end_byte: u32,
    pub start_line: u32, pub end_line: u32,   // 1-based, inclusive
    pub partial: bool,
    pub shape: Hash, pub skeleton: Hash,      // all zeros until Task 4 computes them
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Hash(pub [u8; 32]);
impl Hash {
    pub fn to_hex(&self) -> String;            // 64 lowercase hex characters
    pub fn short(&self) -> String;             // the first 12
    pub fn from_hex(s: &str) -> Option<Hash>;  // None unless exactly 64 hex characters
}
pub struct FileDefs {
    pub language: String,
    pub norm_version: u32,
    pub defs: Vec<Definition>, // defs[0] is the module; the rest in source order
}
pub fn analyze(lang: &Language, source: &[u8]) -> FileDefs;
pub fn address(path: &str, name: &str) -> String;       // "path" when name is empty, else "path:name"
pub fn parse_address(s: &str) -> (&str, &str);          // splits at the first ':'; no ':' gives (s, "")
```

- [ ] **Step 1: Write the failing tests**

```rust
const SRC: &str = r#"import os

LIMIT = 10

def top(a):
    def inner():
        pass
    return inner

class Shop:
    rate = 2

    @staticmethod
    def open(x):
        return x

    class Till:
        def ring(self):
            pass

if os.name == "nt":
    def windows_only():
        pass

def top(a, b):
    pass
"#;

#[test] fn finds_addressable_definitions() {
    let f = analyze(py(), SRC.as_bytes());
    let got: Vec<_> = f.defs.iter()
        .map(|d| (d.name.as_str(), d.kind.as_str(), d.parent.map(|p| f.defs[p as usize].name.as_str())))
        .collect();
    assert_eq!(got, [
        ("", "module", None),
        ("LIMIT", "constant", Some("")),
        ("top", "function", Some("")),
        ("Shop", "class", Some("")),
        ("Shop.open", "function", Some("Shop")),
        ("Shop.Till", "class", Some("Shop")),
        ("Shop.Till.ring", "function", Some("Shop.Till")),
        ("top#2", "function", Some("")),
    ]);
}
#[test] fn a_decorated_definition_starts_at_its_decorator() {
    let f = analyze(py(), SRC.as_bytes());
    assert_eq!(def(&f, "Shop.open").start_line, 13);   // the @staticmethod line
    assert_eq!(def(&f, "Shop.open").end_line, 15);
}
#[test] fn the_module_spans_the_file() {
    let f = analyze(py(), SRC.as_bytes());
    assert_eq!((f.defs[0].start_byte, f.defs[0].end_byte as usize), (0, SRC.len()));
}
#[test] fn parse_errors_flag_only_what_they_touch() {
    let f = analyze(py(), b"def ok():\n    return 1\n\ndef broken(:\n    pass\n");
    assert!(f.defs[0].partial);
    assert!(!def(&f, "ok").partial);
}
// Review Focus 5 and 1
#[test] fn an_empty_file_is_one_module() {
    for src in [&b""[..], b"# only a comment\n"] {
        let f = analyze(py(), src);
        assert_eq!(f.defs.len(), 1);
        assert_eq!(f.defs[0].kind, "module");
    }
}
#[test] fn bytes_that_are_not_utf8_do_not_panic() {
    let f = analyze(py(), b"NAME = '\xff\xfe'\n\ndef f():\n    return NAME\n");
    assert_eq!(f.defs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["", "NAME", "f"]);
}
#[test] fn hashes_print_as_hex() {
    let h = Hash([0xab; 32]);
    assert_eq!(h.to_hex(), "ab".repeat(32));
    assert_eq!(h.short(), "abababababab");
    assert_eq!(Hash::from_hex(&h.to_hex()), Some(h));
    assert_eq!(Hash::from_hex("abc"), None);
}
#[test] fn addresses_round_trip() {
    assert_eq!(address("a/b.py", ""), "a/b.py");
    assert_eq!(address("a/b.py", "Shop.open"), "a/b.py:Shop.open");
    assert_eq!(parse_address("a/b.py:Shop.open"), ("a/b.py", "Shop.open"));
    assert_eq!(parse_address("a/B.hs:<:>"), ("a/B.hs", "<:>"));
    assert_eq!(parse_address("a/b.py"), ("a/b.py", ""));
}
```

`py()` is `sorcerer_leyline_lang::by_name("python").unwrap()`; `def(&f, name)` finds a definition by name or panics.

- [ ] **Step 2: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline-lang --test extract_python`

- [ ] **Step 3: Implement `analyze` and the address functions**

The algorithm, which the signature does not determine:

1. Parse. Run the tags query over the root. Each match with a `definition.*` capture and a `name` capture is a candidate: its node, its name node or nodes, and its kind. An optional `unit.name` capture is appended to the name after a space, with runs of whitespace collapsed.
2. Widen each candidate's node to its parent while the parent's kind is in `widen_to`.
3. A candidate is **addressable** when every ancestor of its widened node, up to the root, is either of a kind in `transparent`, or is the widened node or the originally captured node of an addressable candidate whose kind is in `containers`. (Both, because a decorated class is widened to its decorator, and its members sit under the class node inside it.) Drop the rest; they stay part of whatever encloses them.
4. Under one parent, consecutive addressable candidates with the same name and a kind in `merge_adjacent` become one definition spanning all of them. Comment nodes between them do not break the run.
5. The module is definition 0, spanning the whole file. The others follow in order of start byte.
6. The `name` capture's text has the characters of `name_trim` removed from both ends; a `unit.name` suffix is appended after that, untrimmed. Names are the parent's name, a `.`, and the candidate's name. Among siblings with the same name, the second and later get `#2`, `#3`.
7. `partial` is true when any of the definition's nodes `has_error()`; for the module, when the root does.

Keep the per-definition node lists available to Task 4 inside the crate (a private struct returned alongside); the public `Definition` carries no tree-sitter types.

- [ ] **Step 4: Run the tests; expect PASS**

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(lang): extract addressable definitions"
```

---

### Task 4: The normalised form and the two hashes

**Files:**
- Create: `crates/leyline-lang/src/normalize.rs`
- Modify: `crates/leyline-lang/src/hash.rs` (hashing), `src/extract.rs` (fill `shape` and `skeleton`), `src/lib.rs`
- Test: `crates/leyline-lang/tests/hash_python.rs`

**Interfaces:**
- Consumes: `Hash` and the private definition-node lists from Task 3.
- Produces:

```rust
pub enum Idents { Keep, Indexed }
/// The text that is hashed for definition `index` of this file, or None if out of range.
pub fn normalized_text(lang: &Language, source: &[u8], index: usize, idents: Idents) -> Option<String>;
```

`Definition::shape` is the hash of the `Idents::Keep` text and `skeleton` of the `Idents::Indexed` text.

**The normalised text**, which is the contract every later hash depends on:

- A node with children is `(` kind, then each child preceded by a space, then `)`.
- A named node with no children is `(` kind, a space, its text as a JSON string, `)`.
- An anonymous token is its kind as a JSON string.
- Placeholders are bare, never quoted, so they cannot collide with source text: `$self` for the definition's own name nodes (unless its kind is in `keep_name`), `$hole` for each nested addressable definition (one per definition, however many nodes it merged), and with `Idents::Indexed`, `$1`, `$2`, ... for each node whose kind is in `identifiers`, numbered by first occurrence of its text within the definition.
- Nodes whose kind is in `comments` are skipped.
- In leaf text, `\r\n` and a lone `\r` become `\n`. Bytes that are not UTF-8 are written as `\u{FFFD}` in the text but **hashed from the raw bytes**: the hasher is fed the same structure with raw leaf bytes, so two different invalid sequences do not collide.
- A definition made of several sibling nodes is its nodes' texts joined by a space.

Added during the build, after the implementer found that text no child covers was being lost:

- Text inside a node that no child covers is written as `~` followed by the text as a JSON string, when it is not all whitespace. Inside a node whose kind is in the language's `verbatim` list (`LanguageConfig::verbatim`, Python: `string_content`, `format_specifier`) every uncovered stretch is written, whitespace included.
- An anonymous node that has children is written like a named one, with its kind as a JSON string.
- A named leaf with empty text is `(kind)`.

**The hash input** is the bytes `montjoie`, `0x00`, the language name, `0x00`, the normalisation version in decimal, `0x00`, `shape` or `skeleton`, `0x00`, then the normalised bytes.

- [ ] **Step 1: Write the failing tests**

Helpers: `shape(src, name)` and `skeleton(src, name)` analyze Python source and return that definition's hash; `shape_bytes(bytes, name)` is `shape` for a byte slice; `text(src, name, idents)` returns its normalised text.

```rust
const ADD: &str = "def add(a, b):\n    return a + b  # sum\n";

#[test] fn text_hides_the_own_name_and_comments() {
    let t = text(ADD, "add", Idents::Keep);
    assert!(t.contains("$self") && !t.contains("\"add\"") && !t.contains("sum"));
    assert!(t.contains("(identifier \"a\")") && t.contains("\"+\""));
    insta::assert_snapshot!(t);
}
#[test] fn indexed_text_numbers_identifiers_by_first_use() {
    let t = text(ADD, "add", Idents::Indexed);
    assert!(t.contains("$1") && t.contains("$2") && !t.contains("\"a\"") && !t.contains("$3"));
}
#[test] fn shape_ignores_name_comments_and_layout() {
    let base = shape(ADD, "add");
    assert_eq!(base, shape("def plus(a, b):\n    return a + b\n", "plus"));
    assert_eq!(base, shape("def add(a, b):\n\n    # why\n    return a + b\n", "add"));
    assert_eq!(base, shape("def add( a,b ) :\n        return a+b\n", "add"));
}
#[test] fn shape_sees_real_changes() {
    let base = shape(ADD, "add");
    assert_ne!(base, shape("def add(a, b):\n    return a - b\n", "add"));
    assert_ne!(base, shape("def add(a, b):\n    return b + a\n", "add"));
    assert_ne!(base, shape("def add(x, y):\n    return x + y\n", "add"));
}
#[test] fn skeleton_ignores_consistent_renaming_only() {
    let base = skeleton(ADD, "add");
    assert_eq!(base, skeleton("def add(x, y):\n    return x + y\n", "add"));
    assert_ne!(base, skeleton("def add(a, b):\n    return a + a\n", "add"));
    assert_ne!(base, skeleton("def add(a, b):\n    return a - b\n", "add"));
}
#[test] fn shape_and_skeleton_never_coincide() {
    assert_ne!(shape("X = 1\n", "X"), skeleton("X = 1\n", "X"));
}

const SHOP: &str = "import os\n\nclass Shop:\n    rate = 2\n\n    def open(self):\n        return 1\n";

#[test] fn a_change_belongs_to_the_innermost_definition() {
    let edited = SHOP.replace("return 1", "return 2");
    assert_ne!(shape(SHOP, "Shop.open"), shape(&edited, "Shop.open"));
    assert_eq!(shape(SHOP, "Shop"), shape(&edited, "Shop"));
    assert_eq!(shape(SHOP, ""), shape(&edited, ""));
}
#[test] fn a_container_sees_its_own_statements_and_member_count() {
    assert_ne!(shape(SHOP, "Shop"), shape(&SHOP.replace("rate = 2", "rate = 3"), "Shop"));
    assert_eq!(shape(SHOP, "Shop"), shape(&SHOP.replace("def open", "def unlock"), "Shop"));
    let more = format!("{SHOP}\n    def close(self):\n        return 0\n");
    assert_ne!(shape(SHOP, "Shop"), shape(&more, "Shop"));
    assert_ne!(shape(SHOP, ""), shape(&SHOP.replace("import os", "import sys"), ""));
}
// Review Focus 3, 5, 4, 1
#[test] fn crlf_and_lf_hash_the_same() {
    let lf = "def f():\n    return '''a\nb'''\n";
    assert_eq!(shape(lf, "f"), shape(&lf.replace('\n', "\r\n"), "f"));
}
#[test] fn empty_and_comment_only_files_hash_the_same() {
    assert_eq!(shape("", ""), shape("# nothing here\n", ""));
}
#[test] fn deep_nesting_does_not_overflow_the_stack() {
    let src = format!("X = {}1{}\n", "[".repeat(20_000), "]".repeat(20_000));
    let handle = std::thread::Builder::new().stack_size(512 * 1024)
        .spawn(move || analyze(py(), src.as_bytes()).defs.len()).unwrap();
    assert_eq!(handle.join().unwrap(), 2);
}
#[test] fn different_invalid_bytes_hash_differently() {
    assert_ne!(shape_bytes(b"X = '\xff'\n", "X"), shape_bytes(b"X = '\xfe'\n", "X"));
}
#[test] fn hashes_are_not_left_at_zero() {
    assert_ne!(shape(ADD, "add"), Hash([0; 32]));
    assert_ne!(skeleton(ADD, "add"), Hash([0; 32]));
}
```

- [ ] **Step 2: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline-lang --test hash_python`

- [ ] **Step 3: Implement `normalize.rs` and `hash.rs`, and fill the hashes in `analyze`**

Walk with a `TreeCursor` in a loop, not by recursion; the deep-nesting test runs on a 512 KiB stack. One walker drives two sinks, a `String` for `normalized_text` and a `blake3::Hasher` for the hash, so the two cannot drift. If tree-sitter itself cannot parse 20,000 levels cleanly, lower the test's depth to the largest it parses without an error node, and not below 2,000.

- [ ] **Step 4: Run the tests; expect PASS. Review the new snapshot and accept it**

Run: `cargo test -p sorcerer-leyline-lang && cargo insta review`

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(lang): normalised form, shape and skeleton hashes"
```

---

### Task 5: Normalisation rules and Python's rule list

**Files:**
- Modify: `crates/leyline-lang/src/config.rs` (`Rule`), `src/normalize.rs` (apply rules), `languages/python/language.toml`
- Test: `crates/leyline-lang/tests/rules_python.rs`, `tests/formatter_python.rs`
- Create: `crates/leyline-lang/tests/corpus/python/*.py`

**Interfaces:**
- Produces:

```rust
#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Rule {
    /// Skip anonymous tokens with these texts.
    DropToken { tokens: Vec<String> },
    /// Skip a node of this kind when every condition given holds.
    DropNode {
        node: String,
        only_child: Option<String>,        // it has exactly one named child, of this kind
        unless_descendant: Option<String>, // and no descendant of this kind
        #[serde(default)] empty: bool,     // it has no named children
        parent: Option<String>,            // its parent is of this kind
    },
    /// Write the node's sole named child in its place, when it has exactly one.
    Unwrap { node: String },
    /// Write the node under another kind.
    Alias { node: String, #[serde(rename = "as")] as_kind: String },
    /// Transform a leaf's text.
    LeafText {
        node: String,
        #[serde(default)] remove_chars: String,
        #[serde(default)] lowercase: bool,
        #[serde(default)] clear: bool,
    },
}
```

For each node the walker applies, in this order: skip if a comment; `Source`; `DropNode`; `Unwrap` (then treat the child as the node, repeating); `Alias`; and for its tokens and leaves, `DropToken` and `LeafText`. Counting "named children" ignores comments.

**Added after Task 4's review.** Four changes to the normalised text and one more rule kind, all in this task because it owns the walker's per-node step (`Walker::step` in `normalize.rs`):

1. **Mark leaf text.** A named leaf is now `(kind ="text")`, with `=` before the JSON string. Without it, a named leaf with text `x` and a named node whose only child is the anonymous token `x` both write `(kind "x")`. Update Task 4's tests and snapshot that assert the old form.
2. **Mark missing nodes.** A node for which `is_missing()` is true is written as the bare placeholder `$missing`, so a token the parser invented never looks like a real one.
3. **Line continuations are layout.** Add `line_continuation` to Python's `comments` list, so `X = 1 + \\` continued on the next line hashes the same as `X = 1 + 2` on one line. Add the pair to `EQUAL`.
4. **One more rule kind:**

```rust
    /// Write the node as `(kind ~"its exact source text")`, without descending,
    /// when it has a direct anonymous child token with this text.
    Source { node: String, with_token: String },
```

   Python needs it for self-documenting f-strings, which print their own source: `f'{ x = }'` and `f'{x=}'` behave differently. Add `{ kind = "source", node = "interpolation", with_token = "=" }` to Python's rules, and these rows to `DIFFERENT`: `return f'{ x = }'` against `return f'{x=}'`; `return f'{a+b=}'` against `return f'{a + b=}'`. Add to `EQUAL`: `return f'{x == y}'` against `return f"{x == y}"` (a comparison is not the `=` token, so it is normalised as usual).
5. **A gap-boundary test.** Assert that the normalised text of `X = 'a\\` + newline + `b'` contains `~"a"`, then an `escape_sequence`, then `~"b"`, which pins uncovered text before, between and after children.

Bump nothing: `normalization_version` stays 1 because no store exists yet.

- [ ] **Step 1: Write the failing table tests**

Each row is two Python sources and the name of a definition in both. `EQUAL` rows must have equal `shape`; `DIFFERENT` rows must not. On failure print both normalised texts.

```rust
const EQUAL: &[(&str, &str, &str)] = &[
    ("f", "def f():\n    \"\"\"Old words.\"\"\"\n    return 1\n", "def f():\n    \"\"\"New words.\"\"\"\n    return 1\n"),
    ("f", "def f():\n    return 'a'\n",            "def f():\n    return \"a\"\n"),
    ("f", "def f():\n    return F'{x}'\n",         "def f():\n    return f\"{x}\"\n"),
    ("f", "def f():\n    return g(a, b)\n",        "def f():\n    return g(\n        a,\n        b,\n    )\n"),
    ("f", "def f():\n    return (a + b)\n",        "def f():\n    return a + b\n"),
    ("f", "def f():\n    return a, b\n",           "def f():\n    return (\n        a,\n        b,\n    )\n"),
    ("f", "def f():\n    for (a, b) in c:\n        pass\n", "def f():\n    for a, b in c:\n        pass\n"),
    ("f", "def f():\n    return 0XFF + 1E5\n",     "def f():\n    return 0xff + 1e5\n"),
    ("C", "class C():\n    x = 1\n",               "class C:\n    x = 1\n"),
    ("",  "\"\"\"Module words.\"\"\"\nimport os\n", "import os\n"),
    ("",  "from a import (b, c)\n",                "from a import b, c\n"),
];
const DIFFERENT: &[(&str, &str, &str)] = &[
    ("f", "def f():\n    return a and b\n",        "def f():\n    return a or b\n"),
    ("f", "def f():\n    return a is b\n",         "def f():\n    return a is not b\n"),
    ("f", "def f():\n    return 1\n",              "def f():\n    return 2\n"),
    ("f", "def f():\n    return 'a'\n",            "def f():\n    return 'b'\n"),
    ("f", "def f():\n    return 'a\\n'\n",         "def f():\n    return r'a\\n'\n"),
    ("f", "def f():\n    return 'a'\n",            "def f():\n    return b'a'\n"),
    ("f", "def f():\n    return x.save()\n",       "def f():\n    return x.delete()\n"),
    ("f", "def f():\n    return (a,)\n",           "def f():\n    return (a)\n"),
    ("f", "def f():\n    return g(a, b)\n",        "def f():\n    return g((a, b))\n"),
    ("f", "def f():\n    return g(a, b)\n",        "def f():\n    return g(b, a)\n"),
    ("f", "def f():\n    return a, b\n",           "def f():\n    return [a, b]\n"),
    ("f", "def f(a=1):\n    pass\n",               "def f(a=2):\n    pass\n"),
    ("f", "def f(a):\n    pass\n",                 "def f(b):\n    pass\n"),
    ("f", "def f():\n    pass\n",                  "async def f():\n    pass\n"),
    ("f", "@cache\ndef f():\n    pass\n",          "def f():\n    pass\n"),
    ("f", "def f():\n    return f'{a}'\n",         "def f():\n    return f'{b}'\n"),
    ("f", "def f():\n    f'{log()}'\n    return 1\n", "def f():\n    return 1\n"),
    ("f", "def f():\n    while a:\n        break\n", "def f():\n    while a:\n        continue\n"),
    ("C", "class C(Base):\n    x = 1\n",           "class C:\n    x = 1\n"),
];
```

- [ ] **Step 2: Run them; expect the EQUAL rows to fail**

Run: `cargo test -p sorcerer-leyline-lang --test rules_python`

- [ ] **Step 3: Implement `Rule` and its application; add Python's starting rules**

```toml
[[rules]]
kind = "drop_node"            # docstrings, and any bare string statement: it does nothing
node = "expression_statement"
only_child = "string"
unless_descendant = "interpolation"

[[rules]]
kind = "drop_node"            # class C(): is class C:
node = "argument_list"
empty = true
parent = "class_definition"

[[rules]]
kind = "unwrap"
node = "parenthesized_expression"

[[rules]]
kind = "alias"
node = "tuple"
as = "expression_list"

[[rules]]
kind = "alias"
node = "tuple_pattern"
as = "pattern_list"

[[rules]]
kind = "drop_token"
tokens = ["(", ")", ","]

[[rules]]
kind = "leaf_text"            # keep the prefix letters, drop the quotes
node = "string_start"
remove_chars = "'\""
lowercase = true

[[rules]]
kind = "leaf_text"
node = "string_end"
clear = true

[[rules]]
kind = "leaf_text"
node = "integer"
lowercase = true

[[rules]]
kind = "leaf_text"
node = "float"
lowercase = true
```

These node kinds are as of tree-sitter-python 0.25.0. If the grammar names one differently, the tables are the authority: change the rule, not the table.

- [ ] **Step 4: Run the table tests; expect PASS**

- [ ] **Step 5: Write the formatter-invariance test**

Add six to ten Python files under `tests/corpus/python/` written to stress the formatter: mixed quote styles, long calls and returns that will wrap, nested collections, decorators, comprehensions, chained comparisons, lambdas, `with` and `match` statements, f-strings, class bodies, one-element tuples.

`formatter_python.rs`: for each corpus file, produce variants with `ruff format --stdin-filename x.py` under four configurations: default; `--line-length 40`; `--line-length 200`; and `--config "format.quote-style = 'single'"` with `--config "format.skip-magic-trailing-comma = true"`. Assert that every variant has the same list of `(name, kind, shape, skeleton)` as the original. If `ruff` is not on the PATH: fail when `LEYLINE_REQUIRE_TOOLS` is set, otherwise print a notice and return.

- [ ] **Step 6: Run it, and extend the rules until it passes**

Run: `cargo test -p sorcerer-leyline-lang --test formatter_python`

For each failure, find the difference in the two normalised texts and add the narrowest rule that removes it. **Every rule added here gets a `DIFFERENT` row** proving what it must still keep apart. A new rule kind is allowed only if it is generic and named for what it does. If a difference cannot be removed without risking the anti-goal in design section 4, leave it, and list it in `languages/python/SOURCES` under "known formatter differences".

- [ ] **Step 7: Commit**

```bash
git add -A && git commit -m "feat(lang): normalisation rules; Python is formatter-invariant"
```

---

### Task 6: The store

**Files:**
- Create: `crates/leyline-store/Cargo.toml`, `src/lib.rs`, `src/sqlite.rs`
- Test: `crates/leyline-store/tests/sqlite.rs`

**Interfaces:**
- Consumes: `FileDefs`, `Definition`, `Hash` from `sorcerer_leyline_lang`.
- Produces:

```rust
pub const SCHEMA_VERSION: u32 = 1;

pub trait Store {
    /// The cached definitions of a blob under a language, if present.
    fn blob_defs(&self, blob: &[u8], language: &str) -> Result<Option<FileDefs>, StoreError>;
    /// Insert many in one transaction. Re-inserting an existing (blob, language) is a no-op.
    fn put_blob_defs(&mut self, entries: &[(Vec<u8>, FileDefs)]) -> Result<(), StoreError>;
}

pub struct SqliteStore { /* private */ }
impl SqliteStore {
    /// Opens or creates the store, creating parent directories.
    /// `languages` is every registered (name, normalization_version).
    /// If the file's schema version differs, or a language's recorded version differs
    /// from the one given, the file is deleted and recreated. A language with no
    /// recorded version is recorded.
    pub fn open(path: &Path, languages: &[(&str, u32)]) -> Result<SqliteStore, StoreError>;
}
impl Store for SqliteStore { /* ... */ }

#[derive(thiserror::Error, Debug)]
pub enum StoreError { /* Io, Sqlite */ }
```

The physical schema is the implementer's (design 10.2). It needs the schema version (`PRAGMA user_version`), a table recording each language's normalisation version, and definitions keyed by `(blob, language, index)` with indexes on `shape` and `skeleton` for Part 2.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn round_trips_a_blob()            // put one FileDefs with three definitions (one partial, one with a parent); blob_defs returns an equal value
#[test] fn a_missing_blob_is_none()
#[test] fn the_same_blob_under_two_languages_is_two_entries()
#[test] fn putting_twice_is_a_no_op()      // second put_blob_defs of the same entry returns Ok; one entry remains
#[test] fn data_survives_reopening()
#[test] fn open_creates_parent_directories()   // path = tmp/a/b/store.db
#[test] fn a_schema_mismatch_rebuilds()    // create, put, close; set PRAGMA user_version = 999 with rusqlite directly; open; blob_defs is None
#[test] fn a_normalization_version_change_rebuilds()   // open with [("python", 1)], put, close; open with [("python", 2)]; blob_defs is None
#[test] fn a_new_language_does_not_rebuild()           // open with [("python", 1)], put, close; open with [("haskell", 1), ("python", 1)]; the entry is still there
```

Each asserts exactly what its comment says. `Definition` and `FileDefs` need `PartialEq` and `Debug`; add the derives in `sorcerer-leyline-lang`.

- [ ] **Step 2: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline-store`

- [ ] **Step 3: Implement `SqliteStore`**

`rusqlite` with the `bundled` feature. Open in WAL mode with `synchronous = NORMAL`.

- [ ] **Step 4: Run the tests; expect PASS**

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(store): SQLite blob cache behind the Store trait"
```

---

### Task 7: Reading git, and indexing a tree

**Files:**
- Create: `crates/leyline-testkit/Cargo.toml`, `src/lib.rs`
- Create: `crates/leyline-history/Cargo.toml`, `src/lib.rs`, `src/repo.rs`, `src/syntactic.rs`
- Test: `crates/leyline-history/tests/repo.rs`, `tests/index_tree.rs`

**Interfaces:**
- Consumes: `sorcerer_leyline_lang::{for_path, analyze, all, FileDefs, Definition}`, `sorcerer_leyline_store::Store`.
- Produces, in `sorcerer_leyline_testkit`:

```rust
pub struct TestRepo { /* owns a tempfile::TempDir */ }
impl TestRepo {
    pub fn new() -> TestRepo;                       // git init, branch "main"
    pub fn path(&self) -> &Path;
    pub fn write(&self, rel: &str, contents: impl AsRef<[u8]>) -> &Self;   // creates parent directories
    pub fn remove(&self, rel: &str) -> &Self;
    pub fn commit(&self, message: &str) -> String;  // git add -A, commit; returns the full commit id
    pub fn git(&self, args: &[&str]) -> String;     // runs git here, returns trimmed stdout, panics on failure
}
```

Every commit uses the identity `Test <test@example.invalid>`, signing off, and author and committer dates that start at `2026-01-01T00:00:00Z` and advance one hour per commit, so commit ids are the same on every run.

- Produces, in `sorcerer_leyline_history`:

```rust
pub const MAX_FILE_BYTES: u64 = 1_048_576;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)] pub struct CommitId(pub String);   // 40 or 64 hex
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)] pub struct BlobId(pub Vec<u8>);

pub struct Repo { /* private */ }
impl Repo {
    pub fn discover(start: &Path) -> Result<Repo, Error>;
    pub fn common_dir(&self) -> PathBuf;
    pub fn default_store_path(&self) -> PathBuf;                  // common_dir()/leyline/store.db
    pub fn resolve(&self, rev: &str) -> Result<CommitId, Error>;
    pub fn files_at(&self, commit: &CommitId) -> Result<TreeListing, Error>;
    pub fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error>;
}
pub struct TreeFile { pub path: String, pub blob: BlobId, pub size: u64 }
pub struct TreeListing {
    pub files: Vec<TreeFile>,      // regular files only, sorted by path bytes
    pub skipped_non_utf8: u32,     // paths that are not UTF-8
}

#[derive(Default, PartialEq, Eq, Debug)]
pub struct IndexSummary { pub files: u32, pub parsed: u32, pub cached: u32, pub skipped_large: u32, pub skipped_non_utf8: u32 }
pub struct DefAt { pub path: String, pub blob: BlobId, pub index: u32, pub language: String, pub def: Definition }

/// Makes sure every language file in the commit's tree has its definitions in the store.
pub fn index_tree(repo: &Repo, store: &mut dyn Store, commit: &CommitId) -> Result<IndexSummary, Error>;
/// Every definition at the commit, sorted by (path, index). Requires index_tree first.
pub fn defs_at(repo: &Repo, store: &dyn Store, commit: &CommitId) -> Result<Vec<DefAt>, Error>;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("not a git repository: {0}")] NotARepository(PathBuf),
    #[error("the repository has no commits")] EmptyRepository,
    #[error("unknown revision: {0}")] UnknownRevision(String),
    #[error(transparent)] Store(#[from] StoreError),
    #[error("git: {0}")] Git(String),
}
```

- [ ] **Step 1: Write the testkit and the failing tests**

`repo.rs`:

```rust
#[test] fn commit_ids_are_reproducible()   // two TestRepos given the same writes and commits return the same id
#[test] fn files_at_lists_regular_files_sorted()
    // write "b.py", "a/z.py", "a/y.txt"; a symlink "link.py" -> "b.py"; commit
    // paths == ["a/y.txt", "a/z.py", "b.py"]; sizes match the contents
#[test] fn resolve_accepts_head_branch_and_abbreviated_ids()
#[test] fn read_blob_returns_the_committed_bytes()
// Review Focus 2
#[test] fn outside_a_repository_is_an_error()        // matches Error::NotARepository
#[test] fn a_repository_with_no_commits_is_an_error() // resolve("HEAD") matches Error::EmptyRepository
#[test] fn an_unknown_revision_is_an_error()          // resolve("nope") matches Error::UnknownRevision
#[test] fn a_linked_worktree_shares_the_store_path()
    // git worktree add ../wt; Repo::discover(wt).default_store_path() == Repo::discover(main).default_store_path()
```

`index_tree.rs`, with a store opened in a temp directory:

```rust
#[test] fn indexes_only_language_files()
    // write "a.py" (two functions), "notes.md", ".venv/x.py"; commit
    // summary == IndexSummary { files: 1, parsed: 1, cached: 0, skipped_large: 0, skipped_non_utf8: 0 }
    // defs_at addresses == ["a.py", "a.py:f", "a.py:g"]
#[test] fn a_second_run_parses_nothing()            // summary.parsed == 0, summary.cached == 1
#[test] fn identical_files_are_parsed_once()        // "a.py" and "b/copy.py" with the same bytes: files == 2, parsed == 1
#[test] fn only_changed_blobs_are_parsed_at_the_next_commit()   // edit one of three files, commit: parsed == 1, cached == 2
#[test] fn large_files_are_skipped_and_counted()    // a .py file of MAX_FILE_BYTES + 1 bytes: skipped_large == 1, absent from defs_at
#[test] fn defs_at_an_older_commit_sees_the_older_tree()
#[test] fn defs_at_is_the_same_with_one_thread_and_many()
    // build a repo of 40 small files; run index_tree + defs_at inside rayon pools of 1 and 8 threads,
    // each with a fresh store; the two Vec<(path, index, shape)> are equal
```

- [ ] **Step 2: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline-history`

- [ ] **Step 3: Implement `Repo`, `index_tree` and `defs_at`**

`gix` for all git access; the `git` binary is used only by the testkit. `index_tree` lists the tree, keeps files that `for_path` maps to a language and that are within `MAX_FILE_BYTES`, asks the store which `(blob, language)` pairs are missing, reads and analyzes the missing ones with `rayon`, sorts the results by blob id, and writes them with one `put_blob_defs` call.

- [ ] **Step 4: Run the tests; expect PASS**

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "feat(history): read git trees and index a commit's definitions"
```

---

### Task 8: The `defs` and `show` commands

**Files:**
- Create: `crates/leyline-cli/Cargo.toml` (binary name `leyline`), `src/main.rs`, `src/defs.rs`, `src/show.rs`, `src/render.rs`
- Create: `docs/json.md`
- Modify: `README.md`
- Test: `crates/leyline-cli/tests/cli.rs`

**Interfaces:**
- Consumes: everything above.
- Produces the commands:

```
leyline [-C DIR] [--store PATH] defs [PATH] [--at REV] [--json]
leyline [-C DIR] [--store PATH] show TARGET [--at REV] [--json]
```

`REV` defaults to `HEAD`. `PATH` keeps definitions whose file is that path or lies under it. Both commands run `index_tree` first and print its summary on stderr:

```
indexed 12 files (3 parsed, 9 cached); skipped 0 large, 0 with non-UTF-8 paths
```

**`defs`, human output:** one line per definition: address, kind, the short `shape`, and `partial` when flagged, in columns padded to the widest address.

**`defs --json`:**

```json
{
  "commit": "<full commit id>",
  "definitions": [
    {
      "address": "src/shop.py:Shop.open", "path": "src/shop.py", "name": "Shop.open",
      "kind": "function", "language": "python",
      "start_line": 13, "end_line": 15, "start_byte": 141, "end_byte": 196,
      "shape": "<64 hex>", "skeleton": "<64 hex>", "partial": false
    }
  ],
  "skipped": { "large": 0, "non_utf8_paths": 0 }
}
```

Keys are written in exactly this order, two-space indented, with a trailing newline.

**`show`** resolves `TARGET` against the definitions at `REV`, trying three tiers in order and stopping at the first tier that matches anything: an exact address; a name equal to a definition's full name or to the last `.`-separated segment of it; a hex prefix of at least six characters of a `shape` or `skeleton`. One match prints it. No match, or more than one, prints `no definition matches TARGET` or `TARGET matches N definitions:` and their addresses on stderr.

Human output is the fields `address`, `kind`, `language`, `lines` (`13-15`), `shape`, `skeleton`, `flags` (`partial` or `none`), then `normalised` followed by the `Idents::Keep` text indented two spaces. `--json` is one object with the `defs` fields plus `"normalized"`. The lineage id and references that design 10.1 lists for `show` are added by Parts 2 and 3.

**Exit codes:** 0 success; 1 an error (its message on stderr, one line, prefixed `leyline: `); 2 when `show` matches nothing or several.

- [ ] **Step 1: Write the failing tests**

With `assert_cmd` and `TestRepo`. The fixture `shop_repo()` commits `src/shop.py` holding Task 3's `SRC` and `src/util.py` holding `def open(p):\n    return p\n`.

```rust
#[test] fn defs_lists_addresses_in_order()
    // stdout lines' first columns == ["src/shop.py", "src/shop.py:LIMIT", "src/shop.py:top", "src/shop.py:Shop",
    //   "src/shop.py:Shop.open", "src/shop.py:Shop.Till", "src/shop.py:Shop.Till.ring", "src/shop.py:top#2",
    //   "src/util.py", "src/util.py:open"]
    // stderr contains "indexed 2 files (2 parsed, 0 cached)"
#[test] fn defs_filters_by_path()                 // `defs src/util.py` prints 2 lines
#[test] fn defs_json_matches_the_contract()
    // parses as JSON; "commit" == the id TestRepo::commit returned; definitions[4] has address "src/shop.py:Shop.open",
    // kind "function", language "python", start_line 13, end_line 15, a 64-character shape, partial false
    // top-level keys in order: commit, definitions, skipped
#[test] fn defs_at_an_older_revision()            // second commit adds a function; `defs --at HEAD~1` does not list it
#[test] fn output_is_byte_identical_across_runs_and_thread_counts()
    // run `defs --json` with --store pointing at two fresh files, RAYON_NUM_THREADS=1 and =8; stdout bytes are equal
#[test] fn the_store_defaults_to_the_git_common_dir()   // after `defs`, <repo>/.git/leyline/store.db exists
#[test] fn store_flag_moves_the_store()           // with --store tmp/s.db: that file exists and .git/leyline does not
#[test] fn show_by_address()                      // `show src/shop.py:Shop.open`: stdout has "kind      function" and "lines     13-15" and a line containing "$self"
#[test] fn show_by_unique_name()                  // `show ring` exits 0 and prints address src/shop.py:Shop.Till.ring
#[test] fn show_by_hash_prefix()                  // take the shape of src/shop.py:Shop.open from `defs --json`; `show <its first 10 hex>` prints that address
#[test] fn show_ambiguous_name_exits_2()          // `show open`: exit 2; stderr lists src/shop.py:Shop.open and src/util.py:open
#[test] fn show_unknown_exits_2()                 // `show nothing_like_this`: exit 2; stderr "no definition matches"
#[test] fn show_json_carries_the_normalised_text()
// Review Focus 2 and 1
#[test] fn outside_a_repository_exits_1()         // stderr == "leyline: not a git repository: <dir>\n"
#[test] fn an_empty_repository_exits_1()          // stderr starts "leyline: the repository has no commits"
#[test] fn an_unknown_revision_exits_1()          // `defs --at nope`: stderr "leyline: unknown revision: nope\n"
#[test] fn works_from_a_linked_worktree()         // `-C <worktree> defs` lists the same definitions and creates no second store
#[test] fn non_utf8_source_gives_valid_json()     // commit b"NAME = '\xff'\n" as "latin.py"; `show latin.py:NAME --json` parses as JSON
#[test] fn paths_with_spaces_and_non_ascii_resolve()   // commit "my dir/caf\u{e9}.py"; `show "my dir/café.py:f"` exits 0
```

- [ ] **Step 2: Run them; expect a compile failure**

Run: `cargo test -p sorcerer-leyline`

- [ ] **Step 3: Implement the binary**

`clap` derive. `main` maps `sorcerer_leyline_history::Error` and `StoreError` to exit code 1. JSON is written with `serde_json` from structs whose field order is the contract's; no maps.

- [ ] **Step 4: Run the tests; expect PASS**

- [ ] **Step 5: Document**

`docs/json.md`: the two shapes above, field by field, with the note that fields may be added but not removed or reordered. `README.md`: replace the "Status" section with how to build (`cargo build --release`), the two commands with an example of each, and where the store lives.

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "feat(cli): montjoie defs and show, with the JSON contract"
```

---

### Task 9: Haskell

The check on design section 9: Haskell is added with data, and with generic rule kinds only.

**Files:**
- Create: `languages/haskell/language.toml`, `languages/haskell/tags.scm`, `languages/haskell/SOURCES`
- Create: `scripts/check-language-neutral.sh`
- Modify: `crates/leyline-lang/src/registry.rs`, `Cargo.toml`, `.github/workflows/ci.yml`
- Test: `crates/leyline-lang/tests/extract_haskell.rs`, `tests/rules_haskell.rs`, `tests/formatter_haskell.rs`
- Create: `crates/leyline-lang/tests/corpus/haskell/*.hs`

**Interfaces:**
- Consumes: Tasks 2 to 5. Produces no new Rust interface; `sorcerer_leyline_lang::all()` now returns `["haskell", "python"]`. Update Task 2's `python_is_registered` assertion accordingly.

- [ ] **Step 1: Add the data files**

`tags.scm` is Olifant's `library/queries/haskell/tags.scm` at `ea15e113f825e8219918bd155ea30e1372ee0e2f`, unchanged; `SOURCES` records that and the grammar crate version the spike found. Starting `language.toml`:

```toml
name = "haskell"
files = ["**/*.hs"]
ignore = ["dist-newstyle", ".stack-work"]
normalization_version = 1
identifiers = ["variable", "name", "constructor", "operator"]
comments = ["comment", "haddock"]
containers = ["class", "instance"]
transparent = ["haskell", "declarations", "class_declarations", "instance_declarations"]
widen_to = []
merge_adjacent = ["function"]
keep_name = ["instance"]
name_trim = "()"
```

Check `identifiers`, `comments` and `transparent` against the grammar's `node-types.json` and correct them; the tests below are the authority.

- [ ] **Step 2: Write the failing extraction tests**

```rust
const SRC: &str = r#"module Shop.Till (ring, Till(..)) where

import Data.List (sort)

-- | Ring up a sale.
ring :: Int -> Int -> Int
ring 0 _ = 0
ring price qty = total
  where
    total = price * qty

data Till = Till { drawer :: Int }

class Priced a where
  price :: a -> Int
  price _ = 0

instance Priced Till where
  price = drawer

(<+>) :: Int -> Int -> Int
a <+> b = a + b
"#;

#[test] fn finds_haskell_definitions() {
    // (name, kind, parent) ==
    //   ("", "module", None), ("ring", "function", ""), ("Till", "type", ""), ("Priced", "class", ""),
    //   ("Priced.price", "function", "Priced"), ("Priced Till", "instance", ""),
    //   ("Priced Till.price", "function", "Priced Till"), ("<+>", "function", "")
}
#[test] fn a_signature_and_its_equations_are_one_definition() {
    // def "ring": start_line == 6 (the signature), end_line == 10 (the where binding)
}
#[test] fn where_bindings_are_not_definitions()   // no definition is named "total" or "ring.total"
```

- [ ] **Step 3: Write the failing table tests**

```rust
// (name in the first source, first source, name in the second source, second source)
const EQUAL: &[(&str, &str, &str, &str)] = &[
    // renaming a function renames its signature and every equation
    ("ring", "ring :: Int -> Int\nring 0 = 0\nring n = n + 1\n", "charge", "charge :: Int -> Int\ncharge 0 = 0\ncharge n = n + 1\n"),
    ("<+>",  "(<+>) :: Int -> Int -> Int\na <+> b = a + b\n",     "<->",    "(<->) :: Int -> Int -> Int\na <-> b = a + b\n"),
    ("f",    "-- | Old.\nf :: Int\nf = 1\n",                     "f",      "-- | New.\nf :: Int\nf = 1 -- one\n"),
    ("f",    "f x = g x\n  where\n    g y = y\n",                "f",      "f x = g x\n    where\n        g y = y\n"),
];
const DIFFERENT: &[(&str, &str, &str, &str)] = &[
    ("f", "f a b = a * b\n",                       "f", "f a b = a + b\n"),
    ("f", "f x = g x\n  where\n    g y = y\n",     "f", "f x = g x\n  where\n    g y = y + 1\n"),
    ("f", "f :: Int -> Int\nf x = x\n",            "f", "f :: Integer -> Integer\nf x = x\n"),
    ("f", "f (Just x) = x\nf Nothing = 0\n",       "f", "f Nothing = 0\nf (Just x) = x\n"),
    ("T", "data T = A | B\n",                      "T", "data T = A | C\n"),
];
```

- [ ] **Step 4: Run them; expect failures**

Run: `cargo test -p sorcerer-leyline-lang --test extract_haskell --test rules_haskell`

- [ ] **Step 5: Register Haskell and make the tests pass**

One new registry entry. `name_trim = "()"` makes `(<+>) ::` and `a <+> b =` one name, so they merge. If anything in `extract.rs` or `normalize.rs` needs to change, make the change generic and driven by `language.toml`.

- [ ] **Step 6: Add the formatter-invariance test**

Six to ten Haskell files under `tests/corpus/haskell/` covering records, `where` and `let`, guards, `case`, operators, type classes and instances, `do` blocks, and import lists. `formatter_haskell.rs` formats each with `ormolu` and asserts the same `(name, kind, shape, skeleton)` list, gated on `LEYLINE_REQUIRE_TOOLS` like Task 5. Extend the rules as in Task 5 Step 6, each new rule with a `DIFFERENT` row. A rule kind that sorts a node's children may be needed for import lists; add it only if `ormolu` reorders them, and only for nodes where order cannot change behaviour.

- [ ] **Step 7: Add the neutrality check**

`scripts/check-language-neutral.sh` fails if any file under `crates/*/src` other than `crates/leyline-lang/src/registry.rs` contains `python` or `haskell` (case-insensitive). Add it and an `ormolu` install (release binary, pinned version) to the CI job.

Run: `scripts/check-language-neutral.sh && cargo test --workspace`
Expected: both pass.

- [ ] **Step 8: Commit**

```bash
git add -A && git commit -m "feat(lang): Haskell, by data and generic rules only"
```

---

### Task 10: The real corpora

**Files:**
- Create: `scripts/fetch-corpora.sh`
- Test: `crates/leyline-cli/tests/corpus.rs` (all tests `#[ignore]`)
- Modify: `.github/workflows/ci.yml`, `docs/design/2026-11-14-engine-m1-lineage-and-diff.md` (section 11)

**Interfaces:**
- Consumes: the `leyline` binary. Produces the corpora Part 2 uses.

- [ ] **Step 1: Write the fetch script**

`scripts/fetch-corpora.sh` clones, with full history, into `target/corpora/`:

| Directory | Repository | Commit |
|---|---|---|
| `olifant` | `https://github.com/sorcererdev/olifant` | `ea15e113f825e8219918bd155ea30e1372ee0e2f` |
| `httpx` | `https://github.com/encode/httpx` | `26d48e0634e6ee9cdc0533996db289ce4b430177` (tag 0.28.1) |

It checks out the pinned commit detached and is a no-op when the directory is already at that commit.

- [ ] **Step 2: Write the corpus tests**

Each reads `target/corpora/<name>` and fails with "run scripts/fetch-corpora.sh" if it is missing.

```rust
#[test] #[ignore] fn both_corpora_index_and_are_deterministic()
    // for each corpus: `defs --json --at <pinned>` exits 0 twice, with fresh stores and 1 and 8 threads; stdout bytes equal
#[test] #[ignore] fn olifant_haskell_partial_rate_is_within_bounds()
    // over definitions with language "haskell": partial / total <= 0.05; the failure message prints the rate
#[test] #[ignore] fn httpx_is_formatter_invariant()
    // for every *.py under httpx/httpx: the four ruff variants of Task 5 give the same (name, kind, shape, skeleton) list
#[test] #[ignore] fn olifant_is_formatter_invariant()
    // for every *.hs under olifant/src that ormolu accepts: same check; print how many files ormolu rejected
#[test] #[ignore] fn report_timings()
    // prints wall time for a cold and a warm `defs` on each corpus, and the definition counts; never fails
```

- [ ] **Step 3: Run them**

Run: `scripts/fetch-corpora.sh && cargo test --release -p sorcerer-leyline --test corpus -- --ignored --nocapture`

Fix what fails by the rule of Task 5 Step 6: narrowest rule, a `DIFFERENT` row for each, known differences listed in `SOURCES`. A partial rate over 5 percent is a stop: report to the owner (design section 12).

- [ ] **Step 4: Record the measurements and add the CI job**

In design section 11, add the measured cold and warm times and definition counts for one tree of each corpus, marked MEASURED. The criterion-3 figures for full history stay ESTIMATE until Part 2. Add a CI job `corpus` that caches `target/corpora`, runs the fetch script, and runs the ignored tests in release mode with `LEYLINE_REQUIRE_TOOLS=1`.

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "test: real corpora for Olifant and httpx; measurements recorded"
```

---

## When this plan is done

`leyline defs` and `leyline show` work on any Python or Haskell repository, the store caches by blob, and both languages are formatter-invariant on real code. Report to the owner with the spike's numbers and the corpus measurements, then write Part 2.
