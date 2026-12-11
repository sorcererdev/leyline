# Copies and near copies. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `leyline dupes` reports families of copies at four levels (identical, the same but for names, the same but for names and values, alike), ordered by the lines they repeat, with test code apart.

**Architecture:** The language crate gains two more texts of a definition, computed from a parse and never stored: the frame (the `skeleton` text with literals as marks) and the blank text (the frame with every identifier as one mark), from which come a hash and the runs of items. A new pure crate turns definitions with their hashes, runs, sizes and lines into families: exact sets by equal hashes, then alike families joined only when every pair is alike. The same crate gathers its input: it reads the store's definitions as `dupes` does today and parses the revision's files for the new values. The command prints the report. (Design 6.8 puts the parsing in the command; it is in the new crate so that the corpus tests and the command share it. What is done is the same.) A probe tree and an oracle built on Python's `ast` are written first and judge the result.

**Tech Stack:** Rust stable, the existing workspace, one new workspace crate (`sorcerer-leyline-dupes`), no new external crate; one Python script, standard library only, for the oracle.

**Spec:** `docs/design/2026-11-19-duplication.md` ("the design"). It is part 4a of `docs/design/2026-11-14-engine-m1-lineage-and-diff.md`, section 15.2.

## Global Constraints

- **Frozen:** no change to `crates/leyline-history/src/params.rs`, to anything under `crates/leyline-history/src/matching/`, to `EVENTS_VERSION`, to `languages/*/language.toml` or `tags.scm`. `crates/leyline-lang/tests/pinned_hashes.rs` passes untouched. `ParsedFile::shingles` and `sorcerer_leyline_lang::SHINGLE` give what they give today.
- **Nothing is stored.** The store's schema, `docs/store.md`, `Language::data_fingerprint` and every store key stay as they are. A store written before this change serves it unchanged.
- **No language name in the core.** `scripts/check-language-neutral.sh` passes: no file under `crates/*/src` except `crates/leyline-lang/src/registry.rs` contains `python` or `haskell`, in any case, comments included. What a literal is and where test code lives are data in `languages/<name>/likeness.toml` and `languages/<name>/tests.toml`.
- **Determinism:** the report does not depend on file order, thread count or map iteration order.
- **The exact levels are facts.** No threshold, constant or size other than `DUPES_MIN_SIZE` and `VALUES_SHARE` decides whether two definitions are in one exact set.
- **Every pair at or above the threshold is found.** A faster way of finding pairs gives the result of scoring every pair.
- **The four constants** (`ALIKE_RUN = 5`, `ALIKE_THRESHOLD = 0.6`, `ALIKE_MIN_SIZE = 50`, `VALUES_SHARE = 0.5`) are starting values. Builders do not tune them; Task 6 settles them, on httpx alone.
- **No new external crate.** `rayon`, `serde`, `toml`, `blake3`, `globset` are in the workspace already.
- **Other repositories are read-only**; stores, listings and reports for them go under this repository's `target/`.
- **No personal names** in any committed file. The second project is "a 582-file Django project"; none of its paths, names or commit ids is committed, and no test message prints one.
- **The oracle is not a source for the engine.** Builders of Tasks 2 to 5 may run `spikes/2026-11-duplication/oracle.py`; they do not port its code.
- **Checks before every commit:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-language-neutral.sh`.
- **Commits** end with the trailer your session specifies.

## Review Focus

1. **A literal with code or oddities inside it**: a string holding an escape, a quote of the other kind, bytes that are not UTF-8; an interpolation that itself holds a string (`f"{d['k']}"`); a number with underscores or a suffix. The mark swallows the text and nothing else; the inner string is a value too. (Task 2)
2. **A definition smaller than a run, and a container with nothing of its own**: fewer items than `ALIKE_RUN`, a class whose body is only members, a definition whose only items are marks. One run of all its items; no division by zero in the share of values or in the likeness of two empty lists. (Tasks 2, 3)
3. **Scores at the threshold and equal scores**: two pairs with exactly the same score that cannot both join; a pair exactly at `ALIKE_THRESHOLD`. The same families in any input order. (Task 3)
4. **Many definitions of one frame** (generated code: 2,000 functions that differ in a name and a number). They are one unit, one family, and the run finishes in seconds. (Tasks 3, 5)
5. **A file the store has and the parse cannot give the same way**: over its budget at `dupes` time, or a different number of definitions. `dupes` fails naming the file, as the index does for a budget, and prints no partial report. (Task 4)

## File Structure

| File | Responsibility |
|---|---|
| `spikes/2026-11-duplication/probe/` | Planted copies and decoys, Python and Haskell |
| `spikes/2026-11-duplication/expected-families.tsv` | What the probe must give |
| `spikes/2026-11-duplication/oracle.py` | Which functions are the same but for names and values, by Python's `ast` |
| `languages/<name>/likeness.toml`, `tests.toml` (new, both languages) | Literal kinds and their kept children; test path patterns |
| `crates/leyline-lang/src/config.rs`, `registry.rs` | Reading the two files; `Language::test_paths` |
| `crates/leyline-lang/src/normalize.rs`, `hash.rs`, `similarity.rs`, `parsed.rs` | The frame and blank texts, the frame hash, runs of a given length, `ParsedFile::likeness` |
| `crates/leyline-dupes/` (new crate) | `exact.rs`: exact sets. `alike.rs`: units, scores, joining. `report.rs`: nesting, lines repeated, sections, order. These three take plain values and read nothing. `gather.rs`: the definitions of a revision, from the store and a parse |
| `crates/leyline-cli/src/dupes.rs`, `render.rs`, `main.rs` | `--level`, `PATH`, the human report and the JSON |
| `crates/leyline-cli/tests/history.rs` | The command's tests |
| `crates/leyline-cli/tests/dupes_corpus.rs` (new) | The probe with the real parser; the listing for the oracle; the reports of Task 6 |
| `README.md`, `docs/json.md` | The command as it now is |

## Two formats

**The probe's expectations**, `expected-families.tsv`, tab-separated, `#` starts a comment:

