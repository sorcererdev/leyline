# Meeting the monorepo's rules, part 3: layers. Stage B, the command-line crate. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The command-line crate is laid out in the five layer directories, each command
is a use case that returns data and a command-line file that renders it, the check reads
all seven crates, and no answer, no test file and no speed has moved.

**Architecture:** The package gains a library beside the program, and `main.rs` becomes
one call into `cli/`. Each command's `run` is cut in three: the command-line file parses
and prints, the use case takes a request and ports and returns a report, the adapters
open the repository and the stores and do the disk work. What a use case says on stderr
while it works goes through a port, called where the line is written today, so the order
of everything a user can observe is kept. `city --watch` becomes an inbound adapter that
calls the use case `city` calls.

**Tech stack:** Rust 1.98.1 (pinned), cargo, bash and perl for the check, GitHub
Actions. No new crate from crates.io.

**Spec:** `docs/design/2026-12-25-monorepo-rules-part3-layers.md`. Stage A's outcome,
`docs/plans/2026-12-25-monorepo-rules-part3-layers-stage-a-outcome.md`, holds the names
stage A made and the list its first task here takes.

## What is there today

At `main` `e6ea841`. The crate is one program of 32 source files and 13,596 lines of
code before the test modules, with no library.

- `main.rs` (1,036 lines) holds the arguments (`Cli`, `Command`), the dispatch, `Failure`
  (an exit code and a message that is already text), and `Env`: the repository as the
  concrete `Repo`, the options, the store's path and `quiet`. Every command takes `&Env`
  or `&mut Env` and returns `Result<String, Failure>`.
- One `run` a command resolves the revisions, opens the store, indexes what is missing,
  finds the answer and builds the text or the JSON.
- 16 lines are written to stderr from inside that work, in seven files: the working
  folder's two, the tree indexed, the history indexed (two), no file matching a path
  (two places), the indexer starting, starting again and ending (six in `deps.rs`, two
  of them from closures the dependency crate calls while the indexer runs), a missing
  half in `question/through.rs`, and `rename`'s two timings. `city --watch` writes two
  more of its own.
- About forty places make a `Failure` from words, and every library error becomes one
  through one `From`.
- JSON shapes are used as data between files: `DepLanguageJson` is read by `city.rs` and
  by the text of `diff`; `Answer` is built while finding and holds sentences (`notes`)
  that are part of the JSON a user reads.
- No file under `crates/leyline-cli/tests` names the crate's source: the tests run the
  built program.

## Global constraints

- **No answer moves.** Not one byte of any command's stdout or stderr, and no exit
  code.
- **The order of what can be observed is today's.** For each command: each failure that
  can end it, each stderr line, each file made (the store, the dependency file, a page,
  an edited file), in the order they come today. A step is not moved across another
  that can be observed. A task's first step writes that order down from today's `run`;
  its report carries the list, and the review checks the cut against it.
- **No test file changes.** `git diff main --diff-filter=MDR --stat -- 'crates/*/tests/*'`
  prints nothing at every commit of this stage. A test module inside a source file moves
  with the code it tests; where a cut separates a test from a private function it calls,
  the test goes with the function, or the function becomes `pub(crate)`. No test is
  removed, ignored or loosened. A new test is a new file under a crate's `tests/`, or a
  new function in a source file's own test module.
- **The six library crates change only where a task names it** (Task 1's list, a method
  a use case needs on the git port, `ScratchWorkplace` made public). Each such change is
  in the task's report. Every name their `lib.rs` exports stays, with its signature.
- **The layers** (the spec has the table): `domain` uses nothing else of the crate and
  reaches no file, process, environment, network, clock or terminal; `ports` uses
  `domain`; `usecases` uses `domain` and `ports` and reaches none of those either;
  `adapters` uses anything but `cli`; `cli` uses anything.
