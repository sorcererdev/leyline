# Question Commands: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Seven commands, each answering one question whole (`users`, `uses`, `reach`, `changed`, `origin`, `changes`, `copies`), each answer saying whether it is complete and, if not, the exact places the engine could not settle.

**Architecture:** The graph keeps where every name is and why it was not settled. From it and the parsed files a flat table, `Places`, is built: every name of every file with its line, its text and what it is. The three lists of the design are pure functions over that table. The table is stored beside the positions and read instead of derived when its key matches, so a second question parses nothing. The command line resolves the target, calls those functions, and writes one JSON shape and its text.

**Tech Stack:** Rust, the existing crates; SQLite through `rusqlite` as today. No new dependency.

**Spec:** `docs/design/2026-12-03-question-commands.md` ("the design"). Section numbers below are its. Where a ruling of this plan (last section) differs from the design's words, the ruling holds; the design is amended with the outcome.

## Global Constraints

- Frozen: everything under `crates/montjoie-history/src/matching/`, `params.rs`, `EVENTS_VERSION`, `languages/*/language.toml`, `tags.scm`, `likeness.toml`, `tests.toml`, `deps.toml`. No existing hash moves (`crates/montjoie-lang/tests/pinned_hashes.rs`), `meaning` hashes included.
- `defs`, `show`, `index`, `lineage`, `diff`, `dupes`, `doctor` and `setup` write what they write today, text and JSON, byte for byte. `POSITIONS_VERSION` does not move.
- No language's or indexer's name in any file under `crates/*/src` except `crates/montjoie-lang/src/registry.rs` (`scripts/check-language-neutral.sh` must pass). What is particular to a language comes from `DepsConfig::rules()`: the separator, the alias kinds, the implied members.
- No test and no builder runs the real indexer, `npm`, `npx` or any installer. Tests use hand-made indexes and the stand-ins of `montjoie-testkit`.
- An output never holds an absolute path. Every address, path and text from a repository goes through `render::clean` in text output.
- Limits: 50 remainder items and 50 directories unless `--all`. A place's `why` is one of five strings, exactly: `unresolved`, `turned away`, `no definition read`, `on no name`, `file not covered`.
- An address **without ordinals** is the address with every `#<digits>` removed. The **target** of a command is every definition whose address without ordinals is that of the definition the argument names. Every address `users`, `uses` and `reach` write is without ordinals, sorted, each once; the other four commands write addresses as `diff` and `lineage` do.
- Each task ends with `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean, `scripts/check-language-neutral.sh` passing and `cargo test --workspace` passing (run it in the background; it takes several minutes).
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **A kept table whose bytes are damaged, cut short or of another version:** it is derived again and replaced; no panic, no error shown. Every index read from the bytes is checked on decode. Tests in Tasks 2 and 5.
2. **A target in two parts or defined twice (`host` and `host#2`):** both are the target; neither is listed as a user of the other; a definition in one part that names itself is its own user. Tests in Tasks 3 and 4.
3. **A name at byte 0, a separator that ends a file, a file whose only definition is its module, an empty file:** `follows` and `bare` are computed without reading out of range. Test in Task 2.
4. **A remainder of many thousands of places:** text prints the count and never the places unless `--remainder`; JSON holds 50 items unless `--all`; `count`, `files` and `by_directory`'s numbers are of the whole. Test in Task 6.
5. **A path that matches no file read, a target in a language with no indexer, a target only a hex prefix names:** each is an error with exit code 2 and one line saying which, not an empty answer marked complete. Tests in Task 6.

---

### Task 1: The graph keeps where every name is

**Files:**
- Modify: `crates/montjoie-deps/src/graph.rs`
- Test: `crates/montjoie-deps/tests/graph.rs`

**Interfaces:**
- `DefNames` gains, beside what it has:
  - `pub hidden_at: Vec<Range<usize>>`: index for index with `hidden`, each name's bytes in the file.
  - `pub turned_away: Vec<Range<usize>>`: the names that are `Use::Unresolved` because every definition the index gave was turned away (those `distrusted` counts), sorted by start.
  - `pub module_symbols: Vec<Range<usize>>`: the names the index says are a module's symbol (`What::Module`), whatever `Use` they were given, sorted by start.
- `Graph` gains `pub on_no_name: Vec<(u32, Range<usize>)>`: for each name of `positions` in a file given whose range is no name of any definition of the file, the file's index among the files given and the range; by path, then start. `off_leaf` stays `positions.off_leaf` plus their number.
- `written`, `hidden` and every count are what they are today.