```
together<TAB>LEVEL<TAB>address<TAB>address...     these and no others are one family, at this level
apart<TAB>address<TAB>address                     these two are in no family together
unlisted<TAB>address                              in no listed family
section<TAB>code|tests<TAB>address                its family is under this heading
inside<TAB>LEVEL<TAB>address<TAB>address...       within an alike family, these are one exact set at this level
```

`LEVEL` is `identical`, `names`, `values` or `alike`.

**The listing for the oracle**, tab-separated, one function a line, sorted by path then first line:

```
path<TAB>first_line<TAB>last_line<TAB>data<TAB>set
```

Every definition of kind `function` with a whole size of at least `DUPES_MIN_SIZE`, and every function in an exact set even when it is smaller (design 13 item 5). `data` is `1` when the engine holds it mostly values, else `0`. `set` is a number shared by the functions of one exact set (design 6.3, with the levels cut at `values`), or `-` for a function in none.

---

### Task 1: The probe, the oracle, and the state before (run by the controller)

**Files:**
- Create: `spikes/2026-11-duplication/probe/**`, `expected-families.tsv`, `oracle.py`, `oracle-on-probe.txt`, `probe.sha256`

**Interfaces:**
- Produces: the probe tree and its expectations in the format above; `python3 -I spikes/2026-11-duplication/oracle.py TREE LISTING [--names]`, which prints with `--names` one line a function (`agree|DISAGREE|undecided<TAB>path:first_line<TAB>the listing's companions<TAB>the oracle's companions`) and always a last line `in a family F, agree A, disagree X, undecided U; bar: MET` or `NOT MET`, the bar being `X <= max(2, F / 100)`. `F` counts the functions that the listing or the oracle puts with another. A function disagrees when the set of functions the listing puts with it is not the set the oracle does. Exit status 0 whatever the bar.

