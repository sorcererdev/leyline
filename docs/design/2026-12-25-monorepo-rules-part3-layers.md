# Meeting the monorepo's rules, part 3: layers

Status: approved by the owner, 25 December 2026, with leave to push the work branch
(`layers`) and read its CI runs. Stage A's plan is
`docs/plans/2026-12-25-monorepo-rules-part3-layers-stage-a.md`.

## Why

Every crate of the monorepo is laid out in the same five layers, a check in its CI
refuses a dependency that points outward, and its reviewer holds changed code to the
chapter that describes them. Leyline's crates are flat: a file is where it was first
written, a command finds its answer and writes it as text and as JSON in one function,
and the code that reads git is a concrete type passed everywhere. This part gives
Leyline the monorepo's layout in Leyline's own repository, before the move. It is the
third of five parts: the small rules; three operating systems; layers; languages from
the monorepo's core; the books and the move.

The owner decided, on 22 and 25 December 2026: the nine crates are kept and each is
sorted into the layers it has; the shape below; and the work goes crate by crate, from
the inside out.

## The rule, as the monorepo has it

Read from the monorepo's default branch at `512df04c5e` (10 December 2026): its
architecture chapter and `scripts/layers`.

| layer | holds | may use |
|---|---|---|
| `domain/` | data and the rules over it; no files, processes, environment, network or clock | nothing else of the crate |
| `ports/` | the traits the crate talks through, and the data they pass | `domain` |
| `usecases/` | one module a use case, its steps private; takes a request and ports, returns data, never prints | `domain`, `ports` |
| `adapters/` | the ports implemented over the disk, git, a program, the clock; the wiring | anything but `cli` |
| `cli/` | parses the arguments, calls one use case, prints | anything |

- A layer is a directory under a crate's `src/`. The files at a crate's root (`lib.rs`,
  `main.rs`, `error.rs`, and in its core a shared stop flag) are outside the layers.
- Across crates: `domain`, `ports` and `usecases` use another crate's domain and ports,
  never its `adapters`.
- A domain type whose construction needs the disk keeps that half as an `impl` block in
  an adapter file, so callers keep the method's name and the domain file stays pure.
- A server is an inbound adapter, like the command line: it lives in `adapters/` and
  calls the same use cases.
- A crate that is all adapter code is flat, with no layer directories, and the check
  passes it as it is. A library crate has only the layers it needs.
- Its check reads only the layer directories, up to a file's `#[cfg(test)] mod tests`,
  and skips comment lines. It refuses a path to an outer layer however it is written
  (`crate::<layer>`, an item of a `use crate::{…}` group, a `super::` chain that climbs
  into another layer), another crate's `adapters` named from the three inner layers,
  and in a `domain/` file: `std::fs`, `std::process`, `std::env`, `std::net` (also in a
  `use std::{…}` group), `std::time::SystemTime`, `Instant::now`, `Utc::now`,
  `Local::now`, `std::io::stdin`, `reqwest` and `canonicalize`.

## What is measured today

At `main` `0480fba`. Lines are a file's code before its test module.

| crate | files | lines | what reaches outside |
|---|---|---|---|
| command line (`sorcerer-leyline`) | 32 | 13,596 | the page and rename writes, the `city --watch` server and watcher, the environment in `doctor` and `setup`, the clock in `rename`, writes to the terminal in 11 files |
| deps | 18 | 9,087 | `runner.rs` and `setup.rs` (the indexer, as a process), `tree.rs` (the scratch folder), `home.rs` |
| history | 29 | 8,924 | `repo.rs`, `walk.rs`, `folder.rs` (git and the working folder); `params.rs` (the environment, under the `tuning` feature only) |
| lang | 15 | 5,232 | `budget.rs` (the clock) |
| platform | 8 | 2,539 | all of it |
| city | 11 | 2,198 | nothing |
| testkit | 3 | 1,968 | all of it |
| store | 7 | 1,567 | the three SQLite files |
| dupes | 5 | 1,100 | nothing by name; `gather.rs` reads git and the store through what it is given |

