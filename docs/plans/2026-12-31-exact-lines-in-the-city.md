# Exact lines in the city. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** With `--deps`, the city's description carries every settled use between two
definitions with its kind, the sums of those between files and between areas, the
definition each reached definition was reached through, and what could not be followed;
the page draws them plainly; and no other answer of the engine moves.

**Architecture:** The kind of a name is read from the syntax when the table of names is
derived, and kept in the table with what an import line names. One pure function turns
a table into lines. The city asks for the table of the later commit (HEAD's at the
working folder), the command-line crate turns its lines into addresses, and the city
crate numbers them against the things it draws and adds them up. The two walks that
find what a change reaches keep the definition they came from.

**Tech stack:** Rust 1.98.1 (pinned), cargo, tree-sitter queries as data, plain
JavaScript in the page, `node` for the page's tests. No new crate from crates.io.

**Spec:** `docs/design/2026-12-31-exact-lines-in-the-city.md`.

## What is there today

At `exact-lines` `2f48ad2`, the merge of `main` `3b1dc21`: part 4, stage A, of the
monorepo work is in it. Every task's Files and Interfaces were read against this code
on 1 January 2027 and corrected: see "Corrected against the merged code" at the end.

- **The table of names.** `Places` (`crates/leyline-deps/src/domain/places.rs`) holds
  every name of a tree as a `PlacedName`: the definition it is written in (`def`), its
  `start`, and `what` it was settled to (`Settled`). It is derived by `places(files,
  graph, rules, not_covered, unread)` from parsed files and the `Graph`, encoded, and
  kept in the dependency file under `PLACES_VERSION` (1). A kept table is read back
  with no file parsed. `users`, `uses`, `reach` and the walk at the working folder read
  it.
- **Imports.** A name inside a node that binds is `Use::Binds` in the graph and
  `Settled::Binds` in the table. The graph returns before it looks the name up
  (`DefClassifier::name_use`, `graph.rs`), so what the index says there is never kept.
  The command-line crate also writes `Settled::Binds` over the names of a definition
  the folder removed (`leave_out_removed`, `domain/questions/worktree.rs`).
- **Implied members.** A name that names a class is settled to the class and to its
  implied members in one `Settled::Defs`. A member is implied by a name when
  `places.defs[member].implied` and its container is among that name's definitions:
  the rule `uses` applies in `lists.rs`.
- **Kinds.** There are none. `deps.toml` has a `bases` query, which only `rename` runs
  (`bases_of` and `Base`, `crates/leyline-cli/src/domain/rename/family.rs`);
  `check_queries` compiles it, and `exports`, when a language is first parsed, and
  checks no capture of either. Nothing
  says what a call calls. A parsed file gives ranges for a query through
  `ParsedFile::captures(query, captures)`.
- **`deps.toml` is part of the key of a stored index.** One byte changed there runs the
  indexer again on every tree.
- **The reach of a change** comes from two walks. Between two commits,
  `through_dependency` (`through.rs`) runs `causes_of` from each affected definition
  forward along `Graph::uses`; it holds a `Graph` and no table. At the working folder,
  `walk_back` (`back.rs`) goes outward from each cause over HEAD's table; the
  definition it came from is in scope and dropped. Neither keeps a chain.
- **The city** (`crates/leyline-city`) is given an `Input` with addresses and writes a
  `Description`. Things have no number in it: the page numbers them itself, blocks then
  buildings, in the order written. `reach` lists, for each cause, `definitions`,
  `direct` and `direct_elsewhere`. The page reads the description from inside its own
  file, ignores a description whose `version` is not 1, and draws lines only for moves
  (`drawJoin`). Its levels are `blocks` (from 0), `buildings` (from 3), `file names`
  (from 8) and `definition names` (from 16).
- **The suite** on the development machine, at the base `2f48ad2`: 2,787 passed, 0
  failed, 74 ignored. That is the count a task's report is held to.

## Global constraints

- **No other answer moves.** Every byte of `defs`, `show`, `index`, `lineage`, `diff`,
  `dupes`, `changed`, `changes`, `origin`, `copies`, `users`, `uses`, `reach`, `rename`
  and `doctor` is today's, with and without the dependency half. No `meaning` moves.
  `Use`, `DefNames::written`, `DefNames::hidden`, `Graph::uses`, `Graph::used_by` and
  `Settled` keep their values for every tree.
- **`city` moves only by what this plan adds.** Every key the description has today
  keeps its name, its place and its value. `version` stays 1. Without `--deps` the
  only difference is `"lines": null` after `reach`.
- **A line is a settled use.** No line, sum or step is written that no name of the
  table stands behind. The page adds no two numbers and works out no line, sum or
  chain: it draws rows it was given.
- **Every sum equals the sum of the rows under it,** column by column, and `uses` is
  `call + inherits + other`. `import` and `implied` are in no `uses`.
- **Two runs on the same input give the same bytes.** Rows are sorted as each task
  says. A tie between two definitions goes to the smaller address, by bytes.
- **No indexer runs because of this plan.** `languages/python/deps.toml` is not edited,
  not by one byte. A table kept before this plan is derived again from the stored
  index.
- **No node kind and no language name in a source file of the engine.** What a call
  calls and what a base names are queries in the language's data. A language with no
  such data still gets `import` and `other`. The one file under `crates/*/src` that
  may name a language is `crates/leyline-lang/src/domain/registry.rs`; no comment
  elsewhere names one either.
- **The layers.** `domain` uses nothing else of its crate and reaches no file, process,
  environment, network, clock or terminal; `ports` uses `domain`; `usecases` uses
  `domain` and `ports`; `adapters` uses anything but `cli`. An inner layer of one crate
  names another crate by a layer's path (`sorcerer_leyline_deps::domain::…`), never by
  a name its root exports.
- A `mod.rs` holds only `mod` and `use` lines. No function is longer than 100 lines.
  Platform code only in the platform crate.
- **Existing tests.** A test that exists is changed only where a struct this plan
  extends is written out in full and needs the new field, or where a function this
  plan gives a new argument is called. Its assertions stay. Each such change is named
  in the task's report. Two tasks name an expectation that must gain what this plan
  adds, and that is the whole of the change there: Task 4 (the expected `Back` and
  `Affected` values gain `through`) and Task 5 (two lists of keys gain `lines`).
