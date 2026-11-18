# Names a module re-exports. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Where the index's answer for a name is not usable, the engine looks the name up in the module it is reached through, so that names re-exported through a star import become edges and are counted as resolved by the engine.

**Architecture:** One lookup, `exports(module, name)`, built once per tree from each module's top-level definitions and import statements, and used in two places when the graph classifies a name. The language crate lists a file's import statements; the data file names the node kind of a star import. Nothing stored changes; `meaning`, the cause walk and the diff read the graph and need no change.

**Tech Stack:** Rust stable, the existing workspace; no new crate.

**Spec:** `docs/design/2026-11-17-star-reexports.md` ("the design"). It changes the dependency half of `docs/design/2026-11-17-engine-m1-part3-dependency-half.md` ("the part 3 design").

## Global Constraints

- **Frozen:** no change to `crates/montjoie-history/src/params.rs`, to anything under `crates/montjoie-history/src/matching/`, to `EVENTS_VERSION`, to `languages/*/language.toml` or `tags.scm`. `crates/montjoie-lang/tests/pinned_hashes.rs` passes untouched. `MEANING_VERSION` and `POSITIONS_VERSION` stay as they are.
- **Nothing the index resolves to a definition that the engine trusts today changes.** The only answer of the index that changes is "this bare name is a module", in the case of design 6.2.
- **No language name in the core.** `scripts/check-language-neutral.sh` passes: no file under `crates/*/src` except `crates/montjoie-lang/src/registry.rs` contains `python` or `haskell`, in any case, comments included. The node kind of a star import is data in `languages/python/deps.toml`.
- **Determinism:** nothing in the graph depends on file order, thread count or map iteration order.
- **The engine installs and fetches nothing**; `scip-python` is the copy at `spikes/2026-11-engine-m1/node/node_modules/.bin/scip-python` (0.6.8). No new crate.
- **Other repositories are read-only**; stores, exports and reports for them go under this repository's `target/`.
- **No personal names** in any committed file. The second project is "a 582-file Django project"; none of its paths, names or commit ids is committed.
- **The fact files are not yours to read.** No builder or reviewer opens `httpx-reexport-facts.toml` or anything under the directory `MONTJOIE_DEPS_FACTS_DIR` names before Task 6.
- **Checks before every commit:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `scripts/check-language-neutral.sh`.
- **Commits** end with the trailer your session specifies.

## Review Focus

1. **A cycle of star imports** (`a` imports `*` from `b`, `b` from `a`; a module that star-imports itself). The lookup ends, and gives the same answer whichever module it starts from. (Task 3)
2. **A long chain of star imports** (a thousand modules, each star-importing the next). No stack overflow, and time that grows with the chain, not with its square. (Task 3)
3. **A name that follows something across more than the separator** (`pkg . beta`, a line break, a comment between). It is not "directly preceded": nothing changes for it. (Task 3)
4. **A name inside a node written as source** (`f'{pkg.beta()=}'`). Hidden names are classified in the same source order, so the lookup applies and the edge is there. (Task 3)
5. **A tree where a star-imported module is not among the files the engine reads** (ignored, too large). The chain stops there; the name stays as it was. (Task 3)

## File Structure

| File | Responsibility |
|---|---|
| `languages/python/deps.toml` | `star = ["wildcard_import"]` |
| `crates/montjoie-lang/src/parsed.rs` | `ParsedFile::import_statements` |
| `crates/montjoie-deps/src/config.rs` | `DepsConfig.star` |
| `crates/montjoie-deps/src/graph.rs` | `Rules`; the two uses of the lookup; the counts |
| `crates/montjoie-deps/src/exports.rs` | What each module's top level binds; `exports(module, name)` |
| `crates/montjoie-deps/src/testing.rs` | `FakeIndex::refer_text` |
| `crates/montjoie-cli/src/deps.rs`, `render.rs`, `show.rs` | The count `recovered`, shown |
| `crates/montjoie-cli/tests/deps_corpus.rs` | The probe package with the real indexer; the measurement harness |

---

### Task 1: The blind facts (run by the controller, not an implementer)

Design section 8. Nothing of Tasks 2 to 5 may exist when the writer reads.