- **The monorepo's check passes Leyline as it is,** because Leyline has no layer
  directory. The bar is the chapter and the reviewer.
- **The terminal.** No crate but the command line writes to it. There, lines go to
  stderr from the commands themselves (what is being indexed, the indexer starting and
  ending, `rename`'s two timings), and `main` writes the answer.
- **Traits.** The stores are behind three (`Store`, `DepsStore`, `LineageStore`), taken
  as type parameters in 51 places and as `dyn` in two functions of `syntactic.rs`. `city --watch` has one of its own (`Source`). Git and
  the indexer are behind none.
- **Git.** `Repo` holds the repository shared between threads and the working folder
  read over it; a thread takes its own handle for its reads (`Repo::local`, used with
  `rayon` in `lineage/commit.rs` and `syntactic.rs`). About twenty-five methods are its whole
  face. No `gix` type appears outside the three git files.
- **Commands.** Each is one `run` that resolves the revision, opens the store, indexes
  what is missing, finds the answer, and builds the JSON or the text. `main` writes the
  string it gets back. The command-line crate has a program and no library.
- **Public names.** Other crates and the tests reach each crate by the names its
  `lib.rs` exports, and two public modules: `sorcerer_leyline_history::params` and,
  under a feature, `sorcerer_leyline_deps::testing`.
- **Tests.** 78,160 lines under `crates/*/tests`, most of which run the built program
  and compare its bytes. On the three systems 2,272, 2,272 and 2,269 pass, none fails
  and 66 are ignored without the tools.

## Goals

1. Every source file of the seven crates below is in a layer directory, or is one of
   the root files named here, and the check refuses nothing.
2. The dependency rule holds in substance, not by placement: what a use case needs from
   git, the indexer, the disk, the environment or the clock it asks of a port.
3. The command line parses, calls one use case and prints. A use case returns data and
   builds no text and no JSON.
4. No answer moves: stdout, stderr and the exit code of every command are the same
   bytes, on the three systems.
5. Nothing is a tenth slower.
6. The tests are the proof and are not rewritten: no test is removed, weakened or
   ignored.

## Not in this part

- Depending on the monorepo's core, its platform adapter, its `Project`, its ports:
  part 4.
- Languages as the core's data: part 4.
- The two books, the monorepo's own tool for module lists and generators, and the move
  itself: part 5.
- Bringing all 55,000 lines to the monorepo's ten rules of how the code reads. They
  apply to what this part writes or splits (below). At the move the monorepo's reviewer
  sees every line as new; what to do about that is part 5's question.
- Doubles for the ports and tests in the monorepo's layer-by-layer style. The tests
  keep running against real repositories, the real stores and the stand-in indexer.
- Merging, renaming or splitting crates. A promise that the product crate's library is
  a stable API.
- Layers in the platform crate and the testkit (below).

## What would make this a failure

- An answer's bytes change, or a message or an exit code.
- Something is a tenth slower and stays so.
- The rule is met by placement: a file at a crate's root beyond the two this design
  names, a port that only hands back the concrete type behind it, a "use case" that
  still builds the text.
- A test is removed, ignored or loosened to get there.
- A crate is left half sorted on `main`.

## Approaches

Three ways to get from the flat layout to this one were weighed.

1. **Crate by crate, from the inside out (chosen by the owner).** For each crate: a
   commit that only moves files, the commits that fix what the check refuses there,
   then the check is switched on for that crate. The rule is enforced from the first
   crate on, a regression is traced to one crate, and the work merges in two stages.
   The command-line crate is touched twice: once to compile against the git port, once
   to be split.
2. **Real changes first, one big move at the end.** The changes are reviewed without
   the noise of moved files, but nothing checks the rule until the last day and the
   last commit touches every file at once, which conflicts with anything pushed to
   `main` meanwhile.
3. **The command-line crate first.** The largest piece is done first, but its use cases
   would be written against git as a concrete type and rewritten when the port arrives.

## The design

### Which crates get layers

| crate | layers | 
|---|---|
| command line | `domain`, `ports`, `usecases`, `adapters`, `cli` |
| history | `domain`, `ports`, `usecases`, `adapters` |
| deps | `domain`, `ports`, `usecases`, `adapters` |
| store | `domain`, `ports`, `adapters` |
| dupes | `domain`, `usecases` |
| lang | `domain` |
| city | `domain` |
| platform, testkit | none: flat |

The platform crate is all adapter code and part 4 replaces it with the monorepo's. The
testkit is support for tests and the stand-in program. Both stay flat, as the
monorepo's one flat crate is, and the check says so by name with the reason.

A layer directory's `mod.rs` holds only declarations, as the existing check asks.

### Public names and signatures do not change

The test files call the libraries directly: about 21 of them call `Repo`'s methods
with only `Repo` imported, and 18 calls reach `deps_at`, `edited_tree`, `positions_at`
and `places_at` with today's arguments. So that no test file changes in stage A:

- Each crate's `lib.rs` becomes declarations and re-exports, and it exports every name
  it exports today under the same path, the two public modules included. What a
  `lib.rs` holds today beyond declarations (the `Store` trait, the city's top function,
  dupes' types, error types) moves to a file named for the job; an error type may sit
  in a root `error.rs`.
- `Repo` keeps its methods as its own. Its implementation of the git port calls them,
  so a caller that imports only `Repo` still compiles.
- A public function whose arguments name the disk (the scratch folder of `deps_at` and
  the three beside it) stays, with today's signature, as wiring in `adapters/`: it
  makes the adapter from its arguments and calls the use case.

The layer modules are public (`sorcerer_leyline_history::domain`, `::ports`,
`::usecases`), as the monorepo's are. The inner layers reach each other and other
crates by those paths, never by a root re-export (see "The check"); the root
re-exports are for the adapters, the command line and the tests.

### A use case may call another crate's use case

Deps' use case asks history which files of a tree a language has; dupes' asks history
for a revision's lineages; every use case of the command line calls a library's. The
monorepo's check allows it (it refuses another crate's `adapters` only) and its chapter
does not speak of it. Here it is allowed: a library's use case is its public face, and
a port in front of each would double the surface for nothing.

### Where the code goes, crate by crate

A file goes whole to the layer it fits. A file that mixes is split along the line the
rule draws, and the split is the smallest that makes each half true to its layer. The
builder decides file names; the placement below is the design.

**lang.** All of it is `domain/`: parsing with a grammar that is compiled in is
computation, as the monorepo's core has its queries and units in its domain.
`budget.rs` stays at the crate's root (see "The time budget").

**store.** `domain/`: `Oid`, `StoreState`, the schema versions, and the data of
`lineage.rs` and `deps.rs` (`CommitRecord`, `Event`, `FileState`, `LineageId`,
`DepsKey`). `ports/`: the three traits, one file each. `adapters/`: the three SQLite
files.

**city.** All of it is `domain/`.

**dupes.** `domain/`: `alike.rs`, `exact.rs`, `report.rs` (finding the families is
`report`, and it is pure) and the types `lib.rs` holds. `usecases/`: `gather.rs`, the
definitions of a revision, which reads git and the store.

**history.**
- `domain/`: `matching/` (all of it), `ignore.rs`, `params.rs`, the data of the git
  files (`CommitId`, `BlobId`, `Change`, `TreeFile`, `TreeListing`, `ExportLimits`,
  `CommitInfo`, `Unread`), `Folder` as data with the methods that only read it, the
  lineage summary and counters, and what of `lineage/` and `diff.rs` is a rule over
  data.
- `ports/`: the git port (below).
- `usecases/`: indexing a history into lineages (`lineage/index.rs`, `commit.rs`,
  `merge.rs`, `copies.rs`), reading lineages back (`lookup.rs`), the semantic diff of
  two commits (`diff.rs`), indexing a tree and reading its definitions
  (`syntactic.rs`).
- `adapters/`: git itself (`repo.rs`, `walk.rs`), the read of the working folder
  (`Folder::read` and what it calls, as an `impl` block in an adapter file).

**deps.**
- `domain/`: `back`, `config`, `entry`, `exports`, `graph`, `index`, `lists`,
  `meaning`, `modules`, `places`, `positions`, `through`, and `testing` (an index made
  from sources, under its feature).
- `ports/`: the indexer port (below).
- `usecases/`: the dependency half of one commit, which is what `tree.rs` does once its
  disk work is out of it (see "The indexer port").
- `adapters/`: `runner.rs`, `setup.rs`, `home.rs`, the scratch-folder work of `tree.rs`
  (the lock, the export, the run, the error file), and the public functions that keep
  today's signatures.

**The command line.** The package gains a library beside the program; `main.rs`
becomes the call into `cli/`.
- `cli/`: the argument types, the dispatch, one file a subcommand, and everything that
  turns data into bytes: `render.rs`, the text half of `answer.rs`, `rename/report.rs`,
  the mapping of a failure to its words and exit code.
- `usecases/`: one module a command (`defs`, `show`, `index`, `lineage`, `diff`,
  `dupes`, `users`, `uses`, `reach`, `changed`, `changes`, `origin`, `copies`, `city`,
  `rename`, `doctor`, `setup`), each taking a request and its ports and returning a
  report type.
- `domain/`: the answer types (`Answer`, `Remainder`, `Item`, `Counts`), the report
  types, the rules of rename (`check`, `edits`, `family`, what `lists` decides), the
  rules of the questions, target resolution.
- `ports/`: what its use cases need that no library's port gives: a file of the working
  folder, the write of a rename, the write of the city's page, the lines that say what
  is being done, the environment as `doctor` and `setup` read it.
- `adapters/`: those ports over the disk, stderr and the process's environment; the
  wiring that opens the repository and the stores; and `live/`, the `city --watch`
  server, watcher and threads, which calls the same use case `city` does.

### The git port

A trait in history's `ports/` that says what the use cases ask of a repository, with
the methods `Repo` has today and its two levels kept: the repository, shared between
threads, and the handle one thread takes for its reads. `Repo` keeps its name, moves
to `adapters/` and implements it. Use cases in history, dupes, deps and the command
line take the port as a type parameter, as they take the stores, so no call becomes
indirect.

The port is not a reason to write a second implementation. No double is built.

### The indexer port

The order `tree.rs` works in today is the engine's rule and stays in the use case,
step for step: find the indexer (its version is part of the cache's key), make the key,
read the cache, read the remembered failure, take the tree's lock, read both again
under the lock, run, run again leaving out the file the failed run named (up to the
five there are today), keep the result or remember the failure. The lock is held from
before the second read until the result is kept, as now, so two programs never index
one tree twice.

The port, a trait in deps' `ports/`, is the indexer's workplace for one tree. It gives
the use case what today reaches the disk or a process:

- the tree's lock, held until it is dropped;
- one run: the tree exported with the files a caller or an earlier run left out and
  with a rename's edits laid over it, the program run on it within the time given, and
  the index it wrote, or why there is none (`Unavailable`, `RunFailure`, which are data
  and go to the domain);
- keeping a failed run's error output beside the dependency file.

Finding the indexer is already handed in by the caller (`Ask::find`), with the two
calls that say a run starts and starts again; `Ask` stays as it is. `stop_runs` and
`end_runs` stay the adapter's, called from the command line's stop handler as now.

`setup` is a use case of the command line over a port whose adapter is deps'
`setup.rs`. "The engine installs and fetches nothing" still excepts `setup` only.

### The time budget

`Budget` is a deadline that long work looks at between steps. It reads the clock, and
it is used all through the domain of four crates. It stays one file at lang's root, as
the monorepo's core keeps its shared stop flag at its root, outside the layers. The
alternative, a clock handed to every budget where it is made, changes every place a
budget is made, tests included, for the same reads of the same clock.

`rename`'s two timings read the clock through a port.

### The tuning feature

The shipped constants stay in `domain/params.rs`. The read of the `LEYLINE_TUNE_…`
variables exists only under the `tuning` feature, which no shipped build has. It moves,
as it is, to a root file of history, `tuning.rs`, compiled only under the feature and
called by the two constants it can replace. So a tuning build reads the same variables
at the same moment with the same panics, whether the program or a test calls the
library, and the shipped domain names no environment. Handing the values in at the
program's start was weighed and dropped: a test that calls the library has no start.

### The check

`scripts/check-layers.sh`, written for Leyline, refuses what the monorepo's check
refuses, one for one, so that passing it means passing theirs at the move. It names
`sorcerer_leyline_\w+::adapters` where theirs names its own crates. It goes beyond
theirs in four ways, so that the rule cannot be met by placement:

1. In a crate that has layers, a source file outside the layer directories is refused
   unless it is `lib.rs`, `main.rs`, `error.rs`, a file under `src/bin/`, or one of two
   files the script names with its reason: lang's `budget.rs` and history's
   `tuning.rs`.
2. A `usecases/` file is refused the same files, processes, environment, network and
   clock that a `domain/` file is.
3. A `domain/`, `ports/` or `usecases/` file may not write to the terminal:
   `println!`, `print!`, `eprintln!`, `eprint!`, `io::stdout` and `io::stderr` are
   refused there. Today only the command-line crate writes to it.
4. A `domain/`, `ports/` or `usecases/` file reaches its own crate and the other
   Leyline crates by a layer's path only. After `crate::` or `sorcerer_leyline_…::`
   the next name must be a layer the file may use (`domain` for a domain file; `domain`
   or `ports` for a ports file; `domain`, `ports` or `usecases` for a use case), or
   `error`, `budget` or `tuning`. So an adapter cannot be reached through a root
   re-export, and the platform crate and the testkit, which have no layers, cannot be
   named from the inner layers at all.

The crates it covers are listed in the script, and the list grows by one as each crate
is sorted, until it holds the seven. `scripts/check-layers-test.sh` plants each kind of
violation in a scratch crate and checks that each is named and that clean code passes.
CI runs both where it runs the other three checks.

### How the code reads

The monorepo's reviewer applies ten rules. They bind what this part writes new (the
ports, the use cases, the command-line files, the report types) and any function it
splits; a file that only moves is not rewritten.

1. A function either names its steps or does one step's detail.
2. The top function of a file is short and reads as what happens, in order.
3. A section comment marks where a helper belongs.
4. Log and report text lives in its own functions.
5. Helpers sit below their caller, private, in reading order.
6. Arguments that travel together become a small struct.
7. The established word first; no abbreviation a newcomer cannot expand; a name says
   what a thing is for.
8. Doc comments in plain words, with the real numbers and an example where behaviour is
   not obvious.
9. What the code relies on is a type; a meaningful `bool` is an enum.
10. Immutable by default, where it stays readable.

A use case's module follows the monorepo's shape: a request type, one public function
named for what it does, the steps private below it.

### Documents

`docs/layers.md` says the rule, what each crate has in each layer, the two ports, the
root files and why each is there, and what the check refuses. It is written so that it
can become the internals chapter in part 5. The README and `docs/store.md` are brought
up to the new paths. `docs/decisions.md` gets this part's section, and the outcome is
written as for parts 1 and 2.

### How the build is run

Two stages, each with its own plan, its own whole-branch review and its own merge into
`main` on the owner's word.

- **Stage A, the libraries.** First the check and its test, with an empty list of
  crates, and the recordings (below). Then the git port on history's hottest path
  alone, and its speed read, before anything else is built on it: if the history report
  is a tenth slower the port's shape is changed before the stage goes on. Then lang,
  store, city, history, dupes, deps, each sorted, checked and added to the list (dupes
  after history, which it uses). The
  command-line crate changes only as far as it must to compile.
- **Stage B, the command-line crate.** Its plan is written after stage A is merged,
  from the names stage A made. One command is split at a time, and each is its own
  task with its own proof of bytes.

The build is subagent-driven, one builder at a time, on the branch `layers` in a
worktree under `target/`. Builders do not push. Windows and Linux are seen only in CI,
so the one who runs the build asks the owner for leave to push `layers` and read its
runs.

## How it is proven

1. **The check** refuses nothing with the seven crates on its list, and its test
   passes.
2. **The counts.** Every test that passes at `0480fba` passes: 2,272 on Linux and
   macOS, 2,269 on Windows, none failed, 66 ignored, plus the tests this part adds,
   each kind named. CI is green on the three systems at each stage's head, and the run
   is read.
3. **The test files.** In stage A nothing under `crates/*/tests` differs from `main`.
   In stage B a test file changes only where it names something of the command-line
   crate that moved, and the outcome lists each such change.
4. **The recordings.** Before the first task, at `main`, the release program's stdout,
   stderr and exit code are recorded for a fixed list: every command, in text and in
   JSON where it has both, on the httpx, Olifant and Django corpora, with its failures
   (a target that is not there, a revision that is not there, a store that is foreign).
   The list is a script in the repository; the recordings stay under `target/`. At each
   stage's end the list is run again and compared byte for byte. A line that holds a
   time is left out by name, and the outcome lists those lines.
5. **CI's corpus job** passes, every step, locally and in CI.
6. **Speed** on the development machine, by the one who runs the build, before the
   first task and after each stage, with the load read each time and the middle of
   three taken: the reports of part 2's table (history of httpx and Olifant, a lineage,
   the diffs, graph, meanings, the Django city, a save to an answer). A figure more than
   a tenth slower is repeated on a quiet machine before it is believed, and then goes
   back to the builder.