- [ ] **Step 1: Failing tests** in `tests/graph.rs`, with the file's hand-made positions:
  - `every_hidden_name_has_its_range`: `hidden_at.len() == hidden.len()` for every definition of a tree with a decorator and a name inside a node written as source, and each range's text is an identifier of the source.
  - `a_name_turned_away_is_recorded`: the case of the existing distrust test; its range is in `turned_away`, and an unresolved name the index says nothing of is not.
  - `a_module_s_symbol_is_recorded_whatever_it_became`: one given a file, one given none (`Use::Outside`).
  - `an_occurrence_on_no_name_is_listed`: a position at a range that is no name; `on_no_name` holds it and `off_leaf` counts it once.
- [ ] **Step 2: Run them; they fail** (`cargo test -p montjoie-deps --test graph`).
- [ ] **Step 3: Implement.**
- [ ] **Step 4: The task's checks** (Global Constraints).
- [ ] **Step 5: Commit** (`deps: the graph keeps where each name is and why it was not settled`).

### Task 2: The table the questions read

**Files:**
- Create: `crates/montjoie-deps/src/places.rs`
- Modify: `crates/montjoie-deps/src/lib.rs`
- Test: `crates/montjoie-deps/tests/places.rs`

**Interfaces:**
- Consumes: Task 1's fields; `ParsedFile::names`, `alias_groups`, `owner_of`, `source`.
- Produces:

```rust
pub const PLACES_VERSION: u32 = 1;
pub type TextId = u32;

pub struct Places {
    pub texts: Vec<String>,        // each text once; TextId indexes it
    pub files: Vec<PlacesFile>,    // by path
    pub defs: Vec<PlacesDef>,      // in the order of Graph::defs: DefId indexes it
    pub names: Vec<PlacedName>,    // by file, then start
    pub unread: Vec<String>,       // paths of the language's files that were not read, sorted
}
pub struct PlacesFile {
    pub path: String,
    pub not_covered: Option<String>,     // the why, when the indexer was not shown the file
    pub aliases: Vec<(TextId, TextId)>,  // the two texts of each import alias of the file, the lesser id first
}
pub struct PlacesDef {
    pub address: String,
    pub file: u32,                   // index into Places::files
    pub container: Option<DefId>,    // none for a module
    pub own: TextId,                 // its own name without ordinal; the empty text for a module
    pub implied: bool,               // its own name is one of the rules' implied members
}
pub struct PlacedName {
    pub def: DefId,             // the definition whose name it is; for OnNoName, the innermost that holds its start
    pub line: u32,              // 1-based
    pub start: u32,             // byte in the file
    pub text: TextId,
    pub bare: bool,             // the bytes just before it are not the separator
    pub follows: Option<u32>,   // index in `names` of the name of its file that ends where that separator starts
    pub what: Settled,
}
pub enum Settled {
    Binds, Defs(Vec<DefId>), Local, Outside { module: bool },
    Unresolved, TurnedAway, NoDefinitionRead, OnNoName, FileNotCovered,
}

pub fn places(files: &[TreeFile], graph: &Graph, rules: Rules,
              not_covered: &[NotCovered], unread: &[String]) -> Result<Places, OverBudget>;
impl Places {
    pub fn encode(&self) -> Vec<u8>;                           // deterministic; first byte a version
    pub fn decode(bytes: &[u8]) -> Result<Places, IndexError>; // every index checked
    pub fn id(&self, address: &str) -> Option<DefId>;
    pub fn file_of(&self, name: &PlacedName) -> &PlacesFile;
}
```

- `names` holds every name of every definition, written or hidden, binding or not, and every entry of `Graph::on_no_name`. `what` is the name's `Use`: `Binds`; `Defs` with its ids; `Local`; `Outside`, with `module` true when the range is in `module_symbols`; `Text` is `NoDefinitionRead`; `Unresolved` is `TurnedAway` when the range is in `turned_away`, else `Unresolved`. In a file of `not_covered`, every name that is not `Binds` is `FileNotCovered`.
- `Places` derives `PartialEq`, `Debug`, `Clone`.