- [ ] **Step 1:** Dispatch a writer for httpx (`target/corpora/httpx` at `26d48e0634e6ee9cdc0533996db289ce4b430177`) with part 3's rules for a fact and the kinds of design section 8 (at least 30 `through a re-export or alias`, of which at least ten `httpx.X`, five imported from the package by name, five through `httpx/_transports`, five that are not classes; at least five of each of the other five kinds). The writer reads source only, and nothing under this repository but that directory. Output: `httpx-reexport-facts.toml` in the facts directory the controller holds.
- [ ] **Step 2:** Dispatch a checker: every address exists (`montjoie defs`); every fact whose `from` and `to` are both those of a fact of `crates/montjoie-cli/tests/corpus-expected/httpx-dependency-facts.toml` is counted. The writer is told only how many to replace, and replaces them; repeat until none.
- [ ] **Step 3:** `shasum -a 256` the file into `crates/montjoie-cli/tests/corpus-expected/reexport-facts.sha256` (file name only), commit it (`test: hash of the blind re-export facts`), tag the commit `base-star` locally.

---

### Task 2: Import statements, the `star` key, and the graph's rules as one value

No behaviour changes in this task: it adds what Task 3 reads, and regroups the graph's parameters.

**Files:**
- Modify: `crates/montjoie-lang/src/parsed.rs`, `lib.rs`; `languages/python/deps.toml`; `crates/montjoie-deps/src/config.rs`, `graph.rs`, `tree.rs`, `lib.rs`
- Modify: every caller of `graph` in tests (`crates/montjoie-deps/tests/common/mod.rs`, `crates/montjoie-cli/tests/deps_corpus.rs`)
- Test: `crates/montjoie-lang/tests/names_python.rs`, `crates/montjoie-deps/tests/runner.rs`

**Interfaces (produces):**

```rust
// montjoie-lang
/// One node of a file whose kind is in `binds`.
pub struct ImportStatement {
    pub range: Range<usize>,          // bytes of the node
    /// The definition whose own nodes hold it (0 for the module's top level, wherever
    /// it sits there; a function's index for an import inside the function).
    pub owner: usize,
    /// It holds a node of a kind in `star`.
    pub star: bool,
    /// Its identifier leaves, in source order.
    pub names: Vec<Range<usize>>,
}
impl ParsedFile<'_> {
    /// Every node of the file of a kind in `binds`, in source order. A node inside
    /// another such node is not listed.
    pub fn import_statements(&self, binds: &[String], star: &[String]) -> Result<Vec<ImportStatement>, OverBudget>;
}

// montjoie-deps: config.rs
pub struct DepsConfig { /* ... */ pub star: Vec<String>, }   // required in the data file, like `binds`

// montjoie-deps: graph.rs
/// What the language's data says the graph needs.
#[derive(Clone, Copy)]
pub struct Rules<'a> {
    pub binds: &'a [String],
    pub alias: &'a [String],
    pub star: &'a [String],
    /// What separates the parts of a module's name (`ModuleRule::separator`).
    pub separator: &'a str,
    pub implied_members: &'a [String],
}
pub fn graph(files: &[TreeFile], positions: &Positions, rules: Rules) -> Result<Graph, OverBudget>;
impl DepsConfig { pub fn rules(&self) -> Rules<'_>; }
```

- [ ] **Step 1: Write the failing tests.**
  - `names_python.rs`: `import_statements_lists_each_import_once`: for a file holding `import os`, `from a import f as g, h`, `from b import *`, a function with a local `import json`, and a top-level `try:` with `from c import k` inside, `import_statements(binds, ["wildcard_import"])` gives five statements in source order; `star` is true for the third only; `names` by text are `[os]`, `[a, f, g, h]`, `[b]`, `[json]`, `[c, k]`; `owner` is 0 for all but the fourth, whose owner is the function. With `binds` empty the list is empty.
  - `runner.rs`: `config_parses_pythons_file` also checks `star == ["wildcard_import"]`; removing the key is refused at parse.
- [ ] **Step 2: Run them.** Expected: do not compile.
- [ ] **Step 3: Implement.** `graph`'s behaviour is unchanged: it reads the same three lists from `rules` and ignores `star` and `separator` for now. `tree.rs` passes `config.rules()`.
- [ ] **Step 4: Run** the checks. Every existing test passes with only its call of `graph` changed.
- [ ] **Step 5: Commit** (`refactor(deps): the graph's rules as one value; a file's import statements; the star key`).

---

### Task 3: The lookup and its two uses

**Files:**
- Create: `crates/montjoie-deps/src/exports.rs`
- Modify: `crates/montjoie-deps/src/graph.rs`, `lib.rs`, `testing.rs`
- Test: `crates/montjoie-deps/tests/exports.rs`, additions to `tests/graph.rs` and `tests/through.rs`

