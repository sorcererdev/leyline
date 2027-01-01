# Part 4, stage A: grammars from the monorepo's core. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** No grammar is compiled into Leyline; each comes from `sorcerer-core` through a
port, and no identity moves.

**Architecture:** A language's data (`Language`) stays a pure lookup. A language ready
to parse (`Ready`) is had only through the port `Grammars`, which use cases take as a
type parameter. One adapter in leyline-lang names `sorcerer_core`. The work goes crate by
crate from the inside out; until the last crate is done, an adapter that hands out the
compiled-in grammars stands in, and a `Language` still turns into its `Ready` by itself.

**Tech Stack:** Rust 1.98.1, edition 2024; `sorcerer-core` `=0.17.1`; `tree-sitter` 0.25.

**Spec:** `docs/design/2026-12-31-monorepo-rules-part4-languages.md`

## Global Constraints

- No hash, recorded answer or expected file changes. `crates/leyline-lang/tests/pinned_hashes.rs`,
  every `.snap` file and everything under `crates/leyline-cli/tests/corpus-expected/` stay
  byte for byte as they are.
- No test and no builder touches the network. A builder never runs
  `scripts/test-grammars.sh`, `scripts/fetch-corpora.sh`, `npm`, or `leyline setup`. The
  controller runs the script; the folder is `<shared target folder>/test-grammars`.
- Every cargo command runs with `CARGO_TARGET_DIR` set to the shared target folder the
  controller names, never into the worktree's own `target/`. From task 2 on,
  `LEYLINE_GRAMMARS` is set to `<shared target folder>/test-grammars` as well.
- A run counts only when it compiled this worktree's code: clean the ten crates in that
  profile first (`cargo clean -p sorcerer-leyline -p sorcerer-leyline-city
  -p sorcerer-leyline-history -p sorcerer-leyline-deps -p sorcerer-leyline-store
  -p sorcerer-leyline-lang -p sorcerer-leyline-dupes -p sorcerer-leyline-testkit
  -p sorcerer-leyline-platform -p sorcerer-leyline-record`).
- The five checks pass at every commit: `scripts/check-language-neutral.sh`,
  `check-mod-rs.sh`, `check-platform.sh`, `check-layers.sh`, `check-layers-test.sh`. So do
  `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
- No language is named in any file under `crates/*/src` except
  `crates/leyline-lang/src/domain/registry.rs`. Tests under `crates/*/tests` may name one.
- `sorcerer_core` is named only in `crates/leyline-lang/src/adapters/` and in the testkit's
  grammar program.
- A `mod.rs` holds only `mod` and `use` lines. No function is over 100 lines.
- A test file changes only where it gets a language or where a signature it calls gained
  the port. Each task's report lists the kinds of change it made to test files.
- Every commit is signed off by hand: a `Signed-off-by:` line with the configured
  name and email, then the builder's own co-author line. No `-s`.
- Never: `git stash`, `reset`, `checkout`, `restore`, `clean`, `rebase`, `revert`, `push`,
  or an amended commit.
- Public names of leyline-lang that do not have to change keep their names.

## Review Focus

1. **A repository's own language folder.** A repository with `.sorcerer/languages/<name>/`
   in it must not change which grammar Leyline loads. Test in task 8.
2. **A grammar that is not in the folder.** With `LEYLINE_GRAMMARS` naming an empty
   folder, every command that parses fails with a message naming the folder and the
   language, exits as for a store that cannot be opened, and writes nothing to the
   store; `doctor` and `--help` still answer. Tests in tasks 8 and 9.
3. **Many threads asking at once.** Eight threads asking for the same language get the
   same `&'static Ready`. Test in task 3 (compiled-in) and again in task 8.
4. **A language that is never parsed.** A use case on a repository of one language makes
   only that language ready. Test in each of tasks 4 to 7, counting what the port was
   asked.
5. **A language's data without its grammar.** `all`, `by_name`, `for_path`,
   `data_fingerprint`, `deps_toml`, `setup_toml` and `test_paths` answer with no grammar
   on the machine. Test in task 8, in the empty folder.

---

### Task 1: The parsing library at 0.25