- [ ] **Step 1: Failing tests** in `tests/places.rs`, on small trees with hand-made positions (the helpers of `tests/common`):
  - `every_name_is_placed_once`: the number of names equals the names of every definition plus `on_no_name`; they are in file then start order; each `line` is the line of its start.
  - `what_follows_the_use`: one name for each value of `Settled` but `FileNotCovered`.
  - `a_file_not_covered_settles_nothing`: its names are `FileNotCovered` or `Binds`, and `PlacesFile::not_covered` holds the why.
  - `bare_and_follows`: `a.b.c` gives `b` following `a` and `c` following `b`, `a` bare; `f().g` gives `g` not bare and following nothing.
  - `the_edges_of_a_file_are_safe`: a name at byte 0, a file ending in the separator, an empty file, a file with nothing but a comment (Review Focus 3).
  - `an_import_alias_gives_its_pair`: `from m import f as g` gives the pair of `f` and `g` in that file and in no other.
  - `containers_and_implied_members`: a method's container is its class, a class's its module, a module's none; `implied` is true for a member whose own name the rules list and for no other.
  - `the_encoding_round_trips_and_is_deterministic`: `decode(encode(p)) == p`, two encodings are equal bytes.
  - `damaged_bytes_are_refused_not_trusted`: every prefix of an encoding shorter than the whole, an encoding with its version byte changed, and one with a `DefId` raised past the end each give an error; none panics.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`deps: a table of every name of a tree, with its place and what it is`).

### Task 3: `users`: the three lists

**Files:**
- Create: `crates/montjoie-deps/src/lists.rs`
- Modify: `crates/montjoie-deps/src/lib.rs`
- Test: `crates/montjoie-deps/tests/lists.rs`

**Interfaces:**
- Consumes: Task 2's `Places`.
- Produces:

```rust
pub enum Why { Unresolved, TurnedAway, NoDefinitionRead, OnNoName, FileNotCovered }
impl Why { pub fn as_str(self) -> &'static str }   // the five strings of Global Constraints
pub struct Unsettled { pub name: u32, pub why: Why }   // `name` indexes Places::names
pub enum Elsewhere { Def(DefId), Local, Outside }
pub struct Lists {
    pub answer: Vec<DefId>,              // sorted, each once
    pub implied: Vec<DefId>,             // sorted; no definition of `answer`
    pub answer_places: u32,
    pub remainder: Vec<Unsettled>,       // in the order of Places::names
    pub elsewhere: Vec<(Elsewhere, u32)>,// largest first, then Def by address, then Local, then Outside
    pub files_not_read: u32,
    pub target_not_covered: bool,
    pub complete: bool,
}
pub fn target(places: &Places, id: DefId) -> Vec<DefId>;
pub fn candidates(places: &Places, target: &[DefId], inside: &dyn Fn(&str) -> bool) -> Vec<u32>;
pub fn users(places: &Places, target: &[DefId], inside: &dyn Fn(&str) -> bool) -> Lists;
```

**What `users` computes** (6.2), `T` being the target and `inside` saying which files count (every file without a path):