- The gates hold at every commit: `cargo fmt --all --check`;
  `cargo clippy --offline --workspace --all-targets -- -D warnings`;
  `scripts/check-language-neutral.sh`; `scripts/check-mod-rs.sh`;
  `scripts/check-platform.sh`; `scripts/check-layers.sh`;
  `scripts/check-layers-test.sh`;
  `LEYLINE_REQUIRE_TOOLS=1 cargo test --offline --workspace --no-fail-fast`.
- **A run counts only if it compiled the change.** Before a run whose count goes in a
  report:
  `cargo clean --offline -p sorcerer-leyline -p sorcerer-leyline-city -p sorcerer-leyline-history -p sorcerer-leyline-deps -p sorcerer-leyline-store -p sorcerer-leyline-lang -p sorcerer-leyline-dupes -p sorcerer-leyline-testkit -p sorcerer-leyline-platform -p sorcerer-leyline-record`,
  and the run's output shows `Compiling sorcerer-leyline`.
- Cargo runs with `CARGO_TARGET_DIR=<the main checkout>/target`, never into the
  worktree's own `target/`, and with
  `LEYLINE_GRAMMARS=<the main checkout>/target/test-grammars`, an absolute path, on
  every cargo run and every run of the program. The value in `.cargo/config.toml` is
  relative to the worktree, where that folder is not. `LEYLINE_GRAMMARS` is never
  unset or empty: a run without it would fetch from the network.
- A builder runs no installer, no `npm`, no `npx`, never `leyline setup`, nothing on the
  network, and never the real indexer. A builder never pushes and never uses
  `git stash`, `git reset`, `git clean`, `git rebase`, `git revert`, `git restore` or a
  checkout of another branch or file.
- Every commit ends with the owner's `Signed-off-by` line, then the co-author line, both
  written by hand.
- No personal name and no home path in any committed file.

## Review focus

What the design implies and a task's own tests could miss, most likely first. Each has
its test in the task named.

1. **A store warmed before this plan.** Its kept tables have no kinds. Asking for one
   derives it again and runs no indexer (Task 1).
2. **One address drawn twice,** a present thing and an outline. A line ends at the
   present one, and no row names an outline (Task 5).
3. **A definition in two parts,** such as a property and its setter. No line joins the
   parts, and each part is its own thing with its own rows (Task 3).
4. **A file the indexer was not shown, or a language with no indexer.** It has no
   rows, its block says `not_known`, and nothing in it is counted as following
   nothing (Tasks 3 and 6).
5. **Definitions that use each other in a ring,** under a cause. Every one has a
   definition before it and following them ends at the cause (Task 4).

## For the one who runs the build

- The branch is `exact-lines`, in the worktree `target/wt-lines` of the main checkout.
  It may not be pushed without the owner's word.
- **Part 4, stage A, is on `main`** since 1 January 2027, and `exact-lines` took
  `main` in by the merge `2f48ad2`. Cargo is not run here while another build is
  running cargo in the shared target folder.
- **The tasks were read against the merged code** on 1 January 2027, and what had
  moved is corrected in them: see "Corrected against the merged code" at the end.
- **Before Task 1,** from a release program built at the branch's base:
  `scripts/record-answers.sh PROGRAM <the main checkout>/target/corpora
  <the main checkout>/target/recordings/lines-ref --with-indexer`, with the pinned
  indexer on `PATH`. Then, on a quiet machine with the load read before and after,
  three times each: `city A B --deps --json` between two tags of httpx and of Django,
  for the time and the bytes; and a refresh of the live city on Django after a save,
  with `--deps`, since without it there are no lines to cost anything.
- **After Task 6, a checkpoint.** With a release program of that commit: the same
  timings and bytes. If Django's description is more than twice its size before, or
  `city --deps` or the refresh is more than a tenth slower on a repeat, the build stops
  and the figures go to the owner. The design's second file is not built by this plan.
  The refresh is timed again after Task 7, where the folder first has lines, and held
  to the same tenth.
- **After Task 10:** the recording again into a new folder; `diff -r` against
  `lines-ref` leaving out the `city` answers and `pages/` prints nothing; the `city`
  answers without `--deps` differ only by `"lines": null`. Then the timings a third
  time, a release build of the workspace, all targets, read for warnings, and the
  corpus tests of Task 9 with the real indexer.
- The outcome goes in `docs/plans/2026-12-31-exact-lines-in-the-city-outcome.md`.

## The small trees

Three trees the tasks use. `FakeIndex` refers each name to the address beside it.

**Kinds.** `a.py`:

```python
class Base:
    def __init__(self):
        pass

def f():
    return 1
```

`b.py`:

```python
from a import Base, f

class Sub(Base):
    def run(self):
        f()
        return f

def make():
    g()
    return Base()
```

| name in `b.py` | referred to | kind |
|---|---|---|
| `a` in line 1 | the module `a.py` | `import` |
| `Base` in line 1 | `a.py:Base` | `import` |
| `f` in line 1 | `a.py:f` | `import` |
| `Base` in `Sub(Base)` | `a.py:Base` | `inherits` |
| `f` in `f()` | `a.py:f` | `call` |
| `f` in `return f` | `a.py:f` | `other` |
| `g` in `g()` | nothing | `call`, not followed |
| `Base` in `Base()` | `a.py:Base` | `call` |

The fixture says so name by name: `a` in line 1 by `.module(At("b.py", "a", 1), "a")`,
each `Base` and each `f` of `b.py` by `.refer(At("b.py", NAME, n), ADDRESS)` in source
order, `g` by nothing. The two `self` are locals, `.local(At("a.py", "self", 1), 1)` and
`.local(At("b.py", "self", 1), 1)`: unmarked, each would be a name not followed.

**Areas.** The same two files as `pkg/a.py` and `app/b.py`, with line 1 of the second
`from pkg.a import Base, f`.

**Chains.** `c.py`, in two commits that differ only in what `c` returns:

```python
def c():
    return 1

def m1():
    return c()

def m2():
    return c()

def top():
    return m1() + m2()

def p():
    return q()

def q():
    return p() + c()
```

Under the cause `c.py:c`: `m1`, `m2` and `q` are reached through `c.py:c`; `top`
through `c.py:m1`, the smaller address of two; `p` through `c.py:q`.

---

### Task 1: The kind of a name

**Files:**
- Create: `languages/python/calls.scm`, `crates/leyline-deps/src/domain/bases.rs`,
  `crates/leyline-deps/src/domain/kinds.rs`, `crates/leyline-deps/tests/kinds.rs`