- **A use case** is one module under `usecases/`: a request type, one public function
  named for what it does, its steps private below it. It takes its ports as type
  parameters, the repository first (`<R, S, …>`), and returns a report type of the
  domain or an error of `src/error.rs`. It holds no sentence, no `format!` of a line for
  a person, no `*Json` type and no `serde_json`. Its request names the data wanted,
  never the format: where today a step is done only for the text (the names of a
  lineage's renames), the request says whether that data is wanted.
- **What is text.** The command line (`cli/`) holds every table, line and status line,
  every JSON shape (`*Json`), and the words and exit code of every failure. The domain
  may keep a sentence only where it is a value inside an answer as its JSON carries it
  today (a question's `notes`, a rename's `reason`, what a check expected and found).
  See "Calls made in this plan".
- **An inner layer names things by a layer's path:** after `crate::` or
  `sorcerer_leyline_…::` comes a layer the file may use, or `error`, `budget`, `tuning`.
  So an inner file never names `Repo`, `SqliteStore`, `SqliteDepsStore`, `Folder::read`,
  the root `deps_at` and the three beside it, `find`, or the platform crate.
- **The library exports one name,** `sorcerer_leyline::cli::main`. The five layer
  modules are `pub`; every item in them is `pub(crate)` or narrower, so the compiler
  still says when nothing calls a function.
- **A moved file is not rewritten.** A commit that moves files changes only where they
  are, the `mod` lines and the paths. A cut comes in later commits of the same task.
  What this stage writes new follows the ten rules in the spec under "How the code
  reads".
- A `mod.rs` holds only `mod` and `use` lines. No function is longer than 100 lines.
  No language name in any file under `crates/*/src` except the lang crate's
  `domain/registry.rs`. Platform code only in the platform crate.
- **Until Task 17 the crate is `pending` on the list.** A command not yet cut keeps its
  file at the root of `src/`, declared in `lib.rs`. From Task 2 on, each task runs the
  check with `leyline-cli` set to `layered` for that run only: the only refusals allowed
  are `is not in a layer directory` for the root files not yet cut. A `may not use` line
  fails the task.
- The gates hold at every commit: `cargo fmt --all --check`;
  `cargo clippy --offline --workspace --all-targets -- -D warnings`;
  `scripts/check-language-neutral.sh`; `scripts/check-mod-rs.sh`;
  `scripts/check-platform.sh`; `scripts/check-layers.sh`;
  `scripts/check-layers-test.sh`;
  `LEYLINE_REQUIRE_TOOLS=1 cargo test --offline --workspace --no-fail-fast`.
- **A run counts only if it compiled the change.** Before a run whose count goes in a
  report:
  `cargo clean --offline -p sorcerer-leyline -p sorcerer-leyline-city -p sorcerer-leyline-history -p sorcerer-leyline-deps -p sorcerer-leyline-store -p sorcerer-leyline-lang -p sorcerer-leyline-dupes -p sorcerer-leyline-testkit -p sorcerer-leyline-platform`,
  and the run's output shows `Compiling sorcerer-leyline`. On the development machine
  the suite is 2,276 passed, 0 failed, 66 ignored, plus the tests this plan adds.
- **A command's proof of bytes,** in each task that cuts one: the suite; the command's
  own test files run three times; and the recording.
  `scripts/record-answers.sh <release program> <main checkout>/target/corpora OUT`,
  without `--with-indexer`, into a new folder under the main checkout's `target/`, then
  `diff -r` against `<main checkout>/target/recordings/stage-b-ref` prints nothing.
- Cargo runs with `CARGO_TARGET_DIR=<the main checkout>/target`, never into the
  worktree's own `target/`.
- A builder runs no installer, no `npm`, no `npx`, never `leyline setup`, nothing on the
  network, and never the real indexer. A builder never pushes and never uses
  `git stash`, `git reset`, `git clean`, `git rebase`, `git revert`, `git restore` or a
  checkout of another branch or file.
- Every commit ends with the owner's `Signed-off-by` line, then the co-author line, both
  written by hand.
- No personal name and no home path in any committed file.

## Review focus

Each line has its test or its proof in the task named.

1. **A line on stderr that changes place when a command fails.** Today `show` of a
   target that is not there says the tree was indexed and then fails; `changes` with a
   `--since` that is not there fails after the history line. A step moved across the
   use case's edge reorders them and no existing test may notice. Task 2 adds
   `crates/leyline-cli/tests/order.rs`, which pins the whole stderr of seven failing
   commands before anything is cut.
2. **A dependency file made where none was.** It is opened at first need today, so
   `defs`, `lineage`, `dupes` and `changed` leave no dependency file beside a new store.
   A store handed to a use case already open would make it. Pinned in `order.rs`
   (Task 2); the port keeps the opening late (Task 5).
3. **Work done for one format now done for both.** The names of a lineage's renames are
   looked up only for the text; a use case that always looks them up makes the JSON
   slower and gives it a failure it did not have. The request says what is wanted
   (Task 7).
4. **`city --watch` writing a command's lines.** The watch says only that the indexer
   started and ended. Its answers go through the same use case with the watch's own
   implementation of the port; `crates/leyline-cli/tests/live.rs` holds the tests, and
   Task 13 runs them three times.
5. **`setup` holding its lines back.** Each line is out, and flushed, before the step it
   describes, and a reader that closes stdout ends the command quietly. The lines go
   through a port; Task 16 adds a test that a line the installer says has reached the
   port before the installer returns.
6. **A rename half written.** The write prepares every file, checks every file again,
   then places them, and puts back what it placed when a move fails. It goes behind the
   port as one call, whole and unsplit (Task 14); the tests of `tests/rename.rs` that
   break a write midway run three times.
7. **A function nothing calls any more.** A cut leaves helpers behind, and a library's
   public items are never reported as unused. Items are `pub(crate)` (the constraint
   above); Task 17 builds with `-D dead_code` on the crate and reads the result.

## For the one who runs the build

Not a builder's work; written here so that the order is one list.

- Before Task 1: build the release program at `main` in the main checkout and record it
  without the indexer into `target/recordings/stage-b-ref` (the builders' reference).
  The reference with the indexer is stage A's last recording, of the same code. The
  speed table's "before" is stage A's "now" column.
- CI rounds (push `layers`, one watcher, read once): after Tasks 2, 6, 10, 13, 16
  and 18.
- With the real indexer, after Tasks 5, 6, 9, 10, 11, 12 and 15: the recording with
  `--with-indexer`, compared with the reference.
- After Task 5: `index --deps` on httpx, the release programs of `main` and the branch
  turn about, four runs each. After Task 13: a save to its answer on Django.
- After Task 18: the recordings compared, the speed table, a release build of all
  targets read for warnings, CI's corpus job run locally, then the whole-branch review,
  the outcome document and the section of `docs/decisions.md`.

---

### Task 1: What stage A left

**Files:**
- Modify: `scripts/check-layers.sh`, `scripts/check-layers-test.sh`, `docs/layers.md`,
  `scripts/record-answers.sh`
- Modify: `crates/leyline-deps/src/domain/tree.rs` (the doc comment of `Ran.exported`)
- Modify: the ten functions of the history crate that take `<S, R>`:
  `index_history`, `index_folder_step`, `semantic_diff`, `lineages_at`, `file_lineages`,
  `events_at`, `names_at`, `index_tree`, `defs_at`, `language_files`
- Modify: `crates/leyline-history/src/usecases/syntactic.rs`,
  `crates/leyline-history/src/adapters/folder.rs` and a domain file for `claimed`,
  `crates/leyline-lang/src/domain/normalize.rs`, `crates/leyline-lang/src/domain/renames.rs`
- Modify, a doc line each: `leyline-lang/src/domain/config.rs:209`,
  `leyline-city/src/domain/describe.rs:284`, `leyline-store/src/adapters/sqlite_deps.rs:61`,
  `leyline-store/src/domain/lineage.rs:128`, `leyline-history/src/adapters/folder.rs:221`,
  `leyline-history/src/usecases/index_history/index.rs:116`,
  `leyline-deps/src/adapters/runner.rs:317`, `leyline-deps/src/adapters/testing.rs:63`
  and `:179`, `leyline-deps/src/domain/index.rs:155`

**Interfaces:**
- Produces: the repository is the first type parameter everywhere (`<R, S>`). No caller
  names a type parameter, so no caller changes.

- [ ] **Step 1: The check's cut-off.** Add two cases to `scripts/check-layers-test.sh`:
  after `#[cfg(test)]`, the line `mod tests; // see {` does not stop the reading (a
  refused name below it is refused); `mod tests { // x` still does. Run it: the first
  fails. Correct `scripts/check-layers.sh` (the `{` is looked for before any `//` on the
  line), run both (153 cases), and correct the sentence of `docs/layers.md` under "What
  it cannot see".
- [ ] **Step 2: `Ran.exported`.** Its doc comment says what it holds after an export
  that failed partway: the paths accepted up to the failing one.
- [ ] **Step 3: The order of type parameters** on the ten functions.
- [ ] **Step 4: The smaller notes.** The ten doc lines wrapped to 100 columns. In
  `usecases/syntactic.rs` the two unrelated type parameters named `R` get two names.
  The doc links of the two lang files go by layer paths. `claimed` moves to the
  history crate's domain. The recording script's path replacement also matches a path
  followed by a colon, a quote or a space; record twice and compare with
  `stage-b-ref` to show nothing recorded today changed.
- [ ] **Step 5: Run** the gates and the suite. Not done, by ruling 25 of stage A: a
  tighter bound on the readers made in `repository_port.rs`.
- [ ] **Step 6: Commit,** one commit a step.

### Task 2: The library, and the order pinned

**Files:**
- Create: `crates/leyline-cli/tests/order.rs`
- Create: `crates/leyline-cli/src/lib.rs`, `src/cli/mod.rs`, `src/cli/args.rs` (`Cli`,
  `Command`, `QuestionArgs`, `parse_budget`), `src/cli/run.rs` (`main`, the dispatch,
  the write of stdout, the stop handler), `src/cli/failure.rs` (`Failure`),
  `src/adapters/mod.rs`, `src/adapters/env.rs` (`Env`, `Indexed`, `load`, the ignore
  file, `resolved`, `engine_made`), `src/domain/mod.rs`, `src/domain/folder_keys.rs`
  (`FolderKeys`, `WORKTREE`), `src/ports/mod.rs`, `src/usecases/mod.rs`
- Move: `render.rs` to `src/cli/render.rs`
- Modify: `crates/leyline-cli/Cargo.toml` (a `[lib]` beside the `[[bin]]`),
  `src/main.rs` (the one call), the fifteen command files (paths only)

**Interfaces:**
- Produces: `sorcerer_leyline::cli::main() -> std::process::ExitCode`. `src/main.rs` is
  `fn main() -> std::process::ExitCode { sorcerer_leyline::cli::main() }`.
- Produces: `crate::cli::failure::Failure`, `crate::adapters::env::Env`,
  `crate::domain::folder_keys::{FolderKeys, WORKTREE}`, `crate::cli::render::…`, each as
  it is today. The command files stay at the root of `src/`, declared in `lib.rs`, and
  still take `Env` and return `Failure`.

- [ ] **Step 1: Write `tests/order.rs`,** which runs the built program on a small
  repository made with the testkit and compares the whole of stderr, and the files
  beside the store, with what `main` gives. Each expectation is read from a run of
  `main`'s program, not from this list; where the two differ, the run is right and the
  report says so:
  - `show nosuch`: the indexed line, then the failure, exit code 2;
  - `lineage nosuch`: the history line, then the failure;
  - `defs no/such/dir --json`: the indexed line, the no-file line, and JSON on stdout;
  - `dupes no/such/dir`: the history line, then the no-file line;
  - `changes NAME --since nosuchrev` and `diff nosuchrev`: each line before the failure;
  - `index HEAD nosuchrev`: fails before the store is made (no store file);
  - `defs`, `lineage NAME`, `dupes`, `changed HEAD~1 HEAD`: no dependency file beside
    the store afterwards.
- [ ] **Step 2: Run it.** Expected: every test passes (it pins today).
- [ ] **Step 3: Make the library** (a move commit): `main.rs` is emptied into the files
  above, `render.rs` moves, the paths are corrected. Nothing else changes.
- [ ] **Step 4: Run** the gates, the suite (2,276 and the tests of `order.rs`), and the
  check with the crate set to `layered` for the run: only root files are refused.
- [ ] **Step 5: Commit.**

### Task 3: Failures as data, and the lines said while working

**Files:**
- Create: `src/error.rs`, `src/ports/notes.rs`, `src/adapters/stderr_notes.rs`,
  `src/adapters/watch_notes.rs`, `src/domain/clean.rs` (`clean`, moved from
  `cli/render.rs`, which re-exports it for the files not yet cut)
- Modify: `src/cli/failure.rs`, `src/adapters/env.rs`, `index.rs`, `deps.rs`, `defs.rs`,
  `dupes.rs`, `question/through.rs`, `diff.rs`, `live/answer.rs`

**Interfaces:**
- Produces, in `src/error.rs`: `pub(crate) enum Error`, one variant a failure, as data:
  each library error wrapped (`History`, `Store`, `Gather`, …, each with `From`), and
  the crate's own, added by the task that first needs one. This task adds the shared
  ones: `NotOne { target, found: Vec<String> }`, `WorktreeRefused`, `DepsAtWorktree`,
  `PathOutside { path }`.
- Produces, in `cli/failure.rs`: `impl From<Error> for Failure`, which gives each
  variant today's words, framing (`leyline: ` and `clean`, or as today without) and
  exit code. The blanket `From<E: Display>` stays until Task 17 removes it.
- Produces, in `ports/notes.rs`:

```rust
/// What a command says on stderr while it works. A method is one thing that happened,
/// with the data its line holds; the words are the adapter's.
pub(crate) trait Notes {
    fn folder_read(&self, folder: &Folder);
    fn tree_indexed(&self, summary: &IndexSummary);
    fn history_indexed(&self, summary: &HistorySummary);
    fn no_file_matches(&self, path: &str);
    fn indexer_starts(&self, run: &IndexerRun<'_>);
    fn indexer_starts_again(&self, run: &IndexerRun<'_>, without: &str);
    fn indexer_ended(&self, run: &IndexerRun<'_>);
    fn errors_kept(&self, file_name: &str);
    fn half_missing(&self, language: &str, revision: &str, why: &Unavailable);
}
```

  `IndexerRun` is data in `ports/notes.rs`: the indexer's name, the commit, and why it
  runs where `diff` gives a line of its own today (an enum, not the line).
- `StderrNotes` writes today's lines for the commands. `WatchNotes` writes what
  `env.quiet` writes today: `indexer started: …` and `indexer ended: …`, and nothing
  for the rest. `Env.quiet` goes; `Env` holds which of the two is in force.

- [ ] **Step 1: Write the port and the two adapters,** each with a test in its own test
  module that gives every method its data and compares the bytes with today's line,
  copied from the `eprintln!` it replaces.
- [ ] **Step 2: Replace the 14 writes** (all but `rename`'s two, which are Task 15's)
  by calls of the port, each at the place of the write it replaces.
- [ ] **Step 3: `error.rs` and the mapping,** with a test in `cli/failure.rs` of each
  variant's message and code against today's.
- [ ] **Step 4: Run** the gates, the suite, `order.rs`, the recording.
- [ ] **Step 5: Commit.**

### Task 4: `defs`, and the shape every command takes

**Files:**
- Create: `src/ports/reading.rs`, `src/usecases/defs.rs`, `src/domain/reports/mod.rs`,
  `src/domain/reports/defs.rs`, `src/domain/paths.rs` (`within`, `join`),
  `src/domain/shown.rs` (a commit as an answer names it, the folder's keys, from
  `Option<&Folder>`), `src/cli/defs.rs`, `src/adapters/typed_path.rs` (`repo_path`,
  `prefix`, `canonical`: a PATH as typed, made a path from the repository's root)
- Remove: `src/defs.rs`

**Interfaces:**
- Produces, in `ports/reading.rs`:

```rust
/// What every use case reads through, borrowed for one command.
pub(crate) struct Reading<'a, R, S, N> {
    pub repo: &'a R,          // R: Repository
    pub store: &'a mut S,     // S: Store + LineageStore
    pub options: &'a Options,
    pub notes: &'a N,         // N: Notes
}
```

- Produces, in `usecases/defs.rs`: `Request { commit: CommitId, under: Option<String> }`
  (the path already from the repository's root) and
  `defs(reading: &mut Reading<R, S, N>, request: &Request) -> Result<Defs, Error>`,
  which indexes the tree, says so, reads the definitions and keeps those under the
  path. `Defs` (in `domain/reports/defs.rs`) holds the commit, the definitions, the
  index summary and whether a path was given that matched nothing.
- Produces, in `cli/defs.rs`: `run(cli, path, at, as_json) -> Result<String, Failure>`:
  makes the `Env`, resolves the revision, opens the store, makes the path, calls the use
  case, then writes the no-file line through the notes and renders the table or the
  JSON. `Env::resolve` and `Env::open_store` stay the adapter's; a use case is handed
  commits already resolved wherever that is the first thing its `run` does today.
- The pattern later tasks follow: `cli/NAME.rs` (parse, wire, render),
  `usecases/NAME.rs` (request, one function), `domain/reports/NAME.rs` (the report).

- [ ] **Step 1: Write down the order** of `defs` today (the constraint above).
- [ ] **Step 2: Write the failing test,** in `usecases/defs.rs`'s test module: over a
  repository of two files made with the testkit and a store in a temporary folder, the
  report holds
  the definitions under a path and says a path with no file matched nothing. It does
  not compile yet.
- [ ] **Step 3: Cut `defs.rs`.**
- [ ] **Step 4: Run** the test, the proof of bytes, the check (root files only).
- [ ] **Step 5: Commit.**

### Task 5: The dependency half

**Files:**
- Create: `src/ports/deps_file.rs`, `src/ports/indexers.rs`, `src/ports/asking.rs`,
  `src/usecases/deps_half.rs`, `src/domain/reports/deps_half.rs`,
  `src/adapters/sqlite_deps_file.rs`, `src/adapters/found_indexers.rs`,
  `src/cli/deps_words.rs` (`cannot_be_had`, `advice`, `Without`'s words, `note`,
  `human_line`, the `*_json` functions)
- Remove: `src/deps.rs`
- Modify: `crates/leyline-deps/src/adapters/scratch_workplace.rs` and `src/lib.rs`
  (`ScratchWorkplace` and its `new` become `pub`, re-exported at the root)

**Interfaces:**
- Produces, in `ports/deps_file.rs`: the dependency file, opened at first need.

```rust
pub(crate) trait DepsFile {
    type Store: DepsStore;
    /// Whether the file is there, without opening it.
    fn exists(&self) -> bool;
    /// The store, opened (and made) the first time it is asked for; the same failure
    /// every time after one.
    fn open(&mut self) -> Result<&mut Self::Store, Error>;
}
```

- Produces, in `ports/indexers.rs`: `trait Indexers { fn find(&self, config: &DepsConfig)
  -> Result<Found, Unavailable>; }`, what `Ask::find` is given. `FoundIndexers` calls the
  dependency crate's `find`.
- Produces, in `ports/asking.rs`: `Asking<'a, D, W, I> { deps: &'a mut D, workplace: &'a
  W, indexers: &'a I }` with `D: DepsFile`, `W: Workplace`, `I: Indexers`.
- Produces, in `usecases/deps_half.rs`: `language_half`, `language_places`,
  `language_positions`, `halves` (today's `half`), `forget_failures`, `languages_at`,
  each over `Reading` and `Asking`, calling
  `sorcerer_leyline_deps::usecases::deps_of_tree::…`. They return
  `Result<Result<T, Unavailable>, Error>` as today. The rule of `needed` stays here and
  returns `Error::HalfCannotBeHad { language, revision, why, without }`; its words are
  `cli/deps_words.rs`'s.
- Produces, in `domain/reports/deps_half.rs`: `HalfOf`, what a language's half is for an
  answer (had, with its `TreeDeps`; had at HEAD only; not had, with why; left out, with
  why), which replaces `DepLanguageJson` wherever a file reads it as data. `DepsArgs`
  and `Without` move to the domain as request data.
- The order kept, and checked first by the reviewer: whether the file exists; find the
  indexer; open the file; `on_run` says the indexer starts; the run; `on_again`; the
  ended line; the error-file line.

- [ ] **Step 1: Write down the order** of `asked` today.
- [ ] **Step 2: Write the failing test,** in the use case's test module, over a
  `DepsFile` and an `Indexers` of the test's own and the workplace of
  `crates/leyline-deps/tests/workplace.rs`'s kind: a half that is stored is read
  without the file being opened twice; with `run` false and nothing stored the answer
  is `NotStored` and nothing runs; the notes are called in the order above.
- [ ] **Step 3: Cut `deps.rs`;** correct the callers (`show.rs`, `index.rs`, `diff.rs`,
  `city.rs`, `question.rs`, `question/through.rs`, `rename.rs`), which still take `Env`
  and build `Reading` and `Asking` from it through one function of `adapters/env.rs`.
- [ ] **Step 4: Run** the proof of bytes; `tests/deps.rs` three times.
- [ ] **Step 5: Commit.**

### Task 6: `show` and `index`

**Files:**
- Create: `src/domain/target.rs` (`by_address_or_name`, `resolve`, `pick`, returning
  `Error::NotOne`), `src/usecases/show.rs`, `src/usecases/index.rs`,
  `src/usecases/index_history.rs` (`index_revs`, shared by seven commands),
  `src/domain/reports/show.rs`, `src/domain/reports/index.rs`, `src/cli/show.rs`,
  `src/cli/index.rs`
- Remove: `src/show.rs`, `src/index.rs`; `load` and `Indexed` leave `adapters/env.rs`

**Interfaces:**
- Consumes: `Reading`, `Asking`, `HalfOf`, `deps_half::…` (Tasks 4, 5).
- Produces: `show(reading, asking, &Request { commit, target, deps: DepsArgs, revision
  }) -> Result<Shown, Error>`; `Shown` holds the definition, its normalised text, its
  lineage, what the half gives it (`ShowRefs`, moved from `render.rs` to the domain) or
  why it gives nothing (`ForDef` as data), and the files not covered. The line said
  instead of the references, the note and the `Dependencies:` line are `cli/show.rs`'s.
- Produces: `index(reading, asking, &Request { tips, revisions, deps, retry }) ->
  Result<Indexed, Error>`; `Indexed` holds the history summary and, for each revision
  asked the half of, its commit and each language's `HalfOf`.
- Produces: `index_history::index_revs(reading, tips) -> Result<HistorySummary, Error>`.

- [ ] **Step 1: Write down the order** of each.
- [ ] **Step 2: Move the target's rules** to the domain (a move commit), with their
  tests.
- [ ] **Step 3: Cut `show.rs`, then `index.rs`,** a commit each.
- [ ] **Step 4: Run** the proof of bytes; `tests/cli.rs` and `tests/history.rs` three
  times.
- [ ] **Step 5: Commit.**

### Task 7: `lineage`, `changes`, `origin`, `copies`

**Files:**
- Create: `src/domain/time.rs` (`civil`, `date`, `timestamp`), `src/usecases/lineage.rs`
  (also `tracked`, `times`, `copy_source`, the lookup of a rename's names),
  `src/usecases/changes.rs`, `src/usecases/origin.rs`, `src/usecases/copies.rs`,
  `src/domain/reports/lineage.rs`, `src/domain/answer.rs` (`Answer`, `Remainder`,
  `Item`, `Elsewhere`, `Counts`, the notes), `src/cli/lineage.rs`,
  `src/cli/history_questions.rs` (the text of the three), `src/cli/status_line.rs`
  (`lines`, `text`, `status_line`, from `answer.rs`)
- Remove: `src/lineage.rs`, `src/answer.rs`; the three questions leave
  `history_questions.rs`, which keeps `changed` until Task 10

**Interfaces:**
- Produces: `lineage(reading, &Request { commit, target, names: Wanted }) ->
  Result<Lineage, Error>`; `Lineage` holds the lineage's id, the address, the events,
  each commit's time, each copy's source, and the names before and after each rename
  or move only when the request wants them (the text does; the JSON does not, as
  today).
- Produces: `changes`, `origin`, `copies`, each returning its report: the events
  grouped by commit with their seconds, the first event and the moves, the definitions
  of the same shape. `Answer` is built by a domain function from the report where the
  JSON is the `Answer`; a time as text (`stamp`) is made in `cli/`.

- [ ] **Step 1: Write down the order** of the four.
- [ ] **Step 2: Move** `answer.rs` in two (a move commit): the types to the domain, the
  text to `cli/`.
- [ ] **Step 3: Cut `lineage.rs`, then the three questions,** a commit each.
- [ ] **Step 4: Run** the proof of bytes; `tests/history.rs` and `tests/questions.rs`
  three times.
- [ ] **Step 5: Commit.**

### Task 8: `dupes`

**Files:**
- Create: `src/usecases/dupes.rs`, `src/domain/reports/dupes.rs`, `src/cli/dupes.rs`
  (`LevelArg`, the labels, `write_section`, `write_family`, the JSON)
- Remove: `src/dupes.rs`

**Interfaces:**
- Produces: `dupes(reading, &Request { commit, under, level, with_data }) ->
  Result<Dupes, Error>`; `Dupes` holds the definitions, the two sections kept under the
  path, the whole sizes, and whether the path matched no file. `Error::Gather` keeps
  the budget's seconds, so that the failure reads as the index's.

- [ ] **Step 1: Write down the order.** The no-file line is said after the definitions
  are gathered and before the families are found; the use case calls the notes there.
- [ ] **Step 2: Cut.**
- [ ] **Step 3: Run** the proof of bytes; `tests/dupes_corpus.rs` is the one who runs
  the build's.
- [ ] **Step 4: Commit.**

### Task 9: `users`, `uses`, `reach`

**Files:**
- Create: `src/ports/working_folder.rs`, `src/adapters/disk_folder.rs`,
  `src/domain/questions/` (`tables.rs`: `Tables`, `Found`, `Target`, `find_with`,
  `distinct`; `view.rs`: `View` and the rule of `finish`; `worktree.rs`: `Worktree` as
  data and its pure methods, `whole_word`, `whole_words`, `aliases`,
  `leave_out_removed`, `find_in_folder`; `lists.rs`: `addresses`, `places_of`,
  `elsewhere`, `answer`, `reach_between`, `chain_addresses`),
  `src/usecases/questions/` (`tables.rs`, `folder.rs`: reading the folder's view, the
  widening, the writers; `users.rs`, `uses.rs`, `reach.rs`), `src/cli/question.rs`
- Remove: `src/question.rs`, `src/question/folder.rs`; `question/through.rs` moves to
  the root as `through.rs` until Task 10

**Interfaces:**
- Produces, in `ports/working_folder.rs`: `trait WorkingFolder`, the folder a repository
  is checked out in, with what this task needs: the folder read on a commit
  (`Folder::read`), and the inputs that changed since (`inputs_changed`). Task 14 adds
  to it.
- Produces: `users`, `uses`, `reach`, each
  `(reading, asking, folder, &Request) -> Result<Answer<…>, Error>`. The answer to
  reach holds whether it reaches as a `bool`; `yes` and `no` are `cli/`'s, and the JSON
  keeps its bytes.
- The failures become variants: `NoIndexer { address }`, `IsAModule { target }`,
  `NoFileRead { at, path }`, `FolderNotRead`, `FileNotRead { path }`. The definitions
  that the no-indexer failure lists are read where they are read today.
- The test of `question/folder.rs` that reads its own source for `std::fs` moves with
  the file that keeps the folder's rules, and names that file.

- [ ] **Step 1: Write down the order** of the three, at a commit and at the folder.
- [ ] **Step 2: Move the rules** to `domain/questions/` (move commits).
- [ ] **Step 3: Cut** the reading of the folder, then each question.
- [ ] **Step 4: Run** the proof of bytes; `tests/questions.rs`, `tests/folder.rs`,
  `tests/folder_questions.rs`, `tests/folder_reach.rs` three times.
- [ ] **Step 5: Commit.**

### Task 10: `changed` and `diff`

**Files:**
- Create: `src/usecases/changed.rs` (`changed_between`), `src/usecases/diff.rs`
  (`found`, `ends`, `even`), `src/usecases/through_folder.rs` (`diff_at_folder`),
  `src/domain/through_folder.rs` (`reached`, `affected`, `cannot_speak_for`,
  `members_not_spoken_for`, `FolderThrough`), `src/domain/reports/changed.rs`,
  `src/domain/reports/diff.rs`, `src/cli/changed.rs`, `src/cli/diff.rs` (`human` and
  its helpers, the JSON)
- Remove: `src/history_questions.rs`, `src/diff.rs`, `src/through.rs`

**Interfaces:**
- Produces: `changed(reading, &Request { from, to, under }) -> Result<Changed, Error>`.
  `Changed` holds the items, each with its kind as an enum, and no store, no body and
  no `Answer`: the body and the `Answer` are made in `cli/` and in the domain from it.
- Produces: `diff(reading, asking, folder, &Request { from, to, deps, without, strict })
  -> Result<Diffed, Error>`. `Diffed` holds the `SemanticDiff`, each language's `HalfOf`
  at both ends, what changed through a dependency (`Through`, or `FolderThrough` from
  HEAD to the folder) and the inputs that changed. The first line of the text and
  `ONLY_FROM_HEAD` are `cli/diff.rs`'s.

- [ ] **Step 1: Write down the order** of `changed` and of `diff`, commit to commit and
  from HEAD to the folder.
- [ ] **Step 2: Move the rules of `through.rs`** to the domain (a move commit).
- [ ] **Step 3: Cut `changed`, then `diff`.**
- [ ] **Step 4: Run** the proof of bytes; `tests/history.rs`, `tests/deps.rs`,
  `tests/folder.rs` three times.
- [ ] **Step 5: Commit.**

### Task 11: `city`

**Files:**
- Create: `src/ports/pages.rs`, `src/adapters/disk_pages.rs` (`write_both`,
  `write_file`), `src/usecases/city.rs`, `src/domain/reports/city.rs`, `src/cli/city.rs`
- Remove: `src/city.rs`

**Interfaces:**
- Consumes: `changed`, `diff::found` (Task 10).
- Produces: `city(reading, asking, folder, &Request { from, to, under, deps, code_limit
  }) -> Result<sorcerer_leyline_city::domain::describe::Description, Error>` (by the
  path that type has), which is everything `city::run` does up to and with the code
  limit. `Error::CodeOverLimit` and `Error::FolderNotOn { base }` take the two
  failures.
- Produces, in `ports/pages.rs`: `trait Pages { fn write(&self, page: &str, description:
  &str) -> Result<Written, Error>; }`; `Written` holds the two paths. `cli/city.rs`
  makes the JSON text, and either prints it or builds the page and hands both to the
  port, then prints the two `wrote` lines.

- [ ] **Step 1: Write down the order.** With `--deps` the second revision is resolved
  first for what it attaches; that stays the first step.
- [ ] **Step 2: Cut.**
- [ ] **Step 3: Run** the proof of bytes; `tests/city.rs` three times.
- [ ] **Step 4: Commit.**

### Task 12: `rename`, the rules

**Files:**
- Move into `src/domain/rename/`: `rename/check.rs`, `rename/edits.rs`,
  `rename/family.rs`, and from `rename/lists.rs` what it decides; from `rename.rs`:
  `Tree`, `sharing_the_address`, `target_file_is_read`, `stub_beside`, `head_bytes`,
  `within_the_limit`'s rule, `over_budget`
- Modify: `src/rename.rs`, `src/rename/lists.rs` (what reads a blob or a file stays
  until Task 15), `src/error.rs`

**Interfaces:**
- Produces: the rules of a rename as domain functions over values. A line number of a
  file the engine did not read, which `CheckFailure::message` looks up in the
  repository when it is rendered, is asked for by the caller and handed in.
- The sentences a check gives (`said`), and a list's `reason`, stay values of the
  domain: both are in the JSON today.
- `refused` becomes `Error::RenameRefused { … }`, one variant a refusal, its words in
  `cli/failure.rs`.

- [ ] **Step 1: Move** (move commits, a file each).
- [ ] **Step 2: Clear** what the check refuses in the moved files.
- [ ] **Step 3: Run** the gates, the suite, `tests/rename.rs` three times.
- [ ] **Step 4: Commit.**

### Task 13: `city --watch`

**Files:**
- Move into `src/adapters/live/`: `live.rs` (as `run.rs`), `live/answer.rs`,
  `live/bell.rs`, `live/board.rs`, `live/follow.rs`, `live/reach.rs`, `live/serve.rs`,
  `live/source.rs`
- Modify: `src/cli/city.rs`, `src/cli/run.rs`

**Interfaces:**
- Consumes: the `city` use case (Task 11), `WatchNotes` (Task 3).
- Produces: `adapters::live::run(wanted: &Watch) -> Result<(), Error>`, called by
  `cli/city.rs`. `answer::make` calls the use case and serialises the `Description`
  itself; it no longer calls a command-line function. The trait `Source` stays in
  `adapters/live/`, where its three implementations are: it names `Repo` and is the
  adapter's own seam for its tests, not a port.
- What `live.rs` takes from `main.rs` today (`Cli`, `STOP_PATIENCE`, `SIGNALLED`,
  `engine_ignore_file`) it is handed as values, or finds in `adapters/env.rs`: an
  adapter does not name `cli/`.

- [ ] **Step 1: Move** (a move commit).
- [ ] **Step 2: Cut `make`** from the command; hand in what came from `main.rs`.
- [ ] **Step 3: Run** the gates, the suite, `tests/live.rs` three times.
- [ ] **Step 4: Commit.**

### Task 14: `rename`, the folder and the clock

**Files:**
- Create: `src/ports/clock.rs`, `src/adapters/system_clock.rs`,
  `src/adapters/rename_write.rs` (all of `rename/write.rs` but the words of
  `WriteFailure`)
- Modify: `src/ports/working_folder.rs`, `src/adapters/disk_folder.rs`,
  `src/ports/notes.rs` and its two adapters

**Interfaces:**
- Produces: `trait Clock { fn now(&self) -> std::time::Instant; }`.
- Adds to `WorkingFolder`: a file's bytes (`std::fs::read` in `lists::uncommitted`);
  whether a path is a link or has one on the way (`link_on_the_way`); and
  `write_all(&self, head: …, edited: …) -> Result<(), WriteFailure>`, the write of a
  rename, whole: prepare, check again, place, put back. `WriteFailure` is data in the
  port's file.
- Adds to `Notes`: `checks_timed(&self, read_back: Duration, indexed_again:
  Option<Duration>)`, for the two lines `rename` writes.

- [ ] **Step 1: Move `rename/write.rs`** behind the port (a move commit, then the
  trait).
- [ ] **Step 2: Run** the gates, the suite; the tests of `tests/rename.rs` that break
  a write midway three times.
- [ ] **Step 3: Commit.**

### Task 15: `rename`, the use case

**Files:**
- Create: `src/usecases/rename.rs` (and files beside it for `checked`, `second_check`
  and the lists, a step each), `src/domain/reports/rename.rs` (`Report`, `NotSettled`,
  `Mention`, `NotRead`, from `rename/report.rs` and `rename/lists.rs`),
  `src/cli/rename.rs` (`report::text`, the JSON, the status)
- Remove: `src/rename.rs`, `src/rename/`

**Interfaces:**
- Consumes: the rules (Task 12), the ports (Task 14), `questions::tables` (Task 9),
  `deps_half` (Task 5), `deps_of_tree::edited_tree` with the workplace.
- Produces: `rename(reading, asking, folder, clock, &Request { target, new, dry_run })
  -> Result<Renamed, Error>`, the twenty-two steps of today's `run` in today's order.
  `Renamed` holds the report and whether it was written. The request carries no
  `json`.
- The two timings: the clock is read where it is read today, and `checks_timed` is
  called where each line is written today: after a read-back that fails its check;
  after the second check, before its failure is returned; never when either returns an
  error.

- [ ] **Step 1: Write down the order,** the two timings among it.
- [ ] **Step 2: Write the failing test,** in the use case's test module, with a clock
  of the test's own that counts its reads: a dry run reads the clock four times and
  says the timings once; a read-back that fails reads it twice.
- [ ] **Step 3: Cut.**
- [ ] **Step 4: Run** the proof of bytes; `tests/rename.rs` three times.
- [ ] **Step 5: Commit.**

### Task 16: `doctor` and `setup`

**Files:**
- Create: `src/ports/environment.rs`, `src/adapters/process_environment.rs`,
  `src/ports/installer.rs`, `src/adapters/deps_installer.rs`, `src/ports/said.rs`,
  `src/adapters/stdout_lines.rs`, `src/usecases/doctor.rs`, `src/usecases/setup.rs`,
  `src/domain/reports/doctor.rs`, `src/cli/doctor.rs`, `src/cli/setup.rs`
- Modify: `src/ports/indexers.rs`, `src/adapters/found_indexers.rs`
- Remove: `src/doctor.rs`, `src/setup.rs`

**Interfaces:**
- Produces: `trait Environment { fn var(&self, name: &str) -> Option<OsString>; }`.
- Adds to `Indexers`: a helper found or not, and whether `setup`'s copy is installed.
- Produces: `trait Installer`, `setup` of one language (the dependency crate's `setup`,
  with the user's folder), and `trait Said { fn say(&self, line: &str); fn ended(&self)
  -> Option<Ended>; }`, the lines `setup` writes as it goes. `StdoutLines` writes each
  and flushes, keeps the first failure, and says whether the reader closed.
- Produces: `doctor(&Request { git_dir, store, dependency_file }, indexers, environment)
  -> Doctor`, where the request holds the two files' states as the adapter probed them;
  `setup(installer, environment, said) -> Result<(), Error>`.
  `Error::CannotInstall { indexer, why }` and `Error::NoHome` take the failures.
- A language's name is never written in these files: they go through the registry.

- [ ] **Step 1: Write down the order** of each.
- [ ] **Step 2: Write the failing test,** in `usecases/setup.rs`'s test module: an
  `Installer` of the test's own says a line and then looks at a `Said` of the test's
  own, which already holds it; a `Said` that reports the reader closed ends the use
  case with what was installed left in place and nothing more asked of the installer.
  It does not compile yet.
- [ ] **Step 3: Cut `doctor.rs`, then `setup.rs`.**
- [ ] **Step 4: Run** the gates, the suite, the tests of `tests/deps.rs` that run
  `doctor` and `setup` three times.
- [ ] **Step 5: Commit.**

### Task 17: On the list

**Files:**
- Modify: `scripts/layered-crates.txt` (`layered leyline-cli`), `src/lib.rs`,
  `src/cli/failure.rs`, `src/adapters/env.rs`, `src/cli/render.rs`

- [ ] **Step 1: Say `layered leyline-cli` and run the check.** Expected: nothing is
  refused. `src/` holds `lib.rs`, `main.rs`, `error.rs` and the five directories.
- [ ] **Step 2: Remove the scaffolding:** the blanket `From<E: Display> for Failure`
  (every failure is an `Error` variant now); the re-export of `clean` from
  `cli/render.rs`; what of `Env` no file calls.
- [ ] **Step 3: Measure the ports again.** For each method of the crate's ports, of the
  git port and of the workplace port, name the use case that calls it; a method with no
  such caller comes off its port. The list goes in the report.
- [ ] **Step 4: Look for what nothing calls:**
  `RUSTFLAGS="-D dead_code" cargo check --offline -p sorcerer-leyline --all-targets`
  passes. Search `usecases/` for `format!`, `Json` and `serde_json`: each hit is in the
  report with why it stands.
- [ ] **Step 5: Run** the gates, the suite, `order.rs`, the recording.
- [ ] **Step 6: Commit.**

### Task 18: The documents

**Files:**
- Modify: `docs/layers.md` (the section on the command-line crate, the ports, the list),
  `README.md`, `scripts/record-answers.sh` (the path it names in a comment)

`docs/layers.md` says, as it is after this stage: what the command-line crate has in
each layer, naming the files a reader would open first; its ports, what each gives and
what implements it; how a command is cut in three, with `defs` as the example; that
`city --watch` is an adapter; what is text and where it lives. The sentences that say
the crate is not sorted yet are corrected.

- [ ] **Step 1: Write.**
- [ ] **Step 2: Check every path it names exists** (`ls` each; the count in the report).
- [ ] **Step 3: Run** the gates.
- [ ] **Step 4: Commit.**

---

## Calls made in this plan, for the owner to check

These were not asked; each is the planner's.

1. **A sentence that is a value of an answer stays in the domain.** A question's
   `notes`, a rename's `reason` and what a check expected and found are sentences inside
   the JSON a user reads today. Moving them to the command line would mean a second
   type for each answer and a filling-in step before it is written, and the checks of a
   rename (1,261 lines) make their sentences while they compare. The use cases build no
   text, and every table, line, status line, JSON shape and failure is the command
   line's. The stricter reading, no sentence anywhere but `cli/`, costs about three
   more tasks and rewrites `rename/check.rs`.
2. **A failure is data in `src/error.rs`, and its words are in `cli/`.** Stage A put an
   error's words in the libraries' `error.rs`; here the design says the command line
   maps a failure to its words and exit code.
3. **A task is a file's commands where commands share a file** (`show` with `index`;
   `lineage` with `changes`, `origin` and `copies`; the three questions; `changed` with
   `diff`; `doctor` with `setup`), where the design says each command is its own task.
   `rename` is three tasks.
4. **`Env` stays, as the adapter that opens things.** It resolves the revisions and
   opens the store before the use case is called, wherever that is what `run` does
   first today. A use case resolves a revision itself only where today that comes after
   something a user can observe; the git port then gains `resolve`.
5. **The library's items are `pub(crate)`,** where the libraries' layer modules export
   theirs. The program is the only user, and a public item is never reported as
   unused.
6. **`ScratchWorkplace` becomes a public name of the dependency crate,** so that the
   command line can hand its use cases a workplace. Stage A kept it private.
7. **The trait `Source` of `city --watch` stays in the adapter** and is not a port: it
   names `Repo`, and its other implementations are the tests'.
8. **A new test file pins the order of stderr** (`tests/order.rs`) before anything is
   cut. The design's third proof speaks only of changes to test files in stage B; stage
   A's ruling 1, that a new test file is allowed, is followed.
9. **The repository is the first type parameter everywhere,** so ten functions of the
   history crate change the order of two.
10. **The lines a command says while it works are a port with a method a line,** and
    the words are in the adapter over stderr, as the design places it. The words of a
    failure are in `cli/`.