1. **The wanted texts of a file:** `T`'s own name; when `T` is `implied` and has a container `C`, also `C`'s own name; and, for each wanted text that is the own name of a definition whose container is a module, the other text of every alias pair of that file that holds it.
2. **The candidates** (`candidates`): the names of the files inside, not `Binds`, whose text is wanted in their file, that the narrowing keeps. The narrowing is by the definition `N` the text names (`T`, or `C` for `C`'s own name or its alias):
   - `N`'s container is not a module: kept when the name is not bare, or when its definition is that container or inside it.
   - `N`'s container is a module: kept when bare. When not bare: kept when it follows nothing; else by what the name it follows is: `Defs` keeps it when one of them is a module, `Outside` when `module` is true, `Local` never, anything else always.
3. **Each candidate is in one list** by its `what`: `Defs` holding a definition of `T` is an answer place; any other `Defs` is `Elsewhere::Def` of its first definition; `Local` and `Outside` are elsewhere; the other five are the remainder, each with its `Why`.
4. **The answer** is the engine's, under whatever text and whatever the narrowing: every definition in a file inside with a name whose `Defs` holds a definition of `T`. A definition of `T` is among them only when `T` is one definition and names itself. When `T` is `implied`, such a definition is in `answer` when one of those names does not also hold `T`'s container, and in `implied` otherwise; for any other `T`, `implied` is empty.
5. `files_not_read`: the paths of `Places::unread` inside. `target_not_covered`: a definition of `T` is in a file not covered. `complete`: the remainder is empty, `files_not_read` is 0 and `target_not_covered` is false.

- [ ] **Step 1: Failing tests** in `tests/lists.rs`, each a small tree with hand-made positions:
  - `a_complete_answer`: every place resolved; `complete`, the answer, `elsewhere` empty.
  - `an_unresolved_place_is_the_remainder`, and one test for each of the other four `Why`s.
  - `a_place_resolved_to_another_definition_is_elsewhere_and_does_not_make_it_incomplete`: two classes with a method `read`; the count is by the other method's address.
  - `a_member_keeps_names_after_the_separator_and_bare_names_of_its_class`: `x.read` anywhere is a candidate; a bare `read` in the class's body (`alias = read`, a decorator) is; a bare `read` in another file is not.
  - `a_parameter_spelled_like_the_target_is_in_no_list`: a function receives `r.close` as its parameter `close` and calls it; the bare `close` is no candidate, and the place that writes `r.close` is.
  - `a_top_level_name_after_a_module_is_kept_and_after_a_local_is_not`: `m.f` with `m` a module of the tree, `m` an outside module, `m` a local, `m` unresolved, and `g().f`.
  - `a_name_an_import_gives_the_target_is_a_place`: `from m import f as g`, an unresolved `g` in that file is in the remainder; a `g` in a file without the alias is not.
  - `a_constructor_is_implied_by_the_class_s_name`, for each implied member the rules list: `C()` puts its definition in `implied` of the constructor; `super().__init__` (as the test language writes it) puts it in `answer`; a definition that does both is in `answer` only; a class with no constructor of its own has none implied.
  - `a_target_in_two_parts` (Review Focus 2): a property and its setter; the setter's decorator does not make either a user; a recursive function in one part is its own user.
  - `within_cuts_all_three_lists_and_the_answer`: users, elsewhere and remainder outside the path are gone; an unread file outside does not count and one inside does.
  - `a_file_not_covered`: one that writes the name puts those places in the remainder as `FileNotCovered`; one that does not leaves the answer complete; a target defined in one is never complete.
  - `an_unread_file_makes_it_incomplete`.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`deps: who uses a definition, as an answer, a remainder and what resolved elsewhere`).

### Task 4: `uses` and `reach`

**Files:**
- Modify: `crates/montjoie-deps/src/lists.rs`, `lib.rs`
- Test: `crates/montjoie-deps/tests/lists.rs`

**Interfaces:**
- Consumes: Task 3's types and `candidates`.
- Produces:

```rust
pub fn uses(places: &Places, target: &[DefId]) -> Lists;
pub struct Reach {
    pub chain: Option<Vec<DefId>>,  // from a definition of `a` to one of `b`, at least one edge
    pub reached: u32,               // definitions reached from `a`, `a`'s own included
    pub unsettled: u32,             // names of those definitions that are of the five Whys
    pub named: Vec<Unsettled>,      // of those, the candidates of `b`
    pub complete: bool,
}
pub fn reach(places: &Places, a: &[DefId], b: &[DefId]) -> Reach;
```

- `uses`: over the names of `T`'s definitions that are not `Binds`. `Defs`: each definition that is not of `T` is in `answer`, except one that is `implied` and whose container is in the same list, which is in `implied` unless another name puts it in `answer`. `Local` and `Outside` are `Elsewhere::Local` and `Elsewhere::Outside`. The other five are the remainder. `files_not_read` is 0; `complete`: the remainder is empty and `target_not_covered` is false. A module is listed like any definition.
- `reach`: an edge goes from a definition to every definition in a `Defs` of one of its names. A breadth-first search from `a`'s definitions, neighbours in id order, to the first of `b`'s reached by at least one edge. Without a chain, `unsettled` and `named` are over every definition reached; with one, they are 0 and empty. `complete`: there is a chain, or `unsettled` is 0.

- [ ] **Step 1: Failing tests:**
  - `uses_lists_what_each_name_resolved_to`, `uses_counts_locals_and_outside_names_elsewhere`, `uses_keeps_a_module_written_in_front_of_a_name`.
  - `uses_lists_a_constructor_apart`: a mention of a class gives the class in `answer` and its constructor in `implied`; `super().__init__` beside it moves the constructor to `answer`.
  - `uses_of_a_definition_in_a_file_not_covered_is_never_complete`, with its names in the remainder.
  - `uses_of_a_target_in_two_parts_joins_both` and does not list one part for the other.
  - `reach_finds_the_shortest_chain_through_a_method`; `reach_ends_on_a_cycle` (a "no" in a graph with a cycle returns); `a_definition_reaches_itself_only_through_an_edge`.
  - `a_no_with_nothing_unsettled_is_complete`; `a_no_with_an_unresolved_name_on_the_way_is_not`, with `unsettled` counted and only the names spelled like `b` in `named`.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`deps: what a definition uses, and whether one reaches another`).