- Modify: `crates/leyline-lang/src/domain/registry.rs` (a field
  `calls: Option<&'static str>` on `Language`, `Entry` and `Files`, set by `build`,
  `None` in `for_test`, copied by `with_likeness_toml`; the one entry that has the file
  names it by `include_str!`, every other entry `None`),
  `crates/leyline-lang/src/domain/ready.rs` (the capture check below),
  `crates/leyline-deps/src/domain/{graph.rs,places.rs,config.rs,mod.rs}`,
  `crates/leyline-deps/src/lib.rs`,
  `crates/leyline-deps/src/usecases/deps_of_tree/places.rs`,
  `crates/leyline-deps/tests/common/{python_data.rs,trees.rs}`,
  `crates/leyline-deps/tests/{deps_queries.rs,tree.rs}`,
  `crates/leyline-cli/src/domain/rename/{family.rs,edits.rs}`,
  `crates/leyline-cli/src/domain/questions/lists.rs` (its unit test writes a
  `PlacedName` in full)

**Interfaces:**
- Produces:
  - `languages/python/calls.scm`, a query whose capture `callee` is the name a call
    calls:

    ```
    (call function: (identifier) @callee)
    (call function: (attribute attribute: (identifier) @callee))
    ```

    It reaches the engine as `deps.toml` does: built in from the registry as an
    optional text on the language, `Language::calls_scm() -> Option<&'static str>`.
    It is no part of `Language::data_fingerprint`, so no hash and no identity moves.
    It is checked for the language's grammar where `exports` and `bases` are:
    `check_queries` also compiles `calls_scm()` when the language has one, and panics
    with `languages/<name>/calls.scm: …` when it does not compile or has no capture
    `callee`. Nothing checks a capture today and the deps crate has no tree-sitter of
    its own, so the capture is checked through a new method of `Ready`
    (`crates/leyline-lang/src/domain/ready.rs`) that compiles a query and says which
    captures it has; `exports` and `bases` keep today's check. `check_queries_of`
    takes the calls text as a new argument, and its unit test in `config.rs` passes
    it. `tests/deps_queries.rs` counts the new query.
  - `domain::bases::{Base, bases_of}`, moved as they are from the command-line crate's
    `rename/family.rs`, made `pub` with `pub` fields; `rename` uses them from here by
    the layer's path. They have no tests of their own: the tests of `rename` cover
    them.
  - `pub enum Kind { Import, Call, Inherits, Other }` in `domain/kinds.rs`, ordered as
    written.
  - `Rules` gains `pub calls: Option<&'a str>` and `pub bases: Option<&'a str>`.
    `DepsConfig::rules()` sets `bases` from the parsed `deps.toml` and `calls: None`;
    the one place a table is derived (`places_at`,
    `usecases/deps_of_tree/places.rs`) passes
    `Rules { calls: language.calls_scm(), ..keyed.config.rules() }`; `build` in
    `graph.rs`, which takes `Rules` apart field by field, names the two and uses
    neither; the tests' `rules()` sets both from the language's data.
  - `pub fn kinds_of(file: &ParsedFile, calls: Option<&str>, bases: Option<&str>)
    -> Result<BTreeMap<usize, Kind>, OverBudget>`: by the first byte of a name, `Call`
    for each `callee`, `Inherits` for the `name` of each base `bases_of` gives; a byte
    in both is `Call`. Other names are absent.
  - `PlacedName` gains `pub kind: Kind`: `Import` when `what` is `Settled::Binds`,
    else what `kinds_of` says at `start`, else `Other`.
  - `PLACES_VERSION` is 2. What a kept table is derived from (`places_derived`,
    `usecases/deps_of_tree/places.rs`) also holds the bytes of the calls query (none:
    one zero byte). The key of a stored index holds neither, so no indexer runs.
  - Two private enums named `Kind` exist in the deps crate (`domain/lists.rs`,
    `domain/entry.rs`): the new one is not imported into those files under that name.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-deps/tests/kinds.rs`, on
  the tree "Kinds" with `places_all`:

  ```rust
  #[test] fn each_name_of_the_small_tree_has_its_kind()
  // the eight rows of the table above, by name_index(&p, tree, "b.py", text, n)
  #[test] fn a_base_that_is_a_call_is_a_call()
  // class A(make()): the name `make` is Kind::Call and no name of A is Inherits
  #[test] fn a_subscripted_base_names_what_it_subscripts()
  // class A(Generic[T]): `Generic` is Inherits, `T` is Other
  #[test] fn a_language_with_no_queries_gives_import_and_other()
  // Rules { calls: None, bases: None, ..rules() }: every kind is Import or Other.
  // `places_all` takes no rules: a helper `places_with(tree, fake, rules)` beside it
  // in tests/common/trees.rs
  #[test] fn a_table_is_the_same_after_encode_and_decode()
  // Places::decode(&p.encode()) == p, kinds included
  ```

- [ ] **Step 2: Run them.** `cargo test --offline -p sorcerer-leyline-deps --test kinds`
  fails to compile: no `Kind`.
- [ ] **Step 3: Move `Base` and `bases_of`,** with their tests, and point `rename` at
  them. The suite passes as before.
- [ ] **Step 4: Add the data file, `Kind`, `kinds_of`, the two fields of `Rules`, the
  field of `PlacedName`,** its place in `encode` and `decode`, and the version. In
  `places`, `kinds_of` runs once a file, not once a name.
- [ ] **Step 5: Write the test of the warmed store** in
  `crates/leyline-deps/tests/tree.rs`:

  ```rust
  #[test] fn a_table_kept_under_an_older_version_is_derived_again_without_the_indexer()
  // with the file's own tools (`Watched`, `places_in`, `s.runs()`): derive once and
  // take the (key, derived) the store was given; put_places under them the same table
  // encoded with first byte 1; places_in(.., run: false, ..) gives Kept::Derived,
  // every PlacedName has a kind, and s.runs() is still 1.
  // A row kept before this plan is not even found, since what it is kept under
  // holds PLACES_VERSION: say so in the test's comment. The index is found.
  ```

- [ ] **Step 6: Run** the gates. All pass; the count is 2,787 plus the new tests.
- [ ] **Step 7: Commit.** `Leyline: a name of the table says what kind of use it is`

### Task 2: What an import line names

**Files:**
- Modify: `crates/leyline-deps/src/domain/{graph.rs,places.rs}`,
  `crates/leyline-cli/src/domain/questions/{worktree.rs,lists.rs}` (the second for its
  unit test, which writes a `PlacedName` in full)
- Test: `crates/leyline-deps/tests/kinds.rs`, `crates/leyline-deps/tests/graph.rs`

**Interfaces:**
- Consumes: `Kind`, `PlacedName::kind` (Task 1).
- Produces:
  - `DefNames` gains `pub bound: Vec<(Range<usize>, Vec<DefId>)>`: each name inside a
    node that binds, by start, with what it names.
  - `PlacedName` gains `pub bound: Vec<DefId>`: sorted, each once; empty unless `what`
    is `Settled::Binds`.
  - `PLACES_VERSION` is 3.
- What a bound name names, from what the index says at it:
  - a symbol defined in the tree: the definitions a name outside an import line would
    be settled to, **without** implied members;
  - a module's symbol: the module of the file the graph resolves it to, when that file
    is in the tree; else nothing;
  - anything else, or nothing said: nothing.
  - The second name of an import alias (`g` in `f as g`) names nothing.
  - In a file the indexer was not shown, nothing.
- `Use`, `written`, `hidden`, `names`, `unresolved`, `Graph::uses` and every `meaning`
  are untouched: the lookup happens beside `Use::Binds`, not in place of it.
- `leave_out_removed` also empties `bound` on the names it rewrites, and sets their
  `kind` to `Import`, so that `Import` and `Settled::Binds` go together everywhere.
- The lookup of a bound name does not pass through the branch of `name_use` that
  records a module's symbol (`module_symbols`, `decided`): those feed
  `Settled::Outside` and `module_references`, and must not move. The file an import
  line means at a name is what `module_references` already works out for names inside
  import lines: that is the logic to use.
- In a file the indexer was not shown, `name_table` keeps `Binds` as it is: `bound`
  is empty there.

- [ ] **Step 1: Write the failing tests:**

  ```rust
  #[test] fn an_imported_name_is_bound_to_its_definition()
  // b.py line 1: `Base` -> [a.py:Base] only (no __init__), `f` -> [a.py:f]
  #[test] fn an_imported_module_is_bound_to_its_file()
  // `a` -> [the module a.py]
  #[test] fn the_second_name_of_an_alias_is_bound_to_nothing()
  // from a import f as g: `f` -> [a.py:f], `g` -> []
  #[test] fn a_star_import_binds_only_its_module()
  // from a import *: one bound name, `a`
  #[test] fn binding_changes_no_use_and_no_meaning()
  // Graph::uses, used_by and each DefNames::written of the tree "Kinds" equal those
  // built before this task (written out in the test)
  ```

- [ ] **Step 2: Run them:** they fail on the missing field.
- [ ] **Step 3: Implement** `DefNames::bound` in the classifier, `PlacedName::bound` in
  `places`, the encoding, the version, and the line in `leave_out_removed`.
- [ ] **Step 4: Run** the gates. All pass.
- [ ] **Step 5: Commit.** `Leyline: the table keeps what each import line names`

### Task 3: Lines from a table

**Files:**
- Create: `crates/leyline-deps/src/domain/lines.rs`, `crates/leyline-deps/tests/lines.rs`
- Modify: `crates/leyline-deps/src/domain/mod.rs`, `crates/leyline-deps/src/lib.rs`

**Interfaces:**
- Consumes: `Places`, `PlacedName::{def, what, kind, bound}`, `PlacesDef::{implied,
  container, address}`.
- Produces:

  ```rust
  #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
  pub struct Counts { pub call: u32, pub inherits: u32, pub other: u32, pub import: u32 }
  impl Counts { pub fn uses(&self) -> u32 }   // call + inherits + other

  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Line { pub from: DefId, pub to: DefId, pub counts: Counts, pub implied: u32 }

  #[derive(Debug, Clone, PartialEq, Eq, Default)]
  pub struct Lines {
      /// By `from`, then `to`; one for each pair.
      pub lines: Vec<Line>,
      /// For each definition with any, by id: how many of its names were not followed.
      pub unfollowed: Vec<(DefId, u32)>,
  }

  pub fn lines(places: &Places) -> Lines
  ```

- The rule, for each name, `u` being its `def`:
  - `Settled::Defs(ids)`: for each `t` of `ids`, a line `u → t`. It adds 1 to `implied`
    when `t` is implied by this name (`places.defs[t].implied` and `t`'s container is
    in `ids`), else 1 under the name's `kind`.
  - `Settled::Binds`: for each `t` of `bound`, 1 under `import`.
  - `Unresolved`, `TurnedAway`, `NoDefinitionRead`: 1 to `unfollowed` of `u`.
  - anything else: nothing.
  - No line where `t` is `u`, or where the two have the same address once the ordinal
    (`#` and digits at the end) is taken off.