**Files:**
- Modify: `crates/leyline-lang/Cargo.toml` (`tree-sitter = "0.25"`), `Cargo.lock`
- Modify: files of `crates/leyline-lang/src/domain/` only where 0.25 has another name

**Interfaces:**
- Produces: nothing new. Every public signature stays.

- [ ] **Step 1:** Change the requirement and build. The grammar crates stay; each works
  with 0.25 through `tree-sitter-language`.
- [ ] **Step 2:** Fix what does not compile, by the 0.25 source in the cargo registry. No
  behaviour is rewritten: if a call Leyline makes has no equal in 0.25, stop and report
  BLOCKED with the call.
- [ ] **Step 3:** `languages/*/SOURCES`: each `Crate used:` line says 0.25.
- [ ] **Step 4:** Run the whole suite with `LEYLINE_REQUIRE_TOOLS=1`. Expected: the counts
  of the baseline the controller gives, none failed. A failing test is reported with its
  output and is not edited.
- [ ] **Step 5:** Commit.

### Task 2: The script that builds the tests' grammars

**Files:**
- Create: `crates/leyline-testkit/src/bin/leyline-test-grammars.rs`
- Create: `scripts/test-grammars.sh`, `.cargo/config.toml`
- Create: `crates/leyline-testkit/tests/grammar_pins.rs`
- Modify: `crates/leyline-testkit/Cargo.toml` (`sorcerer-core = "=0.17.1"`), `Cargo.lock`
- Modify: `languages/{json,markdown,toml,rust}/SOURCES`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces: the program `leyline-test-grammars OUT_DIR`; the folder layout is the core's
  cache layout (`GrammarCache::at(OUT_DIR)`), so `library_path` finds each library.