### Task 5: The table kept between calls

**Files:**
- Modify: `crates/montjoie-store/src/deps.rs`, `sqlite_deps.rs`, every other `impl DepsStore` in the workspace; `crates/montjoie-history/src/syntactic.rs`, `repo.rs` (the listing names what it skips); `crates/montjoie-deps/src/tree.rs`, `lib.rs`; `docs/store.md`
- Test: `crates/montjoie-store/tests/deps.rs`, `crates/montjoie-deps/tests/tree.rs`

**Interfaces:**
- `DEPS_SCHEMA_VERSION` is 3. `DepsStore` gains `fn places(&self, key: &DepsKey, derived: &[u8; 32]) -> Result<Option<Vec<u8>>, StoreError>` and `fn put_places(&mut self, key: &DepsKey, derived: &[u8; 32], bytes: &[u8]) -> Result<(), StoreError>`: one entry a key, the last written kept.
- `LanguageFiles` gains `pub unread: Vec<String>`: the paths `for_path` gives a language that are over the size limit, ignored, or a symbolic link; sorted. Nothing else of it changes.
- In `tree.rs`:

```rust
pub enum Kept { Read, Derived }
pub struct TreePlaces { pub places: Places, pub kept: Kept }
pub fn places_at<D: DepsStore>(repo: &Repo, deps: &mut D, dir: &Path, commit: &CommitId,
    language: &'static Language, options: &Options, ask: &Ask, fresh: bool)
    -> Result<Result<TreePlaces, Unavailable>, Error>;
```

- `places_at` makes the `DepsKey` exactly as `deps_at` does, and `derived`: a hash, under a domain tag of its own, of `PLACES_VERSION`, each file read with its blob, the unread paths, the file budget, the language's `data_fingerprint()` and its normalization version. Unless `fresh`, an entry under both that decodes is returned as `Kept::Read`: no blob is read and no file parsed. Otherwise the half is had as `deps_at` has it (the indexer runs or not by `ask`), the table is built where `derive` has the parsed files, stored, and returned as `Kept::Derived`. An entry that does not decode is derived again and replaced. A store error on reading or writing the table is not a failure: the table is derived and returned.
- `deps_at` returns what it returns today.

- [ ] **Step 1: Failing tests:**
  - Store: the bytes round-trip under a key and a `derived`; another `derived` for the same key finds nothing; a second `put_places` for the key replaces the first whatever its `derived`; a file of version 2 is deleted and made again on `open`.
  - `the_unread_files_of_a_language_are_named`: an ignored file, one over the limit and a symbolic link, each with a language's suffix, and a file of no language that is ignored.
  - `a_second_call_reads_the_kept_table`: `Derived`, then `Read`, equal `Places`; the stand-in ran once.
  - `fresh_derives_again`; `another_tree_derives_again`; `another_file_budget_derives_again` (the positions' key is the same and only `derived` differs: the stand-in does not run again); `an_ignored_file_is_in_unread` (the table of a tree with an ignore file that leaves a language file out names it).
  - `damaged_kept_bytes_are_derived_again_and_replaced` (Review Focus 1): bytes cut short written straight into the store; the call returns `Derived`, and the next `Read`.
  - `no_half_no_table`: not asked to run and nothing stored is `NotStored`, as `deps_at`.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement,** and say in `docs/store.md` what the table holds and that the version moved.
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`deps: the table of names is kept beside the positions`).

### Task 6: The answer, and `users`, `uses`, `reach`