- [ ] **Step 1: Write the failing tests** on the tree "Kinds":

  ```rust
  #[test] fn the_small_tree_gives_these_lines()
  // exactly, by address:
  // b.py -> a.py                 import 1
  // b.py -> a.py:Base            import 1
  // b.py -> a.py:f               import 1
  // b.py:Sub -> a.py:Base        inherits 1
  // b.py:Sub -> a.py:Base.__init__   implied 1, counts all 0
  // b.py:Sub.run -> a.py:f       call 1, other 1   (uses() == 2)
  // b.py:make -> a.py:Base       call 1
  // b.py:make -> a.py:Base.__init__  implied 1, counts all 0
  #[test] fn a_name_not_followed_is_counted_on_its_definition()
  // unfollowed == [(b.py:make, 1)]
  #[test] fn a_definition_that_names_itself_has_no_line_to_itself()
  #[test] fn the_two_parts_of_one_definition_have_no_line_between_them()
  // a property and its setter that name each other; each part keeps its lines to others
  #[test] fn a_file_the_indexer_was_not_shown_has_no_lines_and_nothing_unfollowed()
  #[test] fn lines_agree_with_users()
  // for every definition d of the trees "Kinds" and "Chains": the froms of lines into
  // d with uses() > 0 are users(&p, &[d], &|_| true).answer without d; the froms of
  // those with implied > 0 and uses() == 0 are its .implied
  ```

- [ ] **Step 2: Run them:** `lines` is not found.
- [ ] **Step 3: Implement `lines`.**
- [ ] **Step 4: Run** the gates. All pass.
- [ ] **Step 5: Commit.** `Leyline: a table of names gives its lines`

### Task 4: The definition before

