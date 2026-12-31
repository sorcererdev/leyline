# Meeting the monorepo's rules, part 4: languages from the core

Status: approved by the owner, 31 December 2026, with leave to fetch the nine pinned
grammar sources, to push the work branch (`languages`) and to read its CI runs. Stage
A's plan is `docs/plans/2026-12-31-monorepo-rules-part4-languages-stage-a.md`.

## Why

In the monorepo no grammar is compiled into a program. A language is a folder of data
in its core crate, and the core gets the grammar as a shared library the first time it
is needed. Leyline compiles nine grammar crates in. This part makes Leyline take its
grammars from the monorepo's core, in Leyline's own repository, before the move. It is
the fourth of five parts: the small rules; three operating systems; layers; languages
from the monorepo's core; the books and the move.

The owner decided, on 31 December 2026:

- A grammar that is not on the machine is fetched at first use, as the monorepo's other
  tools do. Leyline's rule that only `setup` fetches gains this one exception.
- The tests' grammars are built from source by a script, the monorepo's own way.

The owner was told, and did not object, that in this part only the grammar comes from
the core: Leyline's own rules for each language stay Leyline's files.

## The core, as it is

Read from the monorepo's default branch at `512df04c5e` (10 December 2026), where the
core crate is `sorcerer-core` 0.17.1. That version is on crates.io, published from
`ea163f7`. The published crate was read too: the three functions this design rests on
are public in it (a cache at a folder that never downloads, the path a grammar's library
has in a cache, and loading a grammar alone), and its nine pins are the ones below.

- A language is `library/languages/<name>/` inside the core crate: a `language.toml`
  with the file patterns and the grammar's pin (a git address, a full revision and
  sometimes a folder), and query files. All of it is built into the crate.
- A grammar is loaded as a shared library. The core looks in the user's cache
  (`sorcerer/grammars` under `.cache` in the home folder on Linux and macOS, under
  `%LOCALAPPDATA%` on Windows), which every sorcerer tool shares. When the library is
  not there, the core downloads it from the monorepo's GitHub release of the core's own
  version and checks its SHA-256 sum, which comes from the same release. When that
  fails, it fetches the pinned revision with `git` and compiles it with the first of
  `cc`, `gcc` and `clang` on the path.
- A file already in the cache is trusted by its name. The name holds the revision, the
  grammar format's number, the system and the processor.
- The core needs the parsing library `tree-sitter` 0.25. That crate lets one build hold
  only one copy of itself.
- The core can hand over the grammar alone, without compiling its own queries for the
  language.
- The core lays a project's own languages, from `.sorcerer/languages` under a folder it
  is given, over the shipped ones. Given a folder without one, it answers the shipped
  languages alone.
- Its tests touch no network. A script fetches the pinned sources once into
  `target/test-grammars/`, and the tests compile and load them from there. Its CI does
  this on Linux, macOS and Windows.
- Only a crate's `adapters/` and `cli/` may name `sorcerer_core::adapters`, where the
  loading is. Its products each have a port of their own for grammars.
- Its platform module has the cache and config folders, the real path, setting a
  folder's time, and starting a program with everything it starts. It has nothing for
  refusing a link, finding a program in a folder, the stop signals, or a file held by
  another program.

## Leyline, as it is

At `origin/main` `f176282`, which holds the remote's nine commits of 30 December: a
tenth crate, `leyline-record`, and four more functions in the platform crate.

- Nine languages: haskell, javascript, json, markdown, python, rust, toml, tsx and
  typescript. The core has all nine under the same names.
- One file names a grammar crate: `crates/leyline-lang/src/domain/registry.rs`. Only
  leyline-lang uses the parsing library's types, and none of its public functions shows
  one.
- The registry builds all nine languages at the first lookup: it takes each grammar,
  compiles Leyline's `tags.scm` against it and checks `language.toml` against it.