**Files:**
- Create: `crates/montjoie-cli/src/answer.rs`, `crates/montjoie-cli/src/question.rs`
- Modify: `crates/montjoie-cli/src/main.rs`, `deps.rs`, `show.rs` (the target's resolution, shared); `docs/json.md`, `README.md`
- Test: `crates/montjoie-cli/tests/questions.rs`, `common/mod.rs`; `crates/montjoie-cli/tests/questions_corpus.rs`

**Interfaces:**
- Consumes: `places_at`, `users`, `uses`, `reach`, `target`.
- Produces, in `answer.rs`: `pub struct Answer` serialising to the JSON of 6.3 with its keys in this order: `question`, `target`, `at`, `answer`, `complete`, `remainder` (`count`, `files`, `by_directory`, `items`), `elsewhere` (`count`, `by`), `implied`, `within`, `files_not_read`, `files_not_covered`, `not_covered`, `notes`; and `pub fn status_line(&Answer) -> String`. Task 7 uses both.

**The commands:**

```
montjoie users TARGET [PATH] [--at REV] [--json] [--all] [--remainder] [--fresh] [--indexer-budget SECONDS]
montjoie uses  TARGET        [--at REV] [--json] [--all] [--remainder] [--fresh] [--indexer-budget SECONDS]
montjoie reach A B           [--at REV] [--json] [--all] [--remainder] [--fresh] [--indexer-budget SECONDS]
```

- The half is needed and the indexer runs when nothing is stored, as for `diff`; a half that cannot be had fails the command through `cannot_be_had`, whose advice then names no way to go without.
- `TARGET` is an address or a name, resolved as `show` resolves them (its first two tiers; never a hex prefix), among the definitions of the tables of every language that has an indexer and a file at the revision. None or several: exit 2 with `show`'s messages. A target `show` would find in a language with no indexer: exit 2, `montjoie: {address} is in a language with no indexer; this question needs the dependency half`.
- `PATH` is read as `dupes` reads its own (`repo_path`, `within`). One that matches no file of a table: exit 2, `montjoie: no file read at {revision as written} matches {path}`.
- JSON. `target`: the address without ordinals; for `reach`, `{a} -> {b}`. `at`: the full commit id. `answer`: for `users` and `uses` the addresses; for `reach`, `{"answer": "yes" or "no", "chain": [addresses, consecutive equal ones once], "reached": n}`. `remainder.items`: `{"in", "line", "text", "why"}`, `in` the address of the place's definition; for `reach`, `count` is `unsettled` and `items` are `named`. `remainder.files` and `by_directory` as 6.3 (the directory that holds the file, `.` at the root; largest first, then by name). `elsewhere.by`: an object keyed by address, `local` and `outside`, in `Lists::elsewhere`'s order. `within`: the path from the root, or `null`. `files_not_covered`: `{"path", "why"}` for each file not covered of the table. `not_covered`: the two strings of 6.3, as written there.
- `notes`, exact, when they apply: `implied lists the definitions that write the name of the target's container; which of them call it is not known` (`users` of an implied member), `implied lists the members a mention of their container implies; whether it is called is not known` (`uses` with `implied` not empty), `the target's file is not covered by the dependency half` (`target_not_covered`), `only files under {path}` (`users` with a path).
- Text: the answer, one address a line (`-` alone when empty); then, when `implied` is not empty, a line `implied:` and its addresses indented by two spaces; for `reach`, `yes` and the chain joined by ` -> `, or `no`; with `--remainder`, the places as `{in}:{line}  {text}  {why}`, all of them with `--all`, else 50 and a line `… {n} more (--all)`; then the status line, last:
  - `complete`, or `{n} places not settled (--remainder lists them)` (`1 place not settled (--remainder lists it)`);
  - then, each after `; `, when not zero: for `users` and `reach`, `{m} resolved to other definitions of that name`; for `uses`, `{m} names are locals or outside the repository`; `{k} files not read` (`1 file not read`); `the target's file is not covered by the dependency half`. After `complete` the first of them is in parentheses instead, as 6.3 writes it: `complete (21 resolved to other definitions of that name)`.

- [ ] **Step 1: Failing tests** in `tests/questions.rs`, through `History` and the fake indexer:
  - For each of the three commands: a complete answer and one with a remainder, text and JSON; the JSON's key order pinned against a whole expected value.
  - `users_with_a_path`: a directory, a file, `within`, the note; a path that matches nothing exits 2 (Review Focus 5).
  - `the_remainder_is_counted_whole_and_listed_by_fifty` (Review Focus 4): 120 generated files, two a directory in 60 directories, each with one unresolved place: `count` 120, `files` 120, 50 items, 50 directories of 2 each in name order; `--all` gives all 120 and all 60; text without `--remainder` holds no place; with it, 50 and the `more` line.
  - `implied_in_both_directions`, text and JSON, with their notes.
  - `a_file_not_covered` (the stand-in that fails on a file): `files_not_covered`, the places with `file not covered`, and a target defined in it.
  - `the_second_question_runs_nothing`: two commands on one tree; the stand-in ran once; `--fresh` gives the same output.
  - `the_half_is_needed`: an always-failing stand-in: exit 1, empty stdout, the two lines of `cannot_be_had` with no way to go without.
  - `a_target_that_is_not_one`: no match, several matches, a hex prefix, a language with no indexer (Review Focus 5).
  - `the_existing_commands_are_unchanged`: nothing to write if the shared expectations of `common/mod.rs` still pass untouched; say so in the report.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement.** Document the three commands and the shape in `docs/json.md` and list them in `README.md`.
- [ ] **Step 4: Write `tests/questions_corpus.rs`,** every test ignored, on the pattern of `deps_corpus.rs` (its lock, its `blessing`, its corpus helpers): for the twelve targets listed in `tests/corpus-expected/httpx-questions.txt` (one command line a row, written by this step from the controller's list in the dispatch), the JSON of the command at `HTTPX_COMMIT` equals `tests/corpus-expected/questions/<n>.json`; blessing writes them. The builder does not run it.
- [ ] **Step 5: The task's checks.**
- [ ] **Step 6: Commit** (`cli: users, uses and reach, each with what it could not settle`).

### Task 7: `changed`, `changes`, `origin`, `copies`

**Files:**
- Create: `crates/montjoie-cli/src/history_questions.rs`
- Modify: `crates/montjoie-cli/src/main.rs`, `lineage.rs` (what it shares); `docs/json.md`, `README.md`
- Test: `crates/montjoie-cli/tests/questions.rs`

**Interfaces:**
- Consumes: Task 6's `Answer` and `status_line`; `semantic_diff`, `defs_at`, `events_at`, `language_files`.

```
montjoie changed A B [PATH] [--json]
montjoie changes TARGET [--since REV] [--at REV] [--json]
montjoie origin  TARGET [--at REV] [--json]
montjoie copies  TARGET [--at REV] [--json]
```

None of them asks for the dependency half. `TARGET` is resolved as `lineage` resolves it. In all four, `elsewhere` is empty, `implied`, `files_not_covered` and `not_covered` are `[]`, `within` is the path of `changed` or `null`.

- **`changed`** (6.3, amended): one item for each definition of `SemanticDiff`'s `added`, `removed`, `changed`, `reordered`, `moved` and `references_updated` whose address at either revision is under `PATH`, sorted by `address`: `{"address", "from", "kind", "change", "guess"}`. `kind` is the definition's, from `defs_at` at the second revision (the first for `removed`). `change`: `added`, `removed`, the `ChangedDef`'s kind, `reordered`, and for a `MovedDef` `references_updated` when its flag is true, else `moved`. `target`: `{path} {a}..{b}` as written, `{a}..{b}` without a path; `at`: the second commit. `files_not_read`: the unread files under `PATH` at either revision, each path once; `complete` when it is 0. A `PATH` that matches no file read at either revision exits 2 as in Task 6.
- **`changes`**: one item for each commit with an event of the lineage, in `events_at`'s order, events of one commit joined: `{"commit", "time", "kinds", "address", "from", "guess"}` as 6.3 says. With `--since`, without the commits that have an event in `events_at` of the same lineage at that revision. The remainder's items are the items with a `guess`; `complete` when there is none and, without `--since`, the history is not shallow.
- **`origin`**: `answer` is `{"address", "commit", "time", "kind", "copied_from", "moves": [{"commit", "time", "kind", "address", "from", "guess"}]}`: the first event, and each `renamed`, `moved` and `moved_with_parent` event since. The remainder's items are the events of the whole list that carry a guess, in `moves`' shape; `complete` when there is none and the history is not shallow.
- **`copies`**: the addresses of the other definitions at the revision whose `shape` equals the target's; no floor on size. `files_not_read`: the unread files of the tree; `complete` when 0.
- `notes`, exact:
  - `changed`: `added, removed, body_changed and identifiers_changed are changes to the definition's code; references_updated differs only by names renamed between the two revisions; moved changed nothing but its address; reordered has its members in another order`; `a module is listed when code at its top level, outside every definition, changed`; `a class or a module that only gained or lost members is not listed: its members are`; `formatting, comments and docstrings alone are not changes`.
  - `changes`: `created, body_changed and identifiers_changed are changes to the definition's code; references_updated differs only by names renamed in that commit; the other kinds change its address, its members or their order`; `a commit that only formats, comments or documents is not listed`.
  - `origin` and `changes` without `--since`, on a shallow history: `the history is shallow: the definition may be older than its first event`.
  - `copies`: `the same apart from formatting, comments and the definition's own name`.
- Text. `changed`: one line an item, `{change}  {address}`, then ` (module)` for a module, then ` (was {from})` when there is one. `changes`: `{date}  {12 hex}  {kinds joined by ", "}`, with `lineage`'s date. `origin`: `created at {address}` (or the first event's kind) with its date and commit, then one line a move. `copies`: one address a line. Each ends with the status line; a guess is shown as `lineage` shows it.

- [ ] **Step 1: Failing tests:**
  - `changed_names_what_each_item_is_and_how_it_changed`: one history with a definition for each of the seven values of `change`, a module among them (top-level code changed), a member of a nested class, one whose address changed with its content (`from` beside `body_changed`), one moved with only renamed names (`references_updated` with `from`), and a class that only gained a member (not listed; the member is). JSON whole, and text.
  - `changed_under_a_path_takes_either_address`: a path that holds only the first address of a move; a path that matches nothing exits 2.
  - `changed_with_an_unread_file_is_not_complete`.
  - `changes_is_by_commit_with_its_kinds`: a commit with two events is one item with both kinds; a commit that only moved the file is listed with `moved_with_parent`; `--since` leaves out the commits before; a guessed step is in the remainder and the answer is not complete.
  - `origin_gives_the_first_event_and_each_move`: created under another name in another file, renamed, moved; `copied_from` for a copy.
  - `a_shallow_history_is_not_complete` for `origin` and for `changes` without `--since`, with the note.
  - `copies_are_by_shape_with_no_floor`: two three-line functions that differ by name, formatting and a comment are copies of each other; one that differs by a value is not; the target is not in its own answer.
- [ ] **Step 2: Run; they fail.**
- [ ] **Step 3: Implement,** and document the four commands in `docs/json.md` and `README.md`.
- [ ] **Step 4: The task's checks.**
- [ ] **Step 5: Commit** (`cli: changed, changes, origin and copies in the answer's shape`).

---

## After the tasks

Done by the controller, not by a builder:

1. The whole-branch review, on the most capable model.
2. The code is frozen and tagged. Then, once, with the real indexer from the copy `setup` installed in `spikes/2026-12-setup/home/`, from stores under `target/`:
   - the twelve httpx answers are blessed and read against the measured answer files of `target/qlists/answers/`; every difference from the spike's answer is listed and explained;
   - bars 1 and 2 of section 8 on the four keys;
   - reported: the share complete, the sizes of the lists, the `carried` places, and the time of a first and of a second question on httpx, the 582-file Django project and Django;
   - bar 3, by the session that runs the model arms, on tokens, with each arm's minutes reported.
3. `docs/plans/2026-12-05-question-commands-outcome.md`, an entry in `docs/decisions.md`, and the design amended by the rulings below that stood.

## Rulings made in this plan

Each is the planner's, where the design is silent or its words do not survive the code; the owner sees them with the plan.

1. **The three dependency commands run the indexer when nothing is stored,** as `diff` does, and fail when the half cannot be had. Cost if wrong: a first question on a large tree takes minutes without having been asked to.
2. **A file left unread makes `changed` and `copies` incomplete too.** The design's table says "always complete"; its section 6.2 says no answer is complete when a file was left unread, and its first anti-goal is a wrong "complete". Cost if wrong: in a project that ignores files, these two say `1 file not read` where the design promised `complete`.
3. **`copies` is by equal `shape`, with no floor on size.** `dupes` reports no family under 20 items, and an exam's key holds copies smaller than that. Cost if wrong: `copies` and `dupes` can disagree about a small definition.
4. **A "no" from `reach` is complete only when no name on the way is unsettled,** not merely when none is spelled like the target: an unsettled name may lead to a definition that reaches it. Cost if wrong: few "no" answers are marked complete.
5. **A name an import gives the target counts only for a top-level definition** (the target, or the class of a constructor), as measured. Cost if wrong: a method imported under another name is missed, which the language does not allow.
6. **A hex prefix is not a target of `users`, `uses` and `reach`:** the target is found in the kept table, which holds addresses and no hashes, so that a second question reads nothing else. Cost if wrong: one must `show` the prefix first.
7. **The dependency file's version moves to 3,** by its own rule, and the positions stored are dropped once: the indexer runs again on the next use of each tree. Cost if wrong: minutes, once a tree.