**Files:**
- Modify: `crates/leyline-deps/src/domain/{back.rs,through.rs}`,
  `crates/leyline-cli/src/domain/through_folder.rs`,
  `crates/leyline-cli/src/domain/reports/city.rs`,
  `crates/leyline-city/src/domain/layout.rs`,
  `crates/leyline-city/tests/common/inputs.rs` and
  `crates/leyline-city/tests/page_script.rs` (each writes a `User` in full)
- Test: `crates/leyline-deps/tests/{back.rs,through.rs}`

**Interfaces:**
- Produces:
  - `Back` gains `pub through: BTreeMap<DefId, BTreeMap<DefId, DefId>>`: for each cause,
    each definition under it with the definition before it.
  - `Affected` gains `pub through: Option<String>`: under a cause, the address at the
    second commit of the definition before it; `None` in `unattributed`.
  - The city's `User` gains `pub through: Option<String>`, filled from `Affected`.
- The rule, the same for both walks. Go outward from the cause one step at a time over
  the definitions the walk reaches today. A definition first reached at step `k` has
  before it a definition of step `k − 1` that it uses and that the walk passes through
  (the cause at step 0; never a module; never one the walk stops at). Of several, the
  one with the smaller address.
- The sets the walks find, and `direct`, are today's: the keys of `through` under a
  cause are exactly the definitions listed under it. A `direct` one has the cause.
- At the working folder the address is the folder's (`Worktree::here`), as the
  definition's own is.
- **Existing expectations.** `tests/back.rs` (`expect`) and `tests/through.rs` (`at`,
  `differently`, and the two `Affected` written out in full) build whole values that
  existing tests compare with what the walks return. They gain the `through` each
  definition has by the rule above, worked out by hand from each test's own tree and
  not copied from what the code gives; nothing else in those tests changes, and the
  report lists each value given with the step that justifies it.

- [ ] **Step 1: Write the failing tests:**

  ```rust
  // crates/leyline-deps/tests/through.rs, the tree "Chains", two commits
  #[test] fn each_definition_reached_names_the_one_before_it()
  // m1, m2, q -> Some("c.py:c"); top -> Some("c.py:m1"); p -> Some("c.py:q")
  #[test] fn following_the_one_before_ends_at_the_cause()
  // from every definition under the cause, at most definitions.len() steps
  #[test] fn every_definition_on_the_way_is_under_the_same_cause()
  #[test] fn an_unattributed_definition_names_none()

  // crates/leyline-deps/tests/back.rs, the same tree as one table, cause c
  #[test] fn the_walk_back_keeps_the_definition_before()
  // through[c] == {m1: c, m2: c, q: c, top: m1, p: q}
  #[test] fn the_keys_of_through_are_the_definitions_found()
  #[test] fn a_module_is_before_nothing()
  // a module that uses c is under c with through c, and nothing is reached through it
  ```

  The folder's address of the definition before is tested in Task 6, through
  `city --deps --json`: no command writes `through` before Task 5, and the tests of
  the command-line crate run the program.

- [ ] **Step 2: Run them:** they fail on the missing fields.
- [ ] **Step 3: Implement** the rule beside each walk, without changing what
  `causes_of` and `reach` return, and carry it through `through_folder.rs` and
  `reports/city.rs` to `User`.
- [ ] **Step 4: Run** the gates. All pass, with no byte of `diff --json` moved: the new
  field is not written by `diff`.
- [ ] **Step 5: Commit.** `Leyline: a definition reached knows the one it was reached through`

### Task 5: Lines in the description

**Files:**
- Create: `crates/leyline-city/src/domain/lines.rs`, `crates/leyline-city/tests/lines.rs`
- Modify: `crates/leyline-city/src/domain/{layout.rs,describe.rs,mod.rs}`,
  `crates/leyline-city/tests/common/inputs.rs`,
  `crates/leyline-city/tests/describe.rs`,
  `crates/leyline-cli/src/usecases/city.rs` (it writes an `Input` in full: `lines: None`
  and nothing else, until Task 6)

**Interfaces:**
- Consumes: `User::through` (Task 4).
- Produces, in `layout.rs`:

  ```rust
  /// A line between two definitions, addresses at `B`.
  pub struct Line {
      pub from: String, pub to: String,
      pub call: u32, pub inherits: u32, pub other: u32, pub import: u32, pub implied: u32,
  }
  pub struct Lines {
      /// By `from`, then `to`; one for each pair.
      pub between: Vec<Line>,
      /// Definitions with names not followed, by address, with how many.
      pub unfollowed: Vec<(String, u32)>,
      /// Definitions whose lines out are HEAD's and not certain. Empty between commits.
      pub not_certain: Vec<String>,
      /// Definitions of the folder that have no lines out yet. Empty between commits.
      pub not_yet: Vec<String>,
  }
  ```

  and `Input` gains `pub lines: Option<Lines>`. `Line` and `Lines` are not exported
  at the crate's root, where `Line` already names a line of code (`domain::code`): the
  command-line crate names them `sorcerer_leyline_city::domain::layout::{Line, Lines}`.
- Produces, in the description, after `reach` and before `base`:

  ```json
  "lines": {
    "between": [[1, 2, 0, 0, 0, 0, 1, 0]],
    "files": [[1, 0, 4, 2, 1, 1, 3]],
    "areas": [[0, 1, 0, 2, 4, 2, 1, 1, 3]],
    "left_out": 0,
    "unfollowed": [[7, 1]],
    "not_certain": [],
    "not_yet": []
  }
  ```

  - **A thing's number** is its place in `blocks` followed by `buildings`, from 0: the
    number the page gives it. Only a present thing is ever named.
  - `between`: `[from, to, uses, call, inherits, other, import, implied]`, a row for
    each line both of whose ends are present things, by `from`, then `to`.
  - `files`: `[from, to, uses, call, inherits, other, import]`, the sum of the rows of
    `between` from a thing in one block to a thing in another, the two given as numbers
    of `blocks`; no row for a block to itself or for a sum of all zeros.
  - `areas`: `[from kind, from, to kind, to, uses, call, inherits, other, import]`. For
    a row of `between` whose ends are in different blocks, take the innermost district
    that holds both, and in it the two things directly inside it that hold the ends: a
    district (kind 0, a number of `districts`) or a block (kind 1, a number of
    `blocks`). `areas` has the sum for each such pair where at least one is a district.
    A pair of two blocks is already in `files`.
  - `left_out`: how many lines of the input have an end that is not a present thing.
  - `unfollowed`: `[thing, count]`, by thing. `not_certain`, `not_yet`: things, sorted.
  - `implied` is in no sum.
  - `"lines": null` when the input has none.