**Interfaces:**
- Consumes: `ImportStatement`, `Rules` (Task 2); `Targets::trusted`, `name_at`, `AliasPairs` in `graph.rs`.
- Produces:

```rust
// graph.rs
pub struct DefNames {
    /* existing fields */
    /// Names the engine resolved by the module lookup (design 6.2): not unresolved,
    /// not distrusted.
    pub recovered: u32,
    /// Of those, bare names the index said were a module.
    pub recovered_bare: u32,
}
pub struct Graph {
    /* existing fields */
    pub recovered: u32,
    pub recovered_bare: u32,
    /// For each definition, the definitions it uses only through recovered names:
    /// sorted, a subset of `uses`.
    pub recovered_uses: Vec<Vec<DefId>>,
}

// testing.rs
impl FakeIndex {
    /// The `nth` (1-based) place where `text` occurs in the file's source, whatever
    /// its nodes (`._a`, `explicit as shown`), refers to `to_address`.
    pub fn refer_text(self, path: &str, text: &str, nth: usize, to_address: &str) -> Self;
}
```

`exports.rs` is private to the crate. What it builds, once per tree, for each file given to `graph`: the bindings of the module's top level in source order, each one of

- a definition that is a direct member of the module: its own name without ordinal and its id;
- an import statement that is not a star import and whose `owner` is 0: for each of its names, the text and what the index says there. "What the index says" is the name of `positions` at exactly the leaf's range, else the one with the smallest range that contains the leaf and lies inside the statement (the alias clause). It is kept when it is definitions that `Targets::trusted` accepts for that text under the file's aliases, modules included; otherwise it is recorded as "bound, answer unknown";
- a star import whose `owner` is 0: the one module that the names of `positions` inside the statement's range refer to (a place `0..0` of a file among those given); none if there is not exactly one.

`exports(m, text)` (design 6.1), from the last binding to the first: all definitions of that name if the binding is a definition (every definition of the file with that own name, direct members of the module); the recorded answer, or empty, at an import that binds the text (the walk ends there in both cases); the answer of the star-imported module if it is not empty. A module being looked up is skipped inside its own lookup. Answers are memoised per (module, text). The walk over a chain must not recurse once per module on the call stack without bound: use an explicit stack, or bound the depth and treat deeper as empty (say which in the doc comment; a chain of 1,000 must work).

The two uses (design 6.2), in `classify`, which sees a definition's names in source order (written and hidden together):

- **After a module.** The previous name of the same definition ended exactly `separator` before this one starts (the bytes between are the separator and nothing else), its `Use` is `Defs` of exactly one definition and that one is a module, and this name is `Unresolved` (nothing at it, or turned away). If `exports(module, text)` is not empty: `Use::Defs` of the answer in address order, a container followed by its implied members as `of_places` does; `recovered += 1`; if it had been turned away, `distrusted` is not counted for it.
- **A bare name said to be a module.** This name's `Use` is `Defs` of exactly one definition, a module; no name ends exactly `separator` before it; its text is not the text of any name of a non-star import statement of its file (any owner); and its file has no direct member of the module with that own name. Then for each star import of its file whose `owner` is 0, the last first: if `exports(that module, text)` holds a definition that is not a module, the name is `Use::Defs` of the non-module definitions of that answer (with implied members), `recovered += 1` and `recovered_bare += 1`, and the search stops.

`names`, `unresolved`, `distrusted` keep their meaning: a recovered name counts in `names` and in neither of the other two.