- [ ] **Step 1: The pin test, failing.** `every_language_is_shipped_by_the_core`: for each
  name in `sorcerer_leyline_lang::all()`, `Languages::assemble(<an empty temporary
  folder>, &[])` has it, and its grammar is `GrammarSource::Git`.
  `each_sources_file_names_the_cores_revision`: the 40 hex digits after `revision ` in
  `languages/<name>/SOURCES` equal the core's `rev`. It fails for json, markdown and toml
  (no revision written) and for rust (`e2bee853…` against the core's `77a37472…`).
- [ ] **Step 2:** Write the revision into the three files, from the core's pins. For rust,
  write the core's revision and one line saying the crate was published from `e2bee853…`,
  which is not in the grammar's repository, and that the tag `v0.24.2` is used. The test
  passes.
- [ ] **Step 3: The program.** For each of Leyline's languages in name order: the core's
  shipped language of that name, then
  `sorcerer_core::adapters::grammar::load(&GrammarCache::at(out), name, &language.grammar, language.grammar_origin())`.
  It prints one line a language, `python: built with cc` or `python: there`, from the
  `GrammarObtained` it gets back, and exits 1 naming the first that failed. It names no
  language itself.
- [ ] **Step 4: The script.** `scripts/test-grammars.sh`: `set -euo pipefail`, `cd` to the
  repository, then `cargo run -q -p sorcerer-leyline-testkit --bin leyline-test-grammars --
  "${CARGO_TARGET_DIR:-target}/test-grammars"`. Its header says it is the second thing in
  the project that uses the network, what it needs (git, a C compiler), and when to run
  it again (when the core's version changes).
- [ ] **Step 5:** `.cargo/config.toml`: `[env] LEYLINE_GRAMMARS = { value =
  "target/test-grammars", relative = true }`. A variable already set wins.
- [ ] **Step 6: CI.** In each job that runs tests, before the first cargo test: an
  `actions/cache@v4` step on `target/test-grammars` keyed on the runner's system and the
  hash of `Cargo.lock`, then `scripts/test-grammars.sh` under `bash`.
- [ ] **Step 7:** Do not run the script. Build the program
  (`cargo build -p sorcerer-leyline-testkit --bin leyline-test-grammars`), run the suite,
  report the count of packages `Cargo.lock` gained, and commit.

### Task 3: leyline-lang: a language's data, a language ready, the port

**Files:**
- Create: `crates/leyline-lang/src/domain/ready.rs`, `src/ports/mod.rs`,
  `src/ports/grammars.rs`, `src/adapters/mod.rs`, `src/adapters/compiled_in.rs`,
  `src/adapters/testing.rs`
- Modify: `crates/leyline-lang/src/domain/registry.rs`, `extract.rs`, `parsed.rs`,
  `normalize.rs`, `rules.rs`, `attach.rs`, `names.rs`, `renames.rs`, `lib.rs`, `Cargo.toml`
- Modify: `crates/leyline-lang/tests/*.rs`, `docs/layers.md`

**Interfaces:**
- Produces, in `domain`:
  - `pub struct Language`: name, config, file patterns, fingerprint, `deps`, `setup`,
    `setup_files`, test paths, and the texts of `tags.scm` and `likeness.toml`. No
    grammar. `all`, `by_name`, `for_path` and its public methods keep their signatures.
  - `pub struct Ready`, with `impl Deref for Ready { type Target = Language }`. It holds
    the grammar, the compiled tags query, the attach rules, the checked likeness, and the
    cache of compiled queries. `check_query`, `with_likeness` and `queries_compiled` move
    to it.
  - `pub fn parse_file<'s>(lang: &'s Ready, source: &'s [u8], budget: Budget)`,
    `analyze(lang: &Ready, …)`, `analyze_within(lang: &Ready, …)`: as today but for the
    type. Every other public function that parses takes `&Ready`; one that reads only
    data keeps `&Language`.
  - `pub fn for_test(name: &'static str, grammar_of: &Ready, config_toml: &str, tags_scm: &str) -> Ready`.
- Produces, in `ports::grammars`:
  - `pub trait Grammars: Sync { fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar>; }`
  - `pub struct NoGrammar { pub language: &'static str, pub why: String }`, with `Display`
    (`the <language> grammar could not be had: <why>`) and `std::error::Error`.
- Produces, in `adapters`:
  - `pub struct CompiledIn;` implementing `Grammars` with the grammar crates. One `Ready` a
    language for the process, whichever thread asks first.
  - `#[doc(hidden)] pub mod testing` with `pub fn grammars() -> &'static impl Grammars`
    and `pub fn ready(name: &str) -> &'static Ready` (panics on a name that is not
    registered). In this task both use `CompiledIn`.
- Transitional, removed in task 8:
  - A cargo feature `strict`, off by default.
  - `#[cfg(not(feature = "strict"))] impl Deref for Language { type Target = Ready }`,
    giving the `CompiledIn` one, so crates not yet moved compile as they are.
  - The grammar constants stay in `registry.rs` behind a `pub(crate)` function the
    compiled-in adapter calls: no other file may name a language.
  - If the two `Deref`s together cannot be made to compile cleanly, stop and report
    DONE_WITH_CONCERNS with what failed; do not invent another transition.

- [ ] **Step 1: Tests first**, in `crates/leyline-lang/tests/ready.rs`:
  `a_language_has_its_data_without_a_grammar` (construct nothing ready; `for_path`,
  `data_fingerprint`, `test_paths` answer); `each_language_can_be_made_ready` (all nine,
  through `testing::grammars()`); `eight_threads_get_one_ready_language` (pointer
  equality); `the_fingerprint_is_the_one_it_was` (each language's `data_fingerprint`
  equals the value at the task's base, written into the test as hex).
- [ ] **Step 2:** Split the type. What `build` checked against the grammar is checked when
  a `Ready` is made; a failure is still a panic that names the file.
- [ ] **Step 3:** The port, the adapter, the testing module, the feature, the transitional
  `Deref`.
- [ ] **Step 4:** Move the crate's own tests: unit tests get a `Ready` from
  `adapters::testing`, integration tests from `sorcerer_leyline_lang::adapters::testing`.
- [ ] **Step 5:** `scripts/layered-crates.txt` needs no change; `docs/layers.md` says what
  lang's three layers hold.
- [ ] **Step 6:** `cargo check -p sorcerer-leyline-lang --all-targets --features strict`
  passes. The whole suite passes without the feature. Commit.

### Tasks 4 to 7: the crates that parse, from the inside out

The same work in each. The order: **4** history, with store; **5** deps and dupes;
**6** record and city; **7** the command line.

**Files:** the crate's `src/` and `tests/`, and the call sites in outer crates that a
changed signature breaks.

**Interfaces:**
- Consumes: `Grammars`, `NoGrammar`, `Ready`, `adapters::testing` from task 3.
- Produces: every use case of the crate that parses, or that calls one that does, takes
  `grammars: &G` with `G: Grammars`, after its other ports. Domain code that parses
  takes `&Ready` values where its caller knows the languages, and `&G` where it finds
  them file by file. The crate's error type gains what carries a `NoGrammar` with its
  message unchanged.
- An outer crate not yet moved passes `&CompiledIn` at each call it must fix. Task 7
  replaces every `CompiledIn` in the command line with one value made where the
  command line wires its use cases, handed down.

- [ ] **Step 1:** A test in the crate's `tests/` with a `Grammars` of the test's own that
  counts what it is asked and hands on to `testing::grammars()`: one use case run on a
  folder or repository of one language asks for that language and no other.
- [ ] **Step 2:** Thread the port. A lookup that only asks whether a path is a code file
  keeps `for_path`.
- [ ] **Step 3:** Move the crate's tests to `testing::ready` and `testing::grammars`.
- [ ] **Step 4:** `cargo check -p <the crate> --all-targets --features
  sorcerer-leyline-lang/strict` passes for each crate of the task. The whole suite
  passes without the feature. Commit, one commit a crate.

Task 7 also: `cargo check --workspace --all-targets --features
sorcerer-leyline-lang/strict` passes, and no `CompiledIn` is named outside leyline-lang.

### Task 8: The core's adapter; the grammar crates go

**Files:**
- Create: `crates/leyline-lang/src/adapters/core_grammars.rs`,
  `crates/leyline-lang/tests/core_grammars.rs`
- Delete: `crates/leyline-lang/src/adapters/compiled_in.rs`
- Modify: `crates/leyline-lang/Cargo.toml` (the eight grammar crates and the feature go;
  `sorcerer-core = "=0.17.1"` comes), `registry.rs`, `adapters/testing.rs`,
  `crates/leyline-cli/src/adapters/` (the one place the adapter is made),
  `scripts/check-layers.sh`, `scripts/check-layers-test.sh`

**Interfaces:**
- Produces: `pub struct CoreGrammars` implementing `Grammars`, and
  - `pub fn from_environment(var: &dyn Fn(&str) -> Option<OsString>, note: Box<dyn Fn(&str) + Send + Sync>) -> CoreGrammars`:
    `LEYLINE_GRAMMARS` set and not empty gives the folder mode, else the user's cache.
  - `pub fn in_folder(dir: PathBuf) -> CoreGrammars`: loads only a library that is
    there; `NoGrammar.why` is `<dir> has no <language> grammar`.
  - `pub fn state(&self, language: &Language) -> GrammarState`, with
    `pub enum GrammarState { There(PathBuf), NotThere(PathBuf) }`: asks
    `library_path` and the disk, fetches nothing. Task 9 uses it.
- In the user's cache mode, when `library_path` is not on the disk, `note` is called
  once with the language's name before the core is asked.
- The shipped languages come from `Languages::assemble` over a folder the adapter makes
  empty, never the repository.
- `adapters::testing::grammars()` is `in_folder` of `LEYLINE_GRAMMARS`, and panics naming
  `scripts/test-grammars.sh` when the variable is unset or the folder is not there.

- [ ] **Step 1: Tests**, in `core_grammars.rs`, all in folder mode:
  `a_library_in_the_folder_is_loaded`; `an_empty_folder_fails_and_names_itself` (and
  nothing is written into it); `data_answers_with_no_grammar` (Review Focus 5);
  `eight_threads_get_one_ready_language`;
  `the_variable_chooses_the_folder` (the pure choice in `from_environment`).
- [ ] **Step 2:** The adapter. `load` from the core, never `Languages::load`: Leyline
  compiles its own queries.
- [ ] **Step 3:** The command line makes one `CoreGrammars::from_environment`, with a note
  that writes `leyline: fetching the <language> grammar (first use on this machine)` to
  stderr.
- [ ] **Step 4:** Remove `CompiledIn`, the transitional `Deref`, the feature, the grammar
  crates and the constants in `registry.rs`. `registry.rs` stays the only file with
  language names.
- [ ] **Step 5: The layer check.** `sorcerer_core::adapters` is refused in `domain/`,
  `ports/` and `usecases/`; `check-layers-test.sh` gains a case that must be refused and
  one that must pass.
- [ ] **Step 6:** In `crates/leyline-cli/tests/`, one test: with `LEYLINE_GRAMMARS` naming
  an empty folder, `defs`, `index` and `diff` on a small repository exit as for a store
  that cannot be opened, name the folder and the language on stderr, print nothing on
  stdout, and leave no store behind; `doctor` and `--help` exit 0. A second test: in a
  repository that holds `.sorcerer/languages/<name>/language.toml` with another pin,
  `defs` answers as without it and the grammar folder is byte for byte as before
  (Review Focus 1).
- [ ] **Step 7:** The whole suite, the five checks. Commit.

### Task 9: `doctor` says which grammars are there

**Files:**
- Modify: `crates/leyline-cli/src/usecases/doctor.rs`, `src/cli/doctor.rs`, the port and
  adapter `doctor` reads the machine through, `crates/leyline-cli/tests/` (doctor's tests)

**Interfaces:**
- Consumes: `CoreGrammars::state` from task 8.
- Produces: for each language, in name order, after its indexer lines: text
  `grammar: there (<path>)` or `grammar: not on this machine (fetched at first use)`,
  or with the variable set `grammar: not in <folder>`; in JSON a `grammar` object with
  `state` (`there` or `absent`) and `path`.

- [ ] **Step 1:** Tests: both states in text and JSON, with a folder that has one
  language's library and lacks another's. `doctor` fetches nothing: the folder is
  byte for byte as before.
- [ ] **Step 2:** Implement. The use case builds no text.
- [ ] **Step 3:** The suite. Commit.

### Task 10: CI's real fetch, and the documents

**Files:**
- Modify: `.github/workflows/ci.yml`, `README.md`, `NOTICE`, `languages/*/SOURCES`,
  `docs/layers.md`, `docs/decisions.md`
- Delete: `languages/python/LICENSE-tree-sitter-python`, if nothing in the tree is still
  that grammar's

- [ ] **Step 1: CI.** In the `corpus` job and in each `deps-real` job, after the release
  build: with `LEYLINE_GRAMMARS` empty and the home and cache variables naming a fresh
  folder, run `leyline defs` on one file of this repository. The step fails unless the
  exit is 0, stderr has the fetching line, and a second run has no such line.
- [ ] **Step 2: `NOTICE`.** The grammars' lines go; the queries' lines stay. Check each
  line left against `languages/*/SOURCES` and the files in the tree.
- [ ] **Step 3: `SOURCES`.** Each `Crate used:` line becomes `Loaded from:` the core's
  pin, by `sorcerer-core` 0.17.1.
- [ ] **Step 4: `README.md`.** What a first run needs; where the cache is on each system;
  `LEYLINE_GRAMMARS`; `scripts/test-grammars.sh` before the first `cargo test`.
- [ ] **Step 5: `docs/layers.md` and `docs/decisions.md`.** lang's three layers; the
  owner's two decisions of 31 December 2026; that a grammar library is trusted as the
  design says.
- [ ] **Step 6:** The five checks. Commit.

## What the controller does between tasks

- Before task 1: the baseline at the branch's base (the counts, the two recordings, the
  speed table).
- After task 1: the two recordings against the baseline.
- After task 2: run `scripts/test-grammars.sh`; compare `parser.c` and `scanner.c` of
  each fetched source with the crate's copy in the cargo registry; push the branch and
  read CI on the three systems.
- After task 8: the recordings and the speed table with the folder; the suite with the
  folder moved away (it must fail naming the script and open no connection).
- At the end: the whole-branch review, the proofs of the design, the outcome.