- `ReachCause` gains `through`, index for index with `definitions`: the address of the
  definition before, or `null` when that definition is not a present thing.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-city/tests/lines.rs`, with
  inputs built by hand (`def`, `input`) and the lines of Task 3's first test:

  ```rust
  #[test] fn the_small_tree_is_written_as_these_rows()
  // blocks a.py=0, b.py=1; buildings a.py:Base=2, a.py:Base.__init__=3, a.py:f=4,
  // b.py:Sub=5, b.py:Sub.run=6, b.py:make=7
  // between == [[1,0,0,0,0,0,1,0],[1,2,0,0,0,0,1,0],[1,4,0,0,0,0,1,0],
  //             [5,2,1,0,1,0,0,0],[5,3,0,0,0,0,0,1],[6,4,2,1,0,1,0,0],
  //             [7,2,1,1,0,0,0,0],[7,3,0,0,0,0,0,1]]
  // files == [[1,0,4,2,1,1,3]]; areas == []; left_out == 0; unfollowed == [[7,1]]
  #[test] fn two_folders_give_one_row_of_areas()
  // the tree "Areas": districts ""=0, "app"=1, "pkg"=2;
  // areas == [[0,1,0,2,4,2,1,1,3]]; files == [[0,1,4,2,1,1,3]] (app/b.py=0, pkg/a.py=1)
  #[test] fn a_file_beside_a_folder_is_a_block_in_areas()
  // main.py at the root uses pkg/a.py:f once by a call. blocks main.py=0, pkg/a.py=1;
  // districts ""=0, "pkg"=1: areas == [[1,0,0,1,1,1,0,0,0]]
  #[test] fn every_sum_is_the_sum_of_its_rows()
  // over the inputs of this file: each row of files and of areas, column by column
  #[test] fn uses_is_call_plus_inherits_plus_other_in_every_row()
  #[test] fn a_line_ends_at_the_present_thing_and_never_at_an_outline()
  // b.py:make renamed from b.py:build, so `b.py:build` is a `was` outline: every number
  // in the rows is of a thing whose drawn is "present"
  #[test] fn with_a_path_only_lines_with_both_ends_drawn_are_given()
  // the tree "Areas" with within = "app": between is empty, left_out == 8
  #[test] fn the_one_before_is_null_when_it_is_not_drawn()
  // a reach whose user has through = an address outside the path
  #[test] fn no_lines_is_null()
  ```

  The order of the keys is held by two tests that exist in `tests/describe.rs`:
  `the_keys_in_their_order`, whose list gains `"lines"` after `"reach"`, and
  `the_folder_adds_its_three_keys`, which then takes the last five keys, `"reach"`,
  `"lines"`, `"base"`, `"held"`, `"broken"`. No new test of the order is written.

- [ ] **Step 2: Run them:** they fail to compile.
- [ ] **Step 3: Implement** `domain/lines.rs` (numbering, rows, sums, `left_out`) and
  call it from `describe`; add `through` to `ReachCause`.
- [ ] **Step 4: Run** the gates. Existing tests of `describe.rs` that write a
  `Description` or an `Input` out in full get the new fields and nothing else.
- [ ] **Step 5: Commit.** `Leyline: the city's description has lines and their sums`

### Task 6: Lines between two commits

**Files:**
- Modify: `crates/leyline-cli/src/usecases/city.rs`,
  `crates/leyline-cli/src/domain/reports/city.rs`
- Test: `crates/leyline-cli/tests/city.rs`

**Interfaces:**
- Consumes: `sorcerer_leyline_deps::domain::lines::{lines, Lines}` (Task 3), the city's
  `Lines` and `Line` (Task 5).
- Produces: with `--deps` between two commits, `Input::lines` is `Some`. For each
  language whose entry in `Half::Commits { ends }` is `Ok`, read before `reach_of`
  takes the half, the use case asks for the later commit's table with
  `deps_half::language_places(view, asking, &found.to, language, args,
  StoredTable::MayAnswer)` (the index was stored by the diff's half, so no indexer
  runs; it does not go through `questions::tables::tables`, which fails the command on
  the first table it cannot have), runs `lines` on it, and
  writes each `DefId` as its address in the table. A language whose table cannot be
  had gives no lines and is already `not_known`. `not_certain` and `not_yet` are
  empty. Without `--deps`, `None`.
- In `domain/reports/city.rs`:
  `pub(crate) fn lines_of(tables: &[&Places]) -> sorcerer_leyline_city::domain::layout::Lines`.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-cli/tests/city.rs`, with
  `History` and `FakeIndex`:

  ```rust
  #[test] fn the_city_of_two_commits_has_the_lines_of_the_later()
  // the tree "Kinds", second commit adds `return 2` to f: `lines.between` is the eight
  // rows of Task 5 and `lines.files` its one row
  #[test] fn a_line_only_the_earlier_commit_had_is_not_there()
  #[test] fn without_deps_lines_is_null_and_nothing_else_differs()
  // the --json of today, saved in the test, plus "lines": null after "reach"
  #[test] fn a_file_of_a_language_with_no_indexer_has_no_rows()
  // a .rs file beside the tree: its block's reach is "not_known", no row names it
  #[test] fn two_runs_give_the_same_bytes()
  #[test] fn the_reach_names_the_one_before()
  // the tree "Chains": reach.causes[0].through == ["c.py:c","c.py:c","c.py:q","c.py:c","c.py:m1"]
  // for definitions m1, m2, p, q, top
  #[test] fn the_one_before_a_renamed_definition_has_its_new_address()
  // at the working folder (`city --deps --json` with no revision). HEAD: top uses m1
  // uses c. The folder changes c's body and renames m1 to m9, top calling m9(): top is
  // under c.py:c, reached through "c.py:m9". (A user that does not follow a rename is
  // in cannot_speak_for and under no cause.) The folder has no `lines` yet: this test
  // reads `reach` only.
  ```

- [ ] **Step 2: Run them:** they fail on `lines`.
- [ ] **Step 3: Implement** the fetch of the table and `lines_of`.
- [ ] **Step 4: Run** the gates. All pass.
- [ ] **Step 5: Commit.** `Leyline: the city of two commits draws the later one's lines`

### Task 7: Lines at the working folder

**Files:**
- Modify: `crates/leyline-cli/src/usecases/{city.rs,through_folder.rs}`,
  `crates/leyline-cli/src/domain/{through_folder.rs,reports/city.rs,reports/diff.rs}`