7. **A release build** of the workspace, all targets, has no warning.
8. **By reading,** in each stage's whole-branch review: that no port only hands back
   what is behind it, that no use case builds text, and that no file sits at a root to
   escape the check.

## Left to the builder

- File and module names inside each layer, and the names of the two ports and of the
  report types.
- The exact methods of the git port, within "what `Repo` has today, with its two
  levels", and of the indexer port, within the three things it gives.
- Where a mixed file is cut, within the placement above.
- The order of the commands in stage B.
- How the recordings script leaves out a line that holds a time.

## Calls made in this design, for the owner to check

These were not asked; each is the designer's, with its reason above.

1. The time budget stays a root file of lang, outside the layers.
2. Leyline's check is stricter than the monorepo's in four ways.
3. The platform crate and the testkit stay flat.
4. No double is written for a port, and the tests are not moved to the monorepo's
   layer-by-layer style.
5. `city --watch` is an inbound adapter of the command-line crate.
6. The ports are type parameters, not `dyn`, where the monorepo's are `dyn`. Part 4
   takes the monorepo's ports, and may have to revisit this.
7. Two stages and two merges, with stage B's plan written after stage A is merged.
8. The tuning feature's read of the environment is a second root file, in history.
9. `docs/layers.md` is written now, ahead of the book.
10. A use case may call another crate's use case directly.
11. Public signatures stay: `Repo` keeps its own methods, and `deps_at` and the three
    beside it stay as wiring.

## Known after this

- The monorepo may have moved since `512df04c5e`. Its check and chapter are read again
  before part 5.
- A use case can still reach the disk through a port that says too much. The check
  cannot see that; the review can.
- The domain reads the clock through the budget. That is what a time budget is.