- A lookup by path or by name answers `&'static Language`, and the parse functions take
  one. Product code parses in about twenty places: in use cases of history, deps,
  dupes, record and the command line, and in six places of domain code (the matcher's
  passes in history, and `rename`'s checks).
- Every hash holds the language's name. The store keys a language on its name, its
  `normalization_version` and a fingerprint of `language.toml` and `tags.scm`. The
  grammar is not in the key; `Cargo.lock` pins it, and a test pins a set of hashes.
- Eight grammar crates are compiled in. Seven were published from the very revision the
  core pins. The eighth, `tree-sitter-rust` 0.24.2, was published from a revision that
  is not in the grammar's repository; the core pins the tag `v0.24.2`.
- About 800 tests run the built program. Nearly all of leyline-lang's 240 integration
  tests, and many in deps, history, dupes and record, parse inside the test.
- The cache folder holds only installed indexers. On macOS it is `Library/Caches` under
  the home folder, where the core answers `.cache`.

## Goals

1. No grammar is compiled into Leyline. Each comes from the core, by the core's own
   loading.
2. No identity moves. Every hash, every recorded answer and every expected file is the
   same before and after.
3. Leyline's rule files stay as they are, in `languages/`.
4. A repository with one language needs one grammar.
5. No test touches the network.
6. The four platform functions the core shares with Leyline come from the core.

## Not in this part

- Leyline's rule files inside the core's library, or the core's `language.toml` as the
  source of Leyline's file patterns. Both change the core, so they belong to the move.
- The rest of the platform crate. The core lacks it; adding it is the monorepo's to
  accept.
- The monorepo's stricter rule on names in `src`: no file extension in a string, no
  comparison with a node kind. Leyline compares the kind `"module"` in three places and
  writes extensions in the unit tests of 54 source files. Part 5.
- The core's own ports, its `Project`, and its layout of tests.
- A command that fetches every grammar ahead of time. To prepare a machine with no
  network, the cache folder is copied to it, or the variable below names a folder.
- The grammar in the store's key.

## What would make this a failure

- A hash that moved.
- A repository that makes Leyline load a grammar the repository chose.
- A test that reaches the network when the script has not run.
- A command that answers with fewer definitions because a grammar could not be had.
- A program that parses slower by more than a tenth.

## Approaches

One way to build the program was found, and two ways to feed the tests.

**The program.** Leyline keeps its nine languages and its files, and asks the core for
each grammar through a port. Two other routes were dropped. Taking the core's language
files too needs Leyline's rules in the core's library, which is the move. A loader of
Leyline's own would repeat what the core has.

**The tests.**

1. **Built from source by a script (chosen by the owner).** The script fetches the nine
   pinned sources with `git` and compiles them into a folder under `target/`. It is the
   monorepo's way, so the move redoes nothing. It needs a C compiler on the three
   systems in CI.
2. **Prebuilt libraries downloaded by a script.** The tests would run the files users
   get, with no compiler. They would hang on a release that must exist, and the move
   would redo it.
3. **The grammar crates kept for tests.** Dropped: the tests that run the built program
   need libraries on the disk whatever the tests in the same process use.

## The design

Two stages, each merged on the owner's word. Stage A is the grammars. Stage B is the
platform functions.

### A language's data, and a language ready to parse

Today one value is both. They become two.

- **A language's data** is what the files in `languages/` say: its name, its file
  patterns, its settings, its fingerprint, the texts of `deps.toml` and `setup.toml`,
  its test paths. It needs no grammar. `all`, `by_name` and `for_path` answer it, and
  stay pure functions of the domain. Code that asks whether a path is a code file, or
  for a fingerprint, or for the list in `doctor`, is not changed and fetches nothing.
- **A language ready to parse** is the data with its grammar: the compiled `tags.scm`,
  the attach rules, the settings checked against the grammar's node kinds. The parse
  functions and `check_query` take this one. It can be had only through the port, so
  code that parses without having asked does not compile.

Every check of Leyline's files against a grammar moves from the first lookup to the
moment a language is made ready. A file that fails it is still a bug of the build, and
panics. A test makes each of the nine ready.

### The port and its adapter

leyline-lang gets a `ports/` and an `adapters/` beside its `domain/`.

- **The port** takes a language's data and answers it ready to parse, or says why the
  grammar could not be had. It is asked from many threads at once.
- A use case that parses takes the port as a type parameter, as part 3's ports are
  taken. Domain code that parses (the matcher's passes, `rename`'s checks) is handed
  the languages ready, or the port: the layer rule lets a domain name another crate's
  port.
- **The adapter** is the only code that names `sorcerer_core`. It takes the grammar's
  pin from the core's shipped language of the same name and asks the core for the
  grammar alone. It makes each language ready once in a process and keeps it for the
  process's life.
- The adapter never reads a repository's own language folder. The core can lay a
  project's languages over the shipped ones; Leyline only reads repositories, so a
  repository must not be able to choose the grammar, which is code that runs.
- The command line makes one adapter where it wires its use cases. A program that uses
  Leyline's crates as a library (an editor) makes its own the same way.

### Where a grammar comes from

- **By default, the core's way:** the shared cache, then the download from the release,
  then `git` and a compiler. Leyline adds nothing to it.
- **`LEYLINE_GRAMMARS` names a folder.** Then a grammar is loaded only from that folder.
  Nothing is fetched and nothing is built. A grammar that is not there is a failure
  that names the folder and the language. The folder has the layout of the core's
  cache, so a copied cache works. The tests use it, and so can a machine with no
  network. The adapter asks the core for the library's path in that folder and loads
  only when the file is there; the core itself would fetch and build into it.
- Before a fetch, Leyline writes one line to stderr naming the language, so a first run
  that waits says why. A grammar already in the cache prints nothing.

### When a grammar cannot be had

The command stops. It prints the core's reason, which says what to install or set, and
exits as it does for a store it cannot open. It never goes on without the file's
definitions: a store filled that way would be wrong and nothing would say so.

A fetch can happen while the store's lock is held. That is accepted: it happens once
for each language on a machine.

### The parsing library

`tree-sitter` goes from 0.27 to 0.25, the core's. The nine grammars are in the two
formats (14 and 15) that 0.25 loads. The older library may read a broken file another
way than the newer one; the recordings show it if so, and then the work stops and the
owner is told.

### The pins

`sorcerer-core` is required at exactly 0.17.1, because the release it downloads from
and the pins follow its version. Each `languages/<name>/SOURCES` keeps the grammar's
revision, and a test compares it with the core's pin for that language. Taking a newer
core is then a change someone makes on purpose, with the pinned hashes run.

Before a grammar crate is removed, `parser.c` and `scanner.c` of each fetched source
are compared byte for byte with the crate's copy. For the Rust grammar this is the
proof that the tag holds what the crate held. If a file differs, the work stops and the
owner is told, as for a recording that differs.

### Tests and CI

- `scripts/test-grammars.sh` fetches the nine pinned sources and compiles them into
  `test-grammars/` in the target folder. It is the second thing in the project that
  uses the network, beside `scripts/fetch-corpora.sh`. It does nothing for a grammar
  that is already there.
- The script runs a small program of Leyline's that calls the core's own fetch and
  build for Leyline's nine languages, as the core's `test-grammars` example does for
  its own. So the folder's layout and the compiler's flags are the core's, and nothing
  about them is guessed.
- The compiler is the first of `cc`, `gcc` and `clang` on the path, the core's choice.
  The monorepo's CI relies on the hosted Windows runner having one. If Leyline's run
  finds none there, the owner is asked before anything is installed.
- 13 test files start the built program themselves, and several give it a home folder
  of their own. Each sets the variable.
- A test in the same process gets its languages ready from that folder through the
  testkit. A test that runs the program sets `LEYLINE_GRAMMARS` to it. With the folder
  missing, a test fails and names the script.
- A test file changes only where it gets a language, and the outcome lists each kind
  of change.
- CI runs the script on each system before the tests, with the folder cached on the
  system and the core's version.
- One step on each system runs the built program with an empty cache and no variable,
  so the real fetch is proven where users will meet it: the line on stderr, the answer,
  and a second run that prints no line.

### `doctor`

For each language `doctor` says whether its grammar is on the machine, and where. It
fetches nothing.

### The layer check

leyline-lang's adapter joins the layers the check reads. The check gains the monorepo's
line: `sorcerer_core::adapters` is refused in `domain/`, `ports/` and `usecases/`. Its
test gains a case for it.

### Documents and licences

- `NOTICE` loses the lines of the grammars, which Leyline no longer ships, and keeps
  the lines of the queries it does. Each line is checked against what is still in the
  tree.
- Each `SOURCES` file says where the grammar comes from now.
- `README.md` says what a first run needs (the network, or `git` and a C compiler),
  where the cache is, and what `LEYLINE_GRAMMARS` does.
- `docs/layers.md` and `docs/decisions.md` are brought up to date.
- The outcome lists every package the core brings in, with its licence.

### Stage B: the platform functions

- Four things are taken from the core and Leyline's own copies deleted:
  `process::start` with `Running`, `paths::canonical`, `paths::set_directory_modified`
  and `dirs::user_cache_dir`.
- The rest of the platform crate stays until the move, the remote's four new functions
  with it. So does `stand_in_needs.rs`, which the testkit compiles with the standard
  library alone. The outcome lists what the core would need for the crate to go, and
  the platform crate's line in `scripts/layered-crates.txt` is rewritten to say so.
- On macOS the cache folder moves from `Library/Caches/leyline` to `.cache/leyline`
  under the home folder. `setup` is run once more on each Mac. The old folder is left
  where it is, and `docs/decisions.md` says so.
- On Windows the core starts a program with another library than Leyline's own code.
  CI on Windows is the proof. If Leyline's tests of stopping a program and of the stop
  signals do not hold on the core's, that function stays Leyline's and the outcome says
  what the core lacks.

### How the build is run

A branch `languages` in a worktree under `target/`, by builders one at a time, each
task reviewed. Stage A in this order, so that a change in an answer has one cause:

1. The counts, the recordings and the speed table at the branch's base.
2. The parsing library at 0.25, the grammars still compiled in.
3. The script, and the bytes of each source against its crate.
4. The two kinds of value and the port, crate by crate from the inside out, with an
   adapter that still hands out the compiled-in grammars.
5. The core's adapter in its place, the grammar crates removed, the tests on the folder.
6. `doctor`, CI and the documents.

Stage B's plan is written after stage A is merged.

`main` moves while this is built, since the remote pushes to it. The branch takes
`main` in before each stage's end, and the proofs are run on the result.

## How it is proven

1. **Identities.** The test of pinned hashes passes unchanged. The recordings of the
   release program (`scripts/record-answers.sh`, on httpx, Olifant and Django, with the
   indexer on httpx) made at the base are equal byte for byte after step 2, after
   step 5 and at each stage's end.
2. **The counts.** Every test that passes at the base passes, on the three systems,
   plus the tests this part adds, each kind named. CI is green at each stage's head and
   the run is read.
3. **CI's corpus job** passes, every step.
4. **Speed** on the development machine, with the load read each time and the middle of
   three taken: part 2's table, and the start of a command that parses one file. A
   figure more than a tenth slower is repeated on a quiet machine before it is
   believed, and then goes back to the builder. After step 5 the program is measured
   and recorded with the script's folder, whose libraries the core compiled with the
   flags it uses for the release's.
5. **A release build** of the workspace, all targets, has no warning.
6. **The checks** refuse nothing: language names, `mod.rs`, platform, layers and the
   layer check's own test.
7. **The network.** With `target/test-grammars` moved away, the suite fails naming the
   script and opens no connection.

## Left to the builder

- The names of the two kinds of value, of the port and of the adapter.
- Whether domain code that parses is handed languages ready or the port, place by
  place.
- How a test finds the folder in the target folder.
- The words of the line on stderr and of the failure.
- How `doctor` writes a grammar's state, in text and in JSON.

## Calls made in this design, for the owner to check

These were not asked; each is the designer's, with its reason above.

1. Two kinds of value, so that a missing grammar is a compile error and not a crash.
2. A grammar that cannot be had stops the command.
3. `LEYLINE_GRAMMARS`, a folder that is never fetched into, for users as well as tests.
4. The adapter never reads a repository's own language folder.
5. A line on stderr before a fetch.
6. `doctor` reports grammars and fetches none; `setup` is not changed.
7. The core at exactly 0.17.1, and a test that holds Leyline's revisions to its pins.
8. One CI step on each system does the real fetch.
9. Two stages and two merges.
10. On macOS the cache folder moves, and `setup` is run again.
11. The port is a type parameter, as in part 3, where the monorepo's are `dyn`.
12. The stricter rule on names and the core's own ports are left to part 5.

## What needs the owner's word before it happens

The new crate `sorcerer-core` and what it brings come from crates.io, which the standing
approval covers; the outcome lists them. Beyond that:

1. Fetching the nine pinned grammar sources with `git`, on the development machine and
   in CI, from eight repositories on GitHub: `tree-sitter/tree-sitter-haskell`,
   `-javascript`, `-json`, `-python`, `-rust` and `-typescript` (for tsx and
   typescript), and `tree-sitter-grammars/tree-sitter-markdown` and `-toml`.
2. Pushing the branch `languages` and reading its CI runs.
3. The first run on the development machine that downloads a prebuilt library from the
   monorepo's release and loads it. Asked when it comes.
4. Each merge into `main` and each push of `main`, as always.

## Known after this

- A grammar library is code that runs inside Leyline. One that was downloaded is
  trusted as far as GitHub's https and the monorepo's release are; one in the cache is
  trusted by its name.
- A first run needs the network, or `git` and a C compiler.
- The monorepo may have moved since `512df04c5e`. It is read again before part 5.
- The program grows by the core and what the core needs: a client for https, the
  loader, and the rest of the core's code that Leyline does not call.