- [ ] **Step 1: The probe tree is written** with every case of design section 8's list, each in files of its own so that an address names its case, and `expected-families.tsv` beside it. Functions meant to be compared at the alike level have at least 30 statements, so that the rows hold for any threshold between 0.5 and 0.8 and any floor up to 100 items; "one statement in ten" means three of thirty, "half" fifteen. The probe is not a package any tool installs; nothing in it is executed.
- [ ] **Step 2: The oracle is written** by a writer who is given this task's text, design sections 6.1 and 8, and the probe tree, and reads nothing under `crates/` and no other section of the design. It follows design section 8 to the letter; where that text does not settle a case it answers `?` for the function, which is then undecided.
- [ ] **Step 3: A second reader tests the oracle** against Python itself on cases of its own making (at least: a decorator, a nested function, a lambda, a comprehension, keyword arguments, a `global`, a string prefix in each case and order, an f-string with a nested string, two strings side by side, an empty string, a recursive call, `True` against `1`). Each defect is fixed by the writer; at most five rounds.
- [ ] **Step 4: The oracle is run on a hand-written listing of the probe** (the listing the expectations imply for the probe's Python functions) and its output kept as `oracle-on-probe.txt`: no `DISAGREE`.
- [ ] **Step 5: The state before.** `leyline dupes` and `dupes --json` from `main`, on httpx at `0.28.1` and on the second project, saved under `target/measurement/dup/before/`.
- [ ] **Step 6: Commit** the probe, the expectations, the oracle, `oracle-on-probe.txt` and `probe.sha256` (the SHA-256 of `expected-families.tsv` and of `oracle.py`), before any code of Task 2.

---

### Task 2: The frame, the blank text and the runs

**Files:**
- Create: `languages/python/likeness.toml`, `languages/haskell/likeness.toml`, `languages/python/tests.toml`, `languages/haskell/tests.toml`, `crates/leyline-lang/tests/likeness_python.rs`, `crates/leyline-lang/tests/likeness_haskell.rs`
- Modify: `crates/leyline-lang/src/config.rs`, `registry.rs`, `normalize.rs`, `hash.rs`, `similarity.rs`, `parsed.rs`, `lib.rs`

**Interfaces:**
- Consumes: the walker and sinks of `normalize.rs`; `Flavor`; `shingle_hashes`.
- Produces:

```rust
// languages/<name>/likeness.toml
// [[literals]]
// node = "string"                           # a node of this kind is one value
// keep = ["string_start", "interpolation"]  # children still written, as the shape text writes them
//
// languages/<name>/tests.toml
// paths = ["tests/", "test/", "test_*.py", "*_test.py", "tests.py", "conftest.py"]   # gitignore syntax

/// Which of the two texts.
pub enum LikenessText { Frame, Blank }

/// The text of definition `index`, or None if out of range. For tests and for reading.
pub fn likeness_text(lang: &Language, source: &[u8], index: usize, which: LikenessText) -> Option<String>;

/// What `dupes` needs of a definition beyond its stored hashes: its own, not its members'.
pub struct Likeness {
    pub frame: Hash,        // of the frame text, under the new flavour "frame"
    pub runs: Vec<u64>,     // every `run` consecutive items of the blank text, sorted, with repeats;
                            // one hash of all its items when it has fewer
    pub identifiers: u32,   // identifier leaves the skeleton numbers, each occurrence
    pub values: u32,        // literal marks
}

impl ParsedFile<'_> {
    pub fn likeness(&self, index: usize, run: usize) -> Result<Option<Likeness>, OverBudget>;
}

impl Language {
    /// The patterns of `tests.toml`; empty when the language has none.
    pub fn test_paths(&self) -> &[String];
    /// For tests of the generic machinery: this language with the given `likeness.toml`.
    #[doc(hidden)] pub fn with_likeness(self, likeness_toml: &str) -> Language;
}
```

A language with no `likeness.toml` has no literal kinds: its frame text is its `skeleton` text. Neither new file enters `data_fingerprint`. A literal's mark and the blank identifier mark are written in a form no source text is written as, and each is one item. The definition's own name stays `$self` in both texts. Hashing of runs has its own header, so no run of length 3 equals a `shingles` hash.

- [ ] **Step 1: Write the failing tests** in `likeness_python.rs`, as rows of (definition name, source, source) in the manner of `rules_python.rs`:
  - `FRAME_EQUAL`: every local renamed; `'a'` against `'b'`; `""` against `"a"`; `1` against `22`; `1.5` against `2.5`; `b'a'` against `b'bb'`; `f"{x} a"` against `f"{x} b"`; `f"{x}"` against `f"x={x}"`; `f"{x}{y}"` against `f"{x} {y}"`; a string holding `\n` and `'` against a plain one; `1_000` against `7`.
  - `FRAME_DIFFERENT`: `'a'` against `b'a'`; `1` against `1.0`; `True` against `False`; `None` against `0`; `f"{x}"` against `f"{y.z}"`; `'a' 'b'` against `'ab'`; `x + 1` against `x - 1`; a renaming that merges two names (`a + b` against `a + a`).
  - `BLANK_EQUAL`: `a + b` against `a + a`; and every row of `FRAME_EQUAL`.
  - `BLANK_DIFFERENT`: `x + 1` against `x - 1`; `True` against `False`.
  - `likeness_counts`: for `def f(a):\n    return g(a, 'x', 2)\n`, `identifiers == 3` (`a`, `g`, `a`) and `values == 2`.
  - `runs_of_a_short_definition`: a definition of fewer than 5 items has exactly one run; of exactly 5, one; of 7, three.
  - `an_inserted_line_keeps_most_runs`: a 30-statement function and the same with one statement added share at least 80 percent of their runs (`similarity`), while their frames differ.
  - `nothing_existing_moves`: for the sources of this file, `shape`, `skeleton`, `tree` and `shingles` are the same with and without `likeness.toml` (via `with_likeness`).
  - `the_data_files_parse`: both registered languages have literal kinds and test paths; an unknown key in either file is an error at load.
  And in `likeness_haskell.rs`: one `FRAME_EQUAL` row for a renamed function, one for a changed string and one for a changed number; one `FRAME_DIFFERENT` row for a changed operator.
- [ ] **Step 2: Run them to see them fail.** `cargo test -p sorcerer-leyline-lang --test likeness_python --test likeness_haskell`. Expected: FAIL to compile, `likeness_text` not found.
- [ ] **Step 3: Implement** the reading of the two files, the two texts, the frame hash, runs of a given length and `ParsedFile::likeness`. The walks count against the file's budget like the others.
- [ ] **Step 4: Run the tests and the checks.** Expected: PASS; `pinned_hashes` untouched and passing.
- [ ] **Step 5: Commit.**

---

### Task 3: Families (the new crate)

**Files:**
- Create: `crates/leyline-dupes/Cargo.toml`, `src/lib.rs`, `src/exact.rs`, `src/alike.rs`, `src/report.rs`, `tests/families.rs`, `tests/properties.rs`

**Interfaces:**
- Consumes: `sorcerer_leyline_lang::{Hash, similarity}`.
- Produces:

```rust
pub const ALIKE_RUN: usize = 5;
pub const ALIKE_THRESHOLD: f64 = 0.6;
pub const ALIKE_MIN_SIZE: u64 = 50;
pub const VALUES_SHARE: f64 = 0.5;

pub struct Params { pub min_size: u64, pub alike_min_size: u64, pub threshold: f64, pub values_share: f64 }
impl Params { pub fn new(min_size: u64) -> Params }   // the constants above, with the caller's floor

/// One definition as the caller knows it. Definitions of one file share `file`.
pub struct Def {
    pub address: String,
    pub kind: String,
    pub file: u32,
    pub index: u32,              // its position in its file
    pub parent: Option<u32>,     // the position of the definition directly around it
    pub tree: Hash,
    pub skeleton: Hash,
    pub frame: Hash,
    pub size: u64,               // its own items
    pub lines: u32,
    pub runs: Vec<u64>,          // its own, sorted, with repeats
    pub identifiers: u32,        // its own
    pub values: u32,             // its own
    pub test: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level { Identical, Names, Values, Alike }

pub struct ExactSet { pub level: Level, pub members: Vec<usize> }      // indexes into `defs`, in address order
pub fn exact_sets(defs: &[Def], loosest: Level, params: &Params) -> Vec<ExactSet>;

/// For each definition, its whole size, and whether it is mostly values (design 6.2).
pub fn whole_sizes(defs: &[Def]) -> Vec<u64>;
pub fn mostly_values(defs: &[Def], params: &Params) -> Vec<bool>;

pub struct Member { pub def: usize, pub exact: Option<(u32, Level)> }  // set number from 1, within the family
pub struct Family { pub level: Level, pub likeness: Option<f64>, pub members: Vec<Member>, pub lines_repeated: u64 }
pub struct Section { pub families: Vec<Family>, pub definitions: usize, pub lines_repeated: u64 }
impl Section { pub fn of(families: Vec<Family>) -> Section }
pub struct Report { pub code: Section, pub tests: Section }
pub fn report(defs: &[Def], loosest: Level, params: &Params) -> Report;
```

A definition of kind `module` is never a member. Whole size, whole runs, whole counts and the three whole hashes are computed here from `parent` (design 6.2); how the whole hashes are combined is the builder's, provided equal means equal all the way down and in the same order. `exact_sets` with `loosest` `Values` or `Alike` is design 6.3; with `Names`, sets of equal whole names hash; with `Identical`, of equal `tree`. `report` is design 6.3 to 6.6: exact sets, units, scores, joining, the nesting rule, lines repeated, the two sections, the order. `Member::exact` is set only in an alike family, for a member whose exact set has another member in that family. `Family::likeness` is the lowest score between two units of an alike family, and `None` otherwise.

- [ ] **Step 1: Write the failing tests** in `tests/families.rs`, on definitions built by a small helper (hashes from a label, runs from a list of numbers):
  - `equal_trees_are_identical`, `equal_names_hashes_are_names`, `equal_frames_are_values`: two definitions each; the level is the tightest that holds; a third that is only frame-equal makes the family `Values`.
  - `kinds_do_not_mix`; `a_module_is_never_a_member`; `under_the_floor_is_not_compared` (whole size 19 against 20).
  - `a_class_is_one_family`: two classes whose three methods pair up identically give one family of the two classes and no family of methods; with one extra copy of a method outside, that method's family lists all three and its lines repeated count the two inside as one.
  - `mostly_values_stops_at_names`: a definition is mostly values when `values / (identifiers + values) >= VALUES_SHARE`, counted whole. With 5 values and 5 identifiers it is; with 4 and 5 it is not; with neither it is not. Two that are, with equal frames and different skeletons, are in no set; with equal skeletons, a `Names` set.
  - `alike_needs_every_pair`: runs chosen so that A–B and B–C both score 0.7 and A–C 0.4, addresses in that order: the family is A and B (the tie goes to the pair whose first address is lower), and C is in none. With B–C at 0.8 instead, the family is B and C.
  - `the_likeness_is_the_lowest_pair`: three units pairwise at 0.9, 0.8, 0.7 give `likeness == Some(0.7)`.
  - `exactly_at_the_threshold_joins`; `just_under_does_not`.
  - `exact_sets_inside_an_alike_family`: two frame-equal definitions and a third alike to both: one `Alike` family of three, the two marked `Some((1, Level::Values))`, the third `None`.
  - `under_the_alike_floor_is_exact_only`: whole size between the two floors.
  - `tests_apart`: a family of two test definitions is under `tests`; of one test and one other, under `code`.
  - `the_order`: families by lines repeated, then first address; members by address; `lines_repeated` of an alike family of 70, 64, 64 and 46 lines is 174.
  - `the_level_cut`: an input with an identical pair, a renamed pair, a pair that differs in a value and an alike pair. `Identical` gives the first only; `Names` the first two, labelled `Identical` and `Names`; `Values` the first three; `Alike` all four. A definition equal to another only at a level looser than the cut is in no family.
  And in `tests/properties.rs`, over a few hundred generated inputs (the workspace's existing generator; no new dependency):
  - `every_pair_of_an_alike_family_is_alike`.
  - `input_order_does_not_matter`: the report of a shuffled input is the same.
  - `pairs_equal_brute_force`: the pairs at or above the threshold that the crate finds are those of scoring every pair.
  - `two_thousand_of_one_frame_are_one_unit`: finishes, one family.
- [ ] **Step 2: Run them to see them fail.** `cargo test -p sorcerer-leyline-dupes`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `exact.rs`, `alike.rs`, `report.rs`.
- [ ] **Step 4: Run the tests and the checks.** Expected: PASS.
- [ ] **Step 5: Commit.**

---

### Task 4: The command

**Files:**
- Create: `crates/leyline-dupes/src/gather.rs`, `crates/leyline-dupes/tests/gather.rs`
- Modify: `crates/leyline-dupes/Cargo.toml`, `src/lib.rs`, `crates/leyline-cli/Cargo.toml`, `src/dupes.rs`, `src/render.rs`, `src/main.rs`, `crates/leyline-cli/tests/history.rs`, `tests/language_data.rs`, `README.md`, `docs/json.md`

**Interfaces:**
- Consumes: `lineages_at` and `DefAt` as today; `Repo::read_blob`; `parse_file`; `ParsedFile::likeness`; `Language::test_paths`; `sorcerer_leyline_history::IgnoreSet::parse` for the test patterns; `sorcerer_leyline_dupes::{report, Params, Level, Def}`; `DUPES_MIN_SIZE`.
- Produces:

```rust
// crates/leyline-dupes/src/gather.rs
pub enum GatherError {
    History(sorcerer_leyline_history::Error),
    /// The parse of this file does not give the definitions the store has for it.
    Differs { path: String },
    /// This file ran over its budget.
    OverBudget { path: String },
}
/// Every definition at `commit`, sorted by path then position, with what a parse adds.
/// Requires the history indexed, as `lineages_at` does.
pub fn definitions<S: Store + LineageStore>(
    repo: &Repo, store: &S, commit: &CommitId, options: &Options, run: usize,
) -> Result<Vec<Def>, GatherError>;
```

and `leyline dupes [PATH] [--at REV] [--level identical|names|values|alike] [--json]`, default `alike`.

The human report, exactly:

```
Outside tests: {F} famil{y|ies}, {D} definition{s}, {L} line{s} repeated
{label}: {N} copies, {lines}, {R} repeated
  {address}
  {label of an exact set}:
    {address}
Tests: {F} famil{y|ies}, {D} definition{s}, {L} line{s} repeated
```

`{label}` is `identical`, `same but for names`, `same but for names and values`, or `alike, {P}% or more` with `P` the likeness times 100 rounded down. `{lines}` is `{n} line{s}` when every member has as many, else `{min} to {max} lines`. Numbers of a thousand or more take `,` as today. Both headings are always printed. In an alike family the members of each exact set of two or more come first, set by set, under their label and four spaces in; the others follow, two spaces in. `PATH` keeps the families with a member under it, and the headings count what is kept.

The JSON is design 6.7: `commit`, `code`, `tests`; each family `level`, `likeness` (alike only), `lines_repeated`, `definitions` of `address`, `lines`, `size` (whole) and, where set, `exact: { set, level }`.

`definitions` reads and parses each blob once, in parallel, and puts the results back in the store's order. The parse of a file must give as many definitions as the store has for it, of the same names; if it does not, or runs over its budget, `dupes` fails with the file's path and prints no report.

- [ ] **Step 1: Write the failing tests** in `history.rs`, on fixture repositories:
  - The existing `dupes` tests keep their repositories and their families and are re-pointed to `--level identical`: each asserts the same definitions in the new format.
  - `dupes_reports_the_four_levels`: a repository with a verbatim copy, a renamed copy, a copy with a changed string, and a 30-statement function with three statements added, asserts the whole output.
  - `dupes_lists_an_exact_set_inside_an_alike_family`: the block of design 6.7.
  - `dupes_puts_test_code_apart`: `tests/test_a.py` and `tests/test_b.py` under `Tests`; `src/a.py` and `tests/test_a.py` under `Outside tests`.
  - `dupes_level_cuts_before_families`: `--level names` on the repository above lists two families and not the others.
  - `dupes_json_matches_the_contract`: rewritten for the new keys, every key of design 6.7 checked, `likeness` and `exact` absent where the design says.
  - `dupes_of_an_empty_report_prints_both_headings`.
  - In `crates/leyline-dupes/tests/gather.rs`: `definitions_match_the_store` (addresses, kinds, `tree`, `skeleton`, sizes and lines are the store's; `test` follows `tests.toml`); `a_parse_that_differs_fails_naming_the_file` (the join is given one definition too few); `a_file_over_its_budget_fails_naming_it` (a budget of zero at gather time on an indexed repository).
  - `the_readme_dupes_example_is_real_output`: kept, for the new README block.
  - In `language_data.rs`: `dupes` runs for a language registered with no `likeness.toml` and no `tests.toml` (everything under `Outside tests`).
- [ ] **Step 2: Run them to see them fail.** `cargo test -p sorcerer-leyline-dupes --test gather` and `cargo test -p sorcerer-leyline --test history dupes`. Expected: FAIL.
- [ ] **Step 3: Implement** `gather.rs` and the command, and rewrite the `dupes` sections of `README.md` and `docs/json.md` for it.
- [ ] **Step 4: Run the tests and the checks.** Expected: PASS.
- [ ] **Step 5: Commit.**

---

### Task 5: The probe with the real parser, and what Task 6 reads

**Files:**
- Create: `crates/leyline-cli/tests/dupes_corpus.rs`

**Interfaces:**
- Consumes: the probe and `expected-families.tsv` (Task 1); the listing format above; `sorcerer_leyline_dupes::{definitions, exact_sets, whole_sizes, mostly_values, report, Params}`; `common::corpora`.
- Produces, as tests:
  - `the_duplication_probe_holds_every_row` (not ignored): makes a git repository of the probe in a temporary directory, runs `dupes --json`, and checks every row of `expected-families.tsv`, naming each row that fails.
  - `list_exact_sets` (`#[ignore]`): writes the listing for httpx at its pinned commit to `{out}/httpx-exact.tsv`, and for the second project to `{out}/second-exact.tsv` when `LEYLINE_SECOND_PROJECT` and `LEYLINE_SECOND_COMMIT` are both set. `{out}` is `LEYLINE_DUPES_OUT`, else `target/dupes-corpus`.
  - `duplication_reports` (`#[ignore]`): for the same projects and for Olifant, writes `{name}-levels.txt` (families, definitions and lines repeated at each level, for code and for tests) and `{name}-families.tsv` (one line a family member: section, family number in report order, level, likeness, address, first line, last line, exact set). It also reads `LEYLINE_DUPES_PARAMS`, when set, as `run,threshold,min_size,share` in place of the constants, for Task 6's tuning; without it the constants are used.
  - `two_thousand_alike_definitions_finish` (`#[ignore]`): a generated repository of 2,000 functions pairwise about 80 percent alike; prints the seconds `dupes` took.
  No message of these tests prints a path, an address or a commit of the second project.

- [ ] **Step 1: Write the four tests.**
- [ ] **Step 2: Run the probe test.** `cargo test -p sorcerer-leyline --test dupes_corpus the_duplication_probe`. Expected: PASS; if a row fails, the defect is in Tasks 2 to 4 and is fixed there, not in the expectations. A row that is itself wrong goes to the controller.
- [ ] **Step 3: Run the ignored tests once** on httpx and confirm the files are written.
- [ ] **Step 4: Run the checks. Commit.**

---

### Task 6: The constants, the freeze, one comparison, the outcome (run by the controller)

After the whole-branch review and its one fix wave.

- [ ] **Step 1: Settle the four constants on httpx alone.** `duplication_reports` is run on httpx over a small grid of `LEYLINE_DUPES_PARAMS` around the starting values. A reader given httpx's alike families and the source at three candidate settings judges them by the definition of design section 8. The setting with the most lines repeated among those with at most 5 percent not copies is taken. An implementer writes the values into `crates/leyline-dupes`; the reason is recorded. The second project is not looked at.
- [ ] **Step 2: Freeze.** All checks pass; a local tag `frozen-dupes`.
- [ ] **Step 3: One run on each project** from a fresh store under `target/`: `list_exact_sets`, `duplication_reports`, `two_thousand_alike_definitions_finish`, and `dupes` timed on the second project with its history indexed.
- [ ] **Step 4: The bars of design section 8.** Bar 1: the probe test. Bar 2: the oracle on each listing. Bar 3: a reader given the second project's alike families outside tests, the source and the definition, and nothing else. Bar 4: the timing. Every oracle disagreement is read.
- [ ] **Step 5: What is reported without a bar** (design section 8): the names and values families of each project read for boilerplate; httpx's alike families; 30 alike families under Tests on each; Olifant's families counted and 30 read; the levels table of each project; the 2,000-definition timing.
- [ ] **Step 6: The outcome**, `docs/plans/2026-11-19-duplication-outcome.md`, in the manner of the earlier outcomes: results against the bars, the constants and why, what the build changed in the design (as a section 13 of the design), found and left, left for the owner, the rulings. The reader's labels for httpx go under `docs/measurements/2026-11-19-duplication/`; nothing of the second project is committed. `docs/decisions.md` gets its entry.