- Test: `crates/leyline-cli/tests/{city.rs,live.rs}`

**Interfaces:**
- Consumes: HEAD's tables as `diff_at_folder` already has them (`AtHead::Had`), the
  `Worktree`, the diff, `FolderThrough::cannot_speak_for`.
- Produces: at the working folder with `--deps`, `Input::lines` is `Some`:
  - `between`: the lines of HEAD's tables, each end written as the folder's address
    (`Worktree::here`); a line with an end that is removed is dropped.
  - `not_certain`: every definition with a line out whose folder address is in the
    diff's `changed`, or in `cannot_speak_for`.
  - `not_yet`: the diff's `added` definitions.
  - `unfollowed`: HEAD's, by the folder's address, removed ones dropped.
- `AtFolder` carries what this needs; `diff` writes none of it.

- [ ] **Step 1: Write the failing tests:**

  ```rust
  // crates/leyline-cli/tests/city.rs, HEAD = the tree "Kinds", folder edited
  #[test] fn the_folder_keeps_heads_lines()
  // nothing edited: `lines.between` and `lines.files` are the rows Task 5 expects of
  // the same tree, and not_certain and not_yet are empty
  #[test] fn a_definition_whose_text_changed_has_its_lines_marked_not_certain()
  // edit the body of b.py:make: not_certain == [the number of b.py:make]
  #[test] fn one_that_names_an_added_definition_is_marked_too()
  // add `def g()` to a.py: b.py:make, untouched, writes `g`: it is in not_certain
  #[test] fn a_line_to_a_renamed_definition_ends_at_its_new_place()
  // rename a.py:f to a.py:h in a.py only: the row from b.py:Sub.run ends at a.py:h
  #[test] fn a_line_to_a_removed_definition_is_gone()
  #[test] fn an_added_definition_is_not_yet()

  // crates/leyline-cli/tests/live.rs
  #[test] fn the_live_answer_has_the_lines_the_command_gives()
  // the answer after a save equals `city --deps --json` on the same folder, lines included
  ```

- [ ] **Step 2: Run them:** they fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the gates. All pass, and no byte of `diff HEAD WORKTREE --json`
  moved.
- [ ] **Step 5: Commit.** `Leyline: the folder draws HEAD's lines and says which are not certain`

### Task 8: The page draws them

**Files:**
- Modify: `crates/leyline-city/src/page.html`, `crates/leyline-city/src/live.js` only
  if `give` needs it
- Test: `crates/leyline-city/tests/page_script.rs`,
  `crates/leyline-city/tests/page_script.js`

**Interfaces:**
- Consumes: the description's `lines` and `reach.causes[].through` (Tasks 5 to 7).
- Produces, plainly, with the strokes `drawJoin` uses today:
  - **A control of five values:** `uses` (the start), `call`, `inherits`, `import`,
    `other`. A row is drawn when its column for the value is above 0.
  - **Nothing chosen:** at the level `blocks`, the rows of `areas`. At the level
    `buildings` and nearer, no line of use.
  - **A block chosen at the level `blocks`:** the rows of `files` into it and out of it.
  - **A building or a block chosen at the level `buildings` or nearer:** every row of
    `between` into it and out of it, a row with only `implied` included, drawn dashed.
  - **A chosen definition that is under a cause:** the steps from it to its cause by
    `through`, in the bold stroke; where a step is `null`, the chain stops there and the
    panel says `the chain leaves what is drawn`.
  - A row out of a thing in `not_certain` is drawn dashed.
  - **The panel of a chosen thing** adds, when they apply: `N names here could not be
    followed.`; `Its lines are those of the last commit and may have changed.`; `It has
    no lines until it is committed.`; and how many lines go in and out for the value
    shown.
  - `window.leylineCity.lines()` gives what is drawn now as
    `[[from address, to address, count], …]`, and `window.leylineCity.kind(value)` sets
    the control.
- The page reads rows and draws them. It adds no two counts and searches no chain: a
  step is the address `through` holds.
- A description with `"lines": null` draws as today.

- [ ] **Step 1: Write the failing tests** in `page_script.rs`, each giving the page a
  description written in the test and asking the hook:

  ```rust
  #[test] fn from_far_the_page_draws_the_rows_of_areas()
  #[test] fn a_chosen_file_draws_its_rows_of_files()
  #[test] fn a_chosen_building_draws_every_row_into_it_and_out_of_it()
  #[test] fn the_control_shows_one_kind()
  // kind("import") on the tree "Kinds": only the three rows out of b.py
  #[test] fn a_chosen_reached_definition_draws_its_chain_to_the_cause()
  // the tree "Chains", top chosen: [top, m1], [m1, c]
  #[test] fn a_chain_that_leaves_what_is_drawn_stops_and_says_so()
  #[test] fn the_panel_says_what_could_not_be_followed()
  #[test] fn a_description_without_lines_draws_as_before()
  #[test] fn a_new_answer_replaces_the_lines()
  // give() a second description: lines() is the second's
  ```

- [ ] **Step 2: Run them:** `LEYLINE_REQUIRE_TOOLS=1 cargo test --offline -p
  sorcerer-leyline-city --test page_script` fails on `lines is not a function`.
- [ ] **Step 3: Implement** in `page.html`: index the rows beside `indexItems` and
  `indexReach`, draw them in `frame` after the joins, add the control and the panel's
  lines, extend the hook.
- [ ] **Step 4: Run** the gates. All pass.
- [ ] **Step 5: Commit.** `Leyline: the page draws the lines it is given`

### Task 9: The proofs on httpx

**Files:**
- Create: `crates/leyline-cli/tests/lines_corpus.rs`
- Modify: `.github/workflows/ci.yml` (one step in the `corpus` job)

**Interfaces:**
- Consumes: the program with `--deps`; `target/corpora/httpx`; the indexer named by
  `LEYLINE_SCIP_PYTHON`, as `deps_corpus.rs` takes it. Every test is `#[ignore]`,
  skips with a message without the indexer, and fails without it when
  `LEYLINE_REQUIRE_TOOLS` is set. A builder writes these and does not run them: the
  one who runs the build does.