- [ ] **Step 1: Write the failing tests.**
  - `tests/exports.rs` (through `graph`, with a user file that writes `pkg.T` so the lookup is what answers; each asserts the `Use` of the name and `recovered`): `a_definition_of_the_module`; `a_name_imported_by_name` (`from ._c import explicit` in `pkg/__init__.py`, index answer at the import); `an_alias` (`from ._c import explicit as shown`; the index's answer is on the clause `explicit as shown`, given with `refer_text`; `pkg.shown` is `explicit`); `a_star_import` (`from ._a import *`, the module given with `refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")`); `a_chain_of_two_star_imports`; `of_two_star_imports_the_later_wins`; `a_definition_after_a_star_import_wins`, `a_star_import_after_a_definition_wins_if_it_has_the_name`; `an_import_that_binds_the_name_ends_the_walk` (a later `from x import T` whose answer the engine does not trust, an earlier star import that has `T`: the name stays unresolved); `a_cycle_of_star_imports_ends` (both directions, and a module that star-imports itself: same answers from either start); `a_name_the_module_does_not_export`; `a_name_defined_twice_is_both`; `a_class_brings_its_implied_members`; `a_module_exported_by_name` (`from . import sub` then `pkg.sub.eta`: `sub` is the module, `eta` is found in it); `a_chain_of_a_thousand` (generated sources; completes); `a_star_imported_module_not_among_the_files` (the chain stops; unresolved).
  - `tests/graph.rs`: `the_probe_rows` (one test per row of the design's section 2 table as the index gives it: `pkg.beta` said to be `alpha` is `beta`, `recovered == 1`, `distrusted == 0`; `pkg.alpha` said to be `alpha` is untouched, `recovered == 0`; `beta()` after `from pkg import *` said to be the module `pkg` is `beta`, `recovered_bare == 1`, and the definition has no edge to the module; `beta()` and `epsilon()` after two star imports, each said to be its own module); `a_trusted_answer_is_untouched`; `a_module_is_not_rewritten` (`import a` then `a.f()` where `a.py` defines a function `a`: the first name stays the module); `a_bare_name_bound_by_an_import_is_not_rewritten`; `a_bare_name_the_file_defines_is_not_rewritten`; `a_name_after_a_module_with_nothing_at_it_is_looked_up`; `not_directly_after_the_separator` (`pkg . beta` and a line break between: unchanged); `a_hidden_name_is_looked_up` (`f'{pkg.beta()=}'`); `recovered_uses_are_those_no_other_name_gives` (a definition that reaches `beta` both through a recovered name and through `from pkg import beta`: `beta` is in `uses` and not in `recovered_uses`); `the_graph_is_the_same_in_any_file_order` still holds with the new fields.
  - `tests/through.rs`: `a_recovered_name_carries_a_change` (`g` writes `pkg.beta()`, the index says `alpha`; `beta` is edited: `g` is listed under `beta`).
- [ ] **Step 2: Run them.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the checks.
- [ ] **Step 5: Commit** (`feat(deps): a name the index gets wrong after a module is looked up in the module`).

---

### Task 4: The count, shown

**Files:**
- Modify: `crates/montjoie-cli/src/deps.rs`, `render.rs`, `show.rs`; `docs/json.md`, `README.md` (if it shows the line); `docs/design/2026-11-17-engine-m1-part3-dependency-half.md` (8.3: one sentence pointing at the new design)
- Test: `crates/montjoie-cli/tests/deps.rs`

- JSON: `"recovered": n` after `"distrusted"` in a language's entry (`diff`, `index --deps`, `show`'s `dependency_half`), `null` when the half is not `ok`; in `show`, `"recovered"` after `"distrusted"` for the definition.
- Human, the `Dependencies:` line when `recovered` is greater than 0 gains, after what it says today and before the final full stop: `; <recovered> resolved by the engine where the index was wrong`. Exactly, with `distrusted` 0: `Dependencies: python by scip-python 0.6.8, isolated; 4,998 of 24,750 names not resolved; 712 resolved by the engine where the index was wrong.` With `distrusted` greater than 0 the existing clause about names pointed at a definition of another name stays where it is and this one follows it.
- `show`'s names line gains `, 1 resolved by the engine` inside its parenthesis or after its count, in the style of the existing `(1 by another name)`.

- [ ] **Step 1: Write the failing tests:** one history whose fake index points `pkg.beta` at `alpha` with `pkg/__init__.py` star-importing `_a` (the module occurrence given with `refer_text`): `diff --json` has `"recovered": 1`, `"distrusted": 0` and `g` has the edge (shown by `show --deps --json`: `uses` holds `pkg/_a.py:beta`, `"recovered": 1`); the human line ends as above; with `recovered` 0 every line is what it is today (an existing test, unchanged).
- [ ] **Step 2: Run.** Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the checks.
- [ ] **Step 5: Document** in `docs/json.md`; in the part 3 design's 8.3, after the paragraph "A reference by another name is not trusted", add: "A name turned away, or left empty, that follows a module is then looked up in that module by the engine: `docs/design/2026-11-17-star-reexports.md`."
- [ ] **Step 6: Commit** (`feat(cli): names the engine resolved itself are counted and shown`).

---

### Task 5: The real indexer, and the measurement harness

**Files:**
- Modify: `crates/montjoie-cli/tests/deps_corpus.rs`, `crates/montjoie-cli/tests/corpus-expected/httpx-through-dependency.txt` (blessed again)

Every test here is `#[ignore]` and follows the file's rules for the indexer, `MONTJOIE_REQUIRE_TOOLS` and `target/`.

- [ ] **Step 1: Write the tests.**
  - `the_probe_package_resolves_every_row`: a repository made from the files of `spikes/2026-11-star-reexports/` (read at test time from that directory), indexed with the real indexer. For `tests/test_attr.py:t`: `uses` holds `pkg/_a.py:alpha`, `beta`, `Gamma`, `Gamma.run`, `pkg/_b.py:delta`, `epsilon`, `pkg/sub/deep.py:zeta`, `eta`, `pkg/_c.py:explicit`. For `tests/test_star.py:t`: `beta`, `epsilon`, `eta`, and not the module `pkg/__init__.py`. For `tests/test_two_stars.py:t`: `alpha`, `beta`, `delta`, `epsilon`. For `tests/test_from.py:t`: the five names, with `recovered` 0 for that definition. `pkg/_d.py:own`: `pkg/_a.py:beta` and `pkg/_c.py:explicit`.
  - `httpx_indexes_and_has_edges` also prints `recovered` and `recovered_bare`.
  - `reexport_facts_hold`: as `dependency_facts_hold`, for `httpx-reexport-facts.toml` (from `MONTJOIE_DEPS_FACTS_DIR`, else `corpus-expected/`, else it prints that it has no facts and returns), checked against `reexport-facts.sha256`. It prints each fact `found` or `MISSING`, and for a found one whether its edge is in `recovered_uses` (`by the engine`); the share found; how many found are by the engine; how many would be found without the lookup (found and not by the engine); `bar 0.90: MET` or `NOT MET`. A constant `PINNED_REEXPORT_MISSING`, empty until Task 6, is compared when the file is read from `corpus-expected/`.
  - `list_lookup_edge_sample`: writes under `MONTJOIE_EDGES_OUT` (default `target/deps-corpus/edges`) `httpx-lookup-edges.tsv` (every pair of `recovered_uses`, `from<TAB>to`, sorted) and `httpx-lookup-edge-sample.tsv`: the 100 with the smallest `blake3("montjoie-edge-sample-2\0" + from + "\0" + to)`.
  - `second_project_report` also prints `recovered`, `recovered_bare` and the number of lookup-only edges, and writes `second-lookup-edges.tsv` and a sample of up to 100 by the same rule.
- [ ] **Step 2: Run** the file with the real indexer (release; `dependency_facts_hold` runs from its committed copy; skip `reexport_facts_hold` and `second_project_report`). `dependency_facts_hold` is expected to fail: the six facts pinned as missed in part 3 are names re-exported through a star import. Update `PINNED_MISSING` to what is missed now, and say in the report which of the six are found and which is not (`Cookies.set`, the builtin-named method, is expected to stay). Bless the release diff again. Put in the report, beside the old numbers (616 listed, 39 causes, 125 with no cause of which 124 with a name resolved differently; at the pinned commit 3,923 edges, 24,750 names, 5,710 unresolved, 712 distrusted): the new ones, with `recovered`, `recovered_bare` and the number of lookup-only edges.
- [ ] **Step 3: Commit** (`test: the probe package and httpx with the lookup; the re-export measurement harness`).

---

### Task 6: Freeze, one measurement, the outcome (run by the controller)

After the final whole-branch review and its fix wave.

- [ ] **Step 1:** Run the engine once from the default store on a working tree (the two corpus tests that do so pass; one manual `diff` on the httpx clone from its own `.git`). Tag the commit `frozen-star` locally.
- [ ] **Step 2: Found.** Run `reexport_facts_hold` with `MONTJOIE_DEPS_FACTS_DIR` set. Keep the log under `target/`.
- [ ] **Step 3: Wrong.** Run `list_lookup_edge_sample` and `second_project_report`. Dispatch a judge per project with the sample and the source and nothing else; httpx's labels go to `docs/measurements/2026-11-17-star-reexports/httpx-lookup-edge-labels.tsv`, the second project's stay under `target/`.
- [ ] **Step 4:** Commit httpx's fact file to `corpus-expected/`, set `PINNED_REEXPORT_MISSING`, run the test once more from the committed copy.
- [ ] **Step 5: Write** `docs/plans/2026-11-17-star-reexports-outcome.md` (both bars with every miss and every wrong edge; how many found facts are by the engine and how many would be found without the lookup; the counts and the release diff before and after for httpx; the second project's counts; what the final review found and left; what is left for the owner), the MEASURED paragraph in the design's section 8, and the decision in `docs/decisions.md`.
- [ ] **Step 6:** Commit, merge into `main` locally, run the workspace tests on `main`, push `main`, delete the merged branch.