- [ ] **Step 1: Write the tests,** on httpx between `0.27.0` and `0.28.1` with the
  store under the test's scratch folder:

  ```rust
  #[test] #[ignore] fn lines_into_a_definition_start_at_its_users()
  // for each of 200 definitions spread evenly by address: `users D --at 0.28.1 --json`;
  // the froms of rows into D with uses > 0, ordinals off, parts of D left out, equal
  // its `answer` without D; those with only implied equal its `implied`
  #[test] #[ignore] fn every_sum_is_the_sum_of_its_rows()
  #[test] #[ignore] fn every_chain_ends_at_its_cause_along_rows_of_the_description()
  // each step's pair is a row of `between` with uses > 0 or implied > 0; every
  // definition on the way is in the cause's `definitions`
  #[test] #[ignore] fn two_runs_give_the_same_bytes()
  #[test] #[ignore] fn with_a_path_no_row_names_a_thing_that_is_not_drawn()
  // PATH = httpx/_transports: left_out equals the rows without the path less those given
  ```

- [ ] **Step 2: Check they compile and are listed:**
  `cargo test --offline -p sorcerer-leyline --test lines_corpus -- --list` shows five
  tests, each ignored.
- [ ] **Step 3: Add the CI step** beside the one for `city_corpus`:
  `cargo test --release -p sorcerer-leyline --test lines_corpus -- --ignored --nocapture`,
  with `env: LEYLINE_REQUIRE_TOOLS: "1"` as the `deps_corpus` step has it
  (`LEYLINE_SCIP_PYTHON` is set once for the whole job). The closer model for the
  tests themselves is `city_corpus.rs`, which runs the program with `city --deps`.
- [ ] **Step 4: Run** the gates. All pass.
- [ ] **Step 5: Commit.** `Leyline: lines are proven on httpx`

### Task 10: The documents

**Files:**
- Modify: `docs/json.md`, `docs/store.md`, `docs/decisions.md`, `languages/python/SOURCES`

- [ ] **Step 1: `docs/json.md`.** Under `city`: the key `lines` in the list of keys and
  in the example (`"lines": null`); a section `### Lines` after `### Reach` that states
  every rule of Task 5 and Task 7 with the rows of the tree "Kinds" as its example;
  `through` in `### Reach`. No other section changes.
- [ ] **Step 2: `docs/store.md`.** What the table of names now keeps for each name (its
  kind, what an import line names), and that a table kept before is derived again
  with no indexer run.
- [ ] **Step 3: `languages/python/SOURCES`.** `calls.scm`, written for Leyline. A test
  (`crates/leyline-testkit/tests/grammar_pins.rs`) reads the entry that begins
  `Grammar:` and its indented lines: the new paragraph is outside that entry and does
  not begin with that word.
- [ ] **Step 4: `docs/decisions.md`.** A section for this piece: what was built, the
  calls of the design and of this plan, and that the look of lines is not designed.
- [ ] **Step 5: Run** the gates. All pass.
- [ ] **Step 6: Commit.** `Leyline: the documents say what a line is`

---

## Calls made in this plan, for the owner to check

1. **What a call calls is a new data file, `calls.scm`, and `deps.toml` is not
   touched.** A change to `deps.toml` would run the indexer again on every tree of
   every project. This way each kept table is worked out again once, from the stored
   index.
2. **The city of two commits now also asks for the later commit's table of names,**
   which `users` already keeps. The first `city --deps` at a commit does that work
   once; the checkpoint after Task 6 measures it.
3. **Which sums are written.** Between any two files; and between two areas that sit
   side by side in the same folder. A sum between two folders that are not side by
   side is not written: their parents' is.
4. **An import of a module is a line to that module's file.** A star import names its
   module and nothing more. The second name of `f as g` names nothing.
5. **A decorator is not a call** in the Python data. It is a name of kind `other`. The
   data file can be widened later without touching the engine.
6. **The design's second file is not built.** If the description or the speed fails
   the checkpoint, the build stops and the figures come to the owner.
7. **What the page does until the look is designed** is the list in Task 8: sums
   between areas from far, a chosen thing's lines, a chosen definition's chain, one
   kind at a time, dashed for implied and for not certain.
8. **Rows are lists of numbers,** not objects with names, to keep the description
   small. `version` stays 1.
9. **The corpus proof samples 200 definitions of httpx** against `users`, not all
   1,310, to keep the test's time down.
10. **Lines are worked out from the kept table at each answer.** The table is what is
    kept, as today; the lines themselves are not stored. The checkpoint measures what a
    refresh of the live city costs with them.

## Corrected against the merged code, 1 January 2027

Before Task 1 the plan was read against the code of `2f48ad2` by a fresh reader, as
"For the one who runs the build" asked. No task's purpose changed. What was corrected:

- **The base.** `2f48ad2`; the suite is 2,787 passed, 0 failed, 74 ignored; the list of
  crates cleaned before a counted run has ten; `LEYLINE_GRAMMARS` is set by hand to an
  absolute path on every run.
- **Task 1.** Where the new field of a language is written; the capture `callee` is
  checked through a new method of the language made ready, since nothing checks a
  capture today; where `calls` and `bases` of `Rules` are filled; two more files that
  write a struct in full; the test of the warmed store is written with that file's own
  tools.
- **Task 2.** One more file that writes a `PlacedName` in full; a removed definition's
  names get the kind `Import`; the lookup stays out of the branch that feeds
  `module_references`.
- **The tree "Kinds".** How the fixture refers each name, and that each `self` is a
  local.
- **Task 4.** Two test files of the city crate write a `User` in full; the folder test
  has its user follow the rename; the expected values of the two walks' existing tests
  gain `through`.
- **Task 5.** `Line` and `Lines` stay off the crate's root; the command-line crate's
  `Input` gets `lines: None`; the order of keys is held by the two tests that exist.
- **Task 6.** The later commit's table is asked language by language, and a language
  whose table cannot be had gives no lines instead of failing the command. It also has
  the test of the folder's address of the definition before, which Task 4 could not
  hold: no command writes `through` until Task 5 (found by Task 4's builder).
- **Task 9 and Task 10.** How the CI step gets its tools; where the new paragraph of
  `SOURCES` may go.

Two of these are calls for the owner to check, beside the ten above:

11. **The existing tests of the two walks compare whole values, so their expected
    values gain `through`.** The other way was to leave `Back` and `Affected` as they
    are and give the definition before through a second result beside each walk: no
    existing expectation would change, at the cost of carrying a second value
    everywhere the first goes. The plan as approved extends the two types, and that is
    kept.
12. **Two existing tests of the order of keys change their lists,** because the
    description has a new key.

The reference recording asked for before Task 1 is the one made on 31 December 2026
from this same code, `target/recordings/final-04d82a0-indexer` of the main checkout.
