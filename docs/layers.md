# Layers

The code of a Leyline crate is sorted into layers: directories under the crate's `src/`,
each holding one kind of code. A rule says which layer may use which, and a check in CI
refuses a line that breaks it. This document says where a piece of code goes, why, and
what to do when the check refuses a change.

## A layer, and the rule between layers

There are five layers. From the inside out:

| layer | holds | may use |
|---|---|---|
| `domain/` | data and the rules over it | nothing else of the crate |
| `ports/` | the traits the crate talks through, and the data they pass | `domain` |
| `usecases/` | one module a use case: it takes a request and ports, and returns data | `domain`, `ports` |
| `adapters/` | the ports implemented over the disk, git, a program; the wiring | anything but `cli` |
| `cli/` | parses the arguments, calls one use case, prints | anything |

The words, once each:

- The **domain** is what the crate knows: its data and the rules over that data. A
  domain function works on the values it is given, and does not look at the disk, the
  environment or the network for more.
- A **port** is a trait that says what a use case needs from the world outside it (a
  repository, a place to run a program), without saying how that is done.
- A **use case** is one thing the crate does for its caller, written as steps over the
  domain and the ports. It returns data; it never prints.
- An **adapter** implements a port over the real thing (git, the disk, a process), or
  wires an adapter to a use case so that a caller does not have to.
- The **command line** (`cli/`) turns arguments into a request and the answer into bytes.

Code may use its own layer and the layers inside it, never one outside it. So the rule
points inward: the domain knows nothing of how it is stored or shown, and a change to an
adapter cannot break the domain.

A crate has only the layers it needs. A crate with no use cases has no `usecases/`
directory, and a crate that is all data has only `domain/`.

A use case may call another crate's use case. A library's use cases are its public face,
and a port in front of each would double the surface for nothing.

## What the inner layers may not reach

`domain/`, `ports/` and `usecases/` are the three inner layers. They do not touch the
world outside the program.

In `domain/` and `usecases/`, none of these may be named: `std::fs` (files),
`std::process` (programs), `std::env` (the environment), `std::net` (the network),
`std::time::SystemTime`, `Instant::now`, `Utc::now` and `Local::now` (the clock),
`std::io::stdin`, `reqwest`, and `canonicalize` (which reads the disk to resolve a path).
A use case that needs one of these asks a port for it.

In all three inner layers, nothing may write to the terminal: `println!`, `print!`,
`eprintln!`, `eprint!`, `dbg!`, `io::stdout` and `io::stderr` are refused there. Of
the sorted crates, only the command-line crate's `cli/` and `adapters/` write to the
terminal.

In all three inner layers, `sorcerer_core::adapters` may not be named either: it is
where the core (`sorcerer-core`) loads grammars and reaches the disk and the network.
The core's `domain` and `ports` may be named there.

A port may name `std::fs` or a path, since what it passes may be about the disk; it may
not do the work. The work is the adapter's.

What is not the outside world is allowed everywhere: a path built as a value
(`std::path`), threads (`rayon`), data compiled into the program.

Two files outside the layers reach the outside on the domain's behalf, by design: the
time budget reads the clock, and the tuning file reads the environment. Both are
described under "Files outside the layers".

`adapters/` and `cli/` may reach anything. An adapter may use any layer of its crate but
`cli/`.

## Reaching another crate

From an inner layer, another Leyline crate is named by the path of one of its layers,
never by a name its `lib.rs` re-exports:

```rust
// Allowed in every inner layer:
use sorcerer_leyline_history::domain::git::CommitId;
// Allowed in ports/ and usecases/, refused in domain/:
use sorcerer_leyline_history::ports::repository::Repository;
// Refused in every inner layer, since it is a root re-export:
use sorcerer_leyline_history::CommitId;
```

The layers of another crate follow the same rule as one's own: a `domain/` file may name
another crate's `domain`; a `ports/` file its `domain` or `ports`; a `usecases/` file its
`domain`, `ports` or `usecases`. No inner layer may name another crate's `adapters`. The
same holds within a crate: after `crate::`, an inner layer names a layer it may use.

Three names under a crate's root are open to every layer: `error`, `budget` and `tuning`
(for example `sorcerer_leyline_lang::budget::Budget` and `crate::error::Error`).

The two flat crates, `leyline-platform` and `leyline-testkit`, have no layers, so no inner
layer can name them at all. Only adapters, the command line and tests use them.

Adapters, the command line and the tests under `crates/*/tests` may use any public name,
re-exports included.

## The crates, layer by layer

Eight crates have layers: the seven libraries and the command-line crate. Each section
names the files to open first. A file in a layer directory starts with a `//!` line that
says what it holds, but for a `mod.rs`, which holds only `mod` and `use` lines (and at
times a `//!` note on the whole module).

### `leyline-lang`: languages and definitions

Its `domain/` holds a language's data and the parsing. Where a grammar comes from is
behind a port. Parsing a file with a grammar in hand is a computation, so it is domain.

- `crates/leyline-lang/src/domain/registry.rs`: the languages and their data files, as
  `Language`, which needs no grammar. It is the only file that names a language. No
  grammar is compiled into the program: the adapter asks the core for the grammar of the
  language of the same name.
- `crates/leyline-lang/src/domain/ready.rs`: `Ready`, a language with its grammar, the
  tags query and the other queries compiled for it. Its files are checked against the
  grammar when it is made. The functions that parse take a `Ready`.
- `crates/leyline-lang/src/domain/config.rs`: a language's data file, as types.
- `crates/leyline-lang/src/domain/extract.rs`: the definitions of a source file
  (`analyze`, `analyze_within`).
- `crates/leyline-lang/src/domain/parsed.rs`: one parse of a file, kept for several
  questions.
- `crates/leyline-lang/src/domain/parts.rs`: a file cut at its definitions into parts
  that give back its exact bytes, and `TextId`, the id of a text.
- `crates/leyline-lang/src/domain/normalize.rs` and `hash.rs`: the normalised text of a
  definition and its hashes.
- `crates/leyline-lang/src/domain/address.rs`: addresses such as `path:Qualified.name`.
- `crates/leyline-lang/src/ports/grammars.rs`: the port `Grammars`, which gives a
  language's `Ready`, or says why its grammar could not be had (`NoGrammar`).
- `crates/leyline-lang/src/adapters/core_grammars.rs`: `CoreGrammars`, the port over
  the core's grammars, each a shared library loaded at the first file of its language.
  With `LEYLINE_GRAMMARS` naming a folder it loads only from that folder; else from the
  user's cache, which the core fetches into on first use. It makes each language ready
  once for the value. `state` says where a language's library is and whether it is
  there, and fetches nothing. It is the only file under `crates/*/src` that names the
  core, but for the testkit's program that builds the tests' grammars.
- `crates/leyline-lang/src/adapters/testing.rs`: the grammars the tests use, from the
  folder `LEYLINE_GRAMMARS` names (`scripts/test-grammars.sh` builds it), and a
  registered language ready by its name.

`crates/leyline-lang/src/budget.rs` sits outside the layers (see below).

### `leyline-city`: the layout of a change

All of it is `domain/`. It takes plain data and holds no git and no store.

- `crates/leyline-city/src/domain/layout.rs`: the layout types and `layout`, which draws
  a change.
- `crates/leyline-city/src/domain/describe.rs`: the description of a change as it is
  written.
- `crates/leyline-city/src/domain/tree.rs` and `pack.rs`: which things are drawn, then
  how big each is and where it goes.
- `crates/leyline-city/src/domain/page.rs`: the page that carries the description.

### `leyline-store`: the caches

- `domain/`: the stored data. `oid.rs` (`Oid`, a git object id), `state.rs`
  (`StoreState`, the schema version), `lineage.rs` (`CommitRecord`, `Event`,
  `FileState`, `LineageId`), `deps.rs` (`DepsKey`), `holder.rs`.
- `ports/`: three traits, one file each. `store.rs` (`Store`, the per-blob cache of
  definitions), `lineage_store.rs` (`LineageStore`), `deps_store.rs` (`DepsStore`, what
  indexers said about trees).
- `adapters/`: the traits over SQLite. `sqlite.rs` (`SqliteStore`, which implements
  `Store`), `sqlite_lineage.rs` (`LineageStore` for `SqliteStore`), `sqlite_deps.rs`
  (`SqliteDepsStore`, which implements `DepsStore`).

`crates/leyline-store/src/error.rs` holds `StoreError`.

### `leyline-record`: every version, kept for good

The record cannot be computed again, so unlike the store nothing deletes it
(`docs/design/2026-12-30-the-record-of-versions.md`). No command uses it yet: it is for a
program that edits code, which finds its project's with `Records` and calls `LocalRecord`.

- `domain/`: `ids.rs` (the ids, and the one way they are worked out), `author.rs`
  (`Author`), `step.rs` (`Step`, what is in its id, and the `Note`s beside it), `text.rs`
  (`HeldText`, a text as its own bytes and the ids of its members), `heads.rs`
  (`FileHeads`, the step each part of a file is at, and `Made`, all that one change puts),
  `change.rs` (`Change`, what a caller hands in), `known.rs` (`Known`, whether a project has
  a record), `order.rs`, and `format.rs` (the layout
  of the file, its number, and the way there from each older one).
- `ports/`: `record.rs` (`Record`, what puts and reads versions) and `listing.rs`
  (`Listing`, all of a record, for writing it out).
- `usecases/`: `record_change/`, the steps that some files' new texts make. `run.rs` says
  the whole; `stage.rs` takes the files from one text to the next, `links.rs` asks history's
  matcher what goes on from what, `making.rs` gathers the steps and notes, and `cut_anew.rs`
  sees to rules that changed. `definitions_in`, in `cut.rs`, gives a text's definitions under
  the names that they are recorded by.
- `adapters/`: `local.rs` (`LocalRecord`, the calls of an editor in the same process),
  `sqlite/` (`SqliteRecord`, which implements both; `open.rs` decides
  whether a file may be opened, laid out or carried over), `exported.rs` (`export` and
  `import`, a record as lines of JSON), `person.rs` (`person_of`, who Git says the person is) and
  `records/`, the folder of all records: `listing.rs` (`Records`, which one is a project's),
  `project.rs` (`project.json`), `place.rs` (which folder one is), `marks.rs` (the marks in a
  repository), `working_folder.rs` and `git.rs` (a folder as it is now), `address.rs` (what is
  compared of a remote's address) and `files.rs`.

`crates/leyline-record/src/error.rs` holds `RecordError`.

### `leyline-dupes`: families of copies

- `domain/`: finding the families, which is pure. `report.rs` (`report`, the families
  listed and their order), `exact.rs` (sets equal at a level), `alike.rs` (alike
  families), `def.rs` (`Def`, `Level`), `params.rs` (the thresholds).
- `usecases/`: `gather.rs`, the definitions of a revision (`definitions`,
  `definitions_with`). It reads git and the stores through the ports `Repository`,
  `Store` and `LineageStore`, and asks history's use case `lineages_at` for the
  lineages.

`crates/leyline-dupes/src/error.rs` holds `GatherError`.

### `leyline-history`: git, definitions and lineages

- `domain/`:
  - `git.rs`: what git gives, as plain values (`CommitId`, `BlobId`, `Change`,
    `TreeFile`, `TreeListing`, `ExportLimits`, `CommitInfo`).
  - `folder.rs`: the working folder as read (`Folder`, `Unread`) and the methods that
    only read it.
  - `matching/`: matching one commit against its parent, a pure function
    (`match_commit`); `matching/mod.rs` lists its passes in order.
  - `params.rs`: the constants lineages are computed under.
  - `ignore.rs`, `options.rs`, `semantic_diff.rs` (the answer of a diff, as values),
    `lineage/` (the summary and counters of a history run).
- `ports/`: `repository.rs`, the git port (see "The ports").
- `usecases/`:
  - `index_history/`: walking history into lineages (`index_history`); `commit.rs`
    makes one commit's record, `merge.rs` holds the rules of a merge, `copies.rs` finds
    a copy's source.
  - `lookup.rs`: reading lineages back (`lineages_at`, `file_lineages`, `events_at`).
  - `diff.rs`: the semantic diff of two commits (`semantic_diff`).
  - `syntactic.rs`: indexing a commit's tree into the store and reading its definitions
    back (`index_tree`, `defs_at`, `language_files`).
- `adapters/`:
  - `repo.rs`: `Repo`, git through `gix`. It implements the git port.
  - `walk.rs`: the commit graph.
  - `folder.rs`: reading the working folder from disk. `Folder::read` lives here, as an
    `impl Folder` block: the type is the domain's, and the half of it that needs the
    disk is the adapter's. A caller still writes `Folder::read`.

`crates/leyline-history/src/error.rs` holds `Error` and `MatchError`;
`crates/leyline-history/src/tuning.rs` is outside the layers (see below).

### `leyline-deps`: the dependency half

What an outside indexer says each name of a tree refers to.

- `domain/`:
  - `index.rs`: an index as the engine reads it.
  - `positions.rs`, `places.rs`, `graph.rs`: what the index says by position, the table
    of names the questions read, and the reference graph.
  - `lists.rs`, `back.rs`, `through.rs`: who uses a definition, the walk back along its
    uses, and what changed through a dependency.
  - `tree.rs`: the dependency half of one commit as plain data, its key, and the data of
    one run of the indexer (`ToRun`, `Ran`).
  - `unavailable.rs`: why there is no dependency half (`Unavailable`, `RunFailure`).
  - `config.rs`: a language's `deps.toml`.
- `ports/`: `workplace.rs`, the indexer's workplace (see "The ports").
- `usecases/`: `deps_of_tree/`, the dependency half of one commit. `mod.rs` says the
  whole; `deps.rs` holds `Ask` and `deps_at`; `half.rs` decides between the stored half,
  a remembered failure and a run; `indexed.rs` runs the indexer again, leaving out each
  file a failed run named; `edited.rs` and `places.rs` hold `edited_tree` and
  `places_at`.
- `adapters/`:
  - `runner.rs`: finding a language's indexer and running it as a process; `stop_runs`
    and `end_runs`, which the command line calls when it is asked to stop.
  - `scratch_workplace.rs`: `ScratchWorkplace`, the workplace in the directory of the
    dependency file. It implements the workplace port.
  - `tree.rs`: the four public calls `deps_at`, `positions_at`, `edited_tree` and
    `places_at`, each with the directory of the dependency file. Each makes a
    `ScratchWorkplace` and calls the use case.
  - `setup.rs` and `home.rs`: `leyline setup`, and the user's folder it installs into.
  - `testing.rs`: an index made from sources, for tests, under the `testing` feature. It
    is an adapter because its `resume_runs` reaches the runner's switch that stops runs,
    which holds for the whole process.

### `leyline-cli`: the command line

The package `sorcerer-leyline`. It has a library beside the program, `leyline`:
`src/main.rs` calls `sorcerer_leyline::cli::main`, the one name the library exports. The
five layer modules are public paths, but every item in them but `main` is `pub(crate)` or
narrower, so the compiler still says when nothing calls a function.

- `domain/`:
  - `reports/`: what each command answers, as data, one file for each command that
    has a report. `reports/defs.rs` holds `Defs`. The three questions return `Answer`
    and `setup` returns none; `reports/deps_half.rs` is shared. The command line makes
    the text and the JSON of each.
  - `answer.rs`: the answer every question command writes (`users`, `uses`, `reach`,
    `changed`, `changes`, `origin`, `copies`), with what was not settled when asked and
    what no answer covers.
  - `questions/`: the rules of `users`, `uses` and `reach`: the tables they are answered
    from, the working folder's definitions, and what an answer makes of a table's lists.
  - `rename/`: the rules of a rename, as functions over values. `edits.rs` finds the
    edits, `family.rs` a method's family, `check.rs` holds the two checks of the edited
    text, `lists.rs` what was not updated.
  - `target.rs`: which definitions a target names, and the failure of one that names not
    one.
  - `folder_keys.rs`: what an answer about the working folder adds to its keys, the word
    that names the folder (`WORKTREE`), the refusals of that word where the folder is
    not read (`refuse_worktree`, `refuse_deps_at_worktree`), and the rule that the
    folder is answered only from the commit it stands on (`refuse_a_folder_not_on`).
  - `paths.rs`: paths of a tree from its root, and `PathAsked`, a PATH as typed beside
    the same from the root; `PathAsked::narrowing` says the root is as no path.
  - `clean.rs`: text made safe to write to a terminal.
- `ports/`: what the use cases need that no library's port gives, one file a port, and
  two files of structs that lend ports to a use case (see "The ports").
- `usecases/`: one module a command: `defs.rs`, `show.rs`, `index.rs`, `lineage.rs`,
  `diff.rs`, `dupes.rs`, `changed.rs`, `changes.rs`, `origin.rs`, `copies.rs`,
  `city.rs`, `rename.rs`, `doctor.rs`, `setup.rs`, and `questions/users.rs`,
  `questions/uses.rs`, `questions/reach.rs`. Each has a request type and a function
  named for the command, which takes its ports as type parameters, the repository
  first where it reads one. It returns data (a report of `domain/reports/`, an answer,
  the city crate's description) or an error of `src/error.rs`. `setup` returns no data:
  its lines are said through a port, or it returns an error. `doctor` returns its report
  with no error. The steps several commands share have modules of their own:
  `index_history.rs` indexes the history into the store, `deps_half.rs` asks the
  dependency half of a commit through the dependency crate's use cases,
  `through_folder.rs` follows what the working folder's edits reach, and
  `questions/tables.rs` and `questions/folder.rs` read what the three questions are
  answered from. `lineage.rs` also holds the steps the history questions share with it.
- `adapters/`:
  - `env.rs`: `Env`, the wiring. It opens the repository, resolves a revision, opens the
    store, and lends them to a use case: `Env::reading` gives the `Reading` a use case
    reads through, and `Env::dependency_half` what the dependency half is asked through.
    The refusals of `WORKTREE`, the rule of the folder's commit and the root as no path
    are the domain's; the command line and the wiring call them where a command decides
    them, before the store is made (`changed_request.rs` and `city_description.rs` for
    `changed` and `city`).
    It is also the one place the grammars are made: `grammars_in_force` makes the
    process's one value (of the type `GrammarsInForce`, which is `CoreGrammars`) from
    the process's variables at the first need and keeps it, and each `Env` holds it. It
    says the line on stderr before the core fetches a grammar. In the crate's unit
    tests it is the tests' folder alone. From there it is lent, never made again: to
    the use cases in the `RepoView` of `Env::reading` and `Env::view`, to
    `DiskFolder`, to the live city's readings of the folder through its `Source`, on
    whichever thread reads, and to `doctor`, which asks it where each grammar is. A
    grammar that cannot be had is the command's error, said as a store that cannot be
    opened is.
  - one file a port's adapter, named in "The ports".
  - `live/`: `city --watch` (see below).
  - `disk_pages.rs`: `city`'s page and its description written to the disk.
  - `half_words.rs`: the words of a dependency half that cannot be had (see "What is
    text").
  - `testing.rs`: support for the use cases' tests, compiled only for tests (see "The
    ports").
- `cli/`:
  - `run.rs`: `main`. It parses the arguments, installs the stop handler, sends each
    command to what answers it, and writes its output.
  - `args.rs`: the arguments, the subcommands and what each takes.
  - one file a command: `defs.rs`, `show.rs`, and so on; `question.rs` holds `users`,
    `uses` and `reach`, and `history_questions.rs` holds `changes`, `origin` and
    `copies`.
  - `render.rs`: most of the JSON shapes (`DefsJson` among them) and lines of text;
    `status_line.rs`: the text of the question commands' answer.
  - `failure.rs`: the words and the exit code of each failure.

`crates/leyline-cli/src/error.rs` holds `Error`, every failure that can end a command.

#### How a command is cut

A command is cut in three: the use case, its report in the domain, and its words in the
command line. `defs` is the example.

- `crates/leyline-cli/src/usecases/defs.rs`: the request (`Request`: the commit,
  already resolved, and the PATH as typed) and the function `defs`. It takes its ports
  as type parameters (`R: Repository, S: Store, N: Notes, P: TypedPaths`): it indexes
  the commit's tree into the store, says so through `Notes`, reads the definitions back
  and keeps those under the PATH. It holds no sentence and no JSON.
- `crates/leyline-cli/src/domain/reports/defs.rs`: the report, `Defs`: the commit, its
  definitions and what indexing reported.
- `crates/leyline-cli/src/cli/defs.rs`: `run`. It makes an `Env`, resolves the
  revision, opens the store, asks the use case through `Env::reading` and the adapter
  `EnvTypedPaths`, and gives the report as a table or as JSON (`DefsJson`, in
  `cli/render.rs`), as the `Format` asked says.

The use case's own test, in the same file, runs it over a small real repository and a
real store in a folder of its own, with the bench and the recorder of
`adapters/testing.rs`.

#### `city --watch` is an adapter

`crates/leyline-cli/src/adapters/live/` is the live city: a server on the loopback
address (`serve.rs`), a watch of the working folder (`source.rs`), and the threads that
make an answer after each change and run the indexer (`follow.rs`, `reach.rs`). It is
the thing that serves, and it reaches the network, the disk and threads, so it is an
adapter. Each answer is made as `city` makes its own, through
`adapters/city_description.rs` and the use case `usecases/city.rs`.

The words of a failure are the command line's, and an adapter may not use `cli/`. So
`cli/city.rs::watch` hands the live city what it needs of the command line (`Handed`,
in `live/run.rs`): the function that gives a failure its words
(`cli::failure::words`), the function that makes the line of its address, and how a
second interrupt ends the process.

The live city has a trait of its own, `Source`, in `live/source.rs`: where the folder's
text comes from and what says it may have changed. It is not a port: it names `Repo`.
`Disk` reads and watches the folder, the thread that has the indexer run reads it
unwatched (`Unwatched`, in `reach.rs`), and the tests have their own.

#### What is text, and where it lives

- A sentence that is a value in the JSON a user reads stays in the domain: a question's
  `notes` (`domain/answer.rs`, `domain/questions/lists.rs`, `domain/history_answer.rs`),
  a rename's `reason` (`domain/rename/lists.rs`), and what a check of a rename expected
  and found (`domain/rename/check.rs`). The domain's `Answer` derives `Serialize`: it
  is the one shape the JSON of every question command takes.
- A sentence of an answer that is only printed is the command line's: every table,
  line and status line of an answer, and every `*Json` shape, are in `cli/`.
- The lines a command says while it works are the notes adapter's: the use case says
  what happened through the port `Notes`, and `adapters/stderr_notes.rs` (every command
  but `city --watch`) or `adapters/watch_notes.rs` (`city --watch`) gives it words on
  stderr. `setup`'s lines go to stdout through the port `Said`: the line before each
  step is the dependency crate's, and the line of what was done of each language is
  `adapters/stdout_lines.rs`'s.
- A failure is data: a variant of `Error` in `src/error.rs`, which holds the values its
  message names and has no `Display`. Its words and its exit code are in
  `cli/failure.rs`. The words of a dependency half that cannot be had are in
  `adapters/half_words.rs`, because two places say them: the failure of a command that
  needs the half, and the line on stderr of a command that goes on without it.

A use case holds no sentence: no line for a person, no `*Json` type and no
`serde_json`.

## The ports

A port is a trait in a crate's `ports/`. A use case takes it as a type parameter, not
as `dyn`, as `lineages_at` in `crates/leyline-history/src/usecases/lookup.rs` does:

```rust
pub fn lineages_at<S: Store + LineageStore, R: Repository>(
    repo: &R,
    store: &S,
    commit: &CommitId,
    options: &Options,
) -> Result<Vec<Tracked>, Error> {
```

So a call through a port is as direct as a call on the type behind it.

Three ports were written for the layers of the libraries, and twelve for the command
line's (see "The command line's ports" below). The libraries' three:

- **The grammar port**, `crates/leyline-lang/src/ports/grammars.rs`. The trait
  `Grammars` takes a language's data and gives it ready to parse, or says why its grammar
  could not be had. It is asked from many threads at once, and gives each language the
  same `Ready` every time. `CoreGrammars` implements it in
  `crates/leyline-lang/src/adapters/core_grammars.rs`, with the grammars the core loads.

- **The git port**, `crates/leyline-history/src/ports/repository.rs`. The trait
  `Repository` is a git repository as the use cases read it, shared between threads: the
  files of a commit's tree, the paths that differ between two commits, a blob's bytes,
  the walk of the commit graph, and the working folder when one is attached. Its
  `reader` method gives one thread its own handle, of the trait `Reader`, for reading
  many blobs. `Repo` implements `Repository` in
  `crates/leyline-history/src/adapters/repo.rs`, and its handle `RepoReader` implements
  `Reader`. `Repo` keeps its own methods too, so code that names only `Repo` calls them
  as before: the export of a tree to a directory is one of those, and not on the port.
- **The workplace port**, `crates/leyline-deps/src/ports/workplace.rs`. The trait
  `Workplace` is where the indexer runs on one tree: the tree's lock, held until it is
  dropped; one run (the tree exported without the files left out, edits laid over it,
  the program run within its budget, the index it wrote or why there is none); and
  keeping a failed run's error output. `ScratchWorkplace` implements it in
  `crates/leyline-deps/src/adapters/scratch_workplace.rs`. It is a public name of the
  crate, so that the command line can hand it to the dependency crate's use cases
  (`crates/leyline-cli/src/adapters/env.rs` makes it). The four calls of
  `crates/leyline-deps/src/adapters/tree.rs` stay, each making a `ScratchWorkplace`;
  the command line's source does not call them, and tests do. The order of the steps
  (read the cache, take the lock, read again, run, run again, keep) is the use case's,
  in `usecases/deps_of_tree/`.

The store's `ports/` holds three more traits, `Store`, `LineageStore` and `DepsStore`,
which existed as traits before the layers and are implemented in its `adapters/`. They
are type parameters too, but for two functions of
`crates/leyline-history/src/usecases/syntactic.rs`: `index_tree` takes `&mut dyn Store`
and `defs_at` takes `&dyn Store`.

In the libraries' source each port has one implementation, over the real thing. Most
tests run against real repositories, the real stores and the testkit's stand-in indexer.
A test implements a port of its own only to watch or bend one step: a repository that
answers as the `Repo` it wraps and counts its reads
(`crates/leyline-history/tests/repository_port.rs`), a workplace that touches no disk
and starts no program (`crates/leyline-deps/tests/workplace.rs`), a store whose writes
fail.

### The command line's ports

The command-line crate's use cases read git, the store and the indexer's workplace
through the libraries' ports, and the rest through ports of their own, one file each in
`crates/leyline-cli/src/ports/`. Each trait, what it gives, and what implements it in
`crates/leyline-cli/src/adapters/`:

| port | gives | adapter |
|---|---|---|
| `Notes` (`notes.rs`) | the lines a command says while it works: a method a thing that happened, with its data | `StderrNotes` (`stderr_notes.rs`); `WatchNotes` (`watch_notes.rs`) for `city --watch`; `NotesInForce` (`env.rs`) hands each call to the one in force |
| `TypedPaths` (`typed_paths.rs`) | a PATH as typed, made a path from the repository's root | `EnvTypedPaths` (`typed_path.rs`) |
| `TypedRevisions` (`typed_revisions.rs`) | a revision as typed, made a commit, for a use case that resolves it after something a user can observe (`index --deps`, `changes --since`); `HEAD` through it is git's | `EnvTypedRevisions` (`typed_revision.rs`) |
| `StoreFile` (`store_file.rs`) | the lineage store, opened at the first need | `SqliteStoreFile` (`sqlite_store_file.rs`) |
| `DepsFile` (`deps_file.rs`) | the dependency file beside the store, opened at the first need, and whether a file is beside it | `SqliteDepsFile` (`sqlite_deps_file.rs`) |
| `Indexers` (`indexers.rs`) | where a language's indexer and its helpers are, and `setup`'s copy of it | `FoundIndexers` (`found_indexers.rs`) |
| `WorkingFolder` (`working_folder.rs`) | the working folder read on a commit, a file of it as the disk holds it now, and the write of a rename, all or none | `DiskFolder` (`disk_folder.rs`), whose write is in `rename_write.rs` |
| `Clock` (`clock.rs`) | now, to time the two checks of a rename | `SystemClock` (`system_clock.rs`) |
| `Environment` (`environment.rs`) | the process's variables and the user's folder, for `doctor` and `setup` | `ProcessEnvironment` (`process_environment.rs`) |
| `Installer` (`installer.rs`) | a language's indexer installed and proved, for `setup` | `DepsInstaller` (`deps_installer.rs`), over the dependency crate's `setup` |
| `Said` (`said.rs`) | `setup`'s lines, each out before the step it describes | `StdoutLines` (`stdout_lines.rs`) |
| `GrammarStates` (`grammar_states.rs`) | where a language's grammar library is and whether it is there, for `doctor`; nothing is fetched to tell | `CoreGrammars` itself (`grammar_states.rs`) |

Two more files hold structs that lend ports to a use case, and no trait:
`reading.rs` (`Reading` and `RepoView`: the repository, the indexing options, the notes,
the grammars and the store, borrowed for one command, made by `Env::reading` and
`Env::view`; a use case bounds the grammars by `Grammars`, as it bounds the others) and
`asking.rs` (`Asking`: the dependency file, the workplace and the indexers, lent for one
call, made from the `DependencyHalf` of `adapters/env.rs`).

For the use cases' tests, `crates/leyline-cli/src/adapters/testing.rs`, compiled only
for tests, holds a stand-in for each of these ports, and for the git port and the
workplace port. All but the repository's say each call they are given to one recorder,
`Heard`, which also takes what the use case says through `Notes`, so that a test reads
in one list what was asked and said, in order. `Bench` wires a testkit repository and a
real store in a folder of its own into what a use case reads. A test may still use a
real adapter where it needs one, as the test of `defs` uses `EnvTypedPaths`. `Bench`
parses with the tests' grammars; `CountingGrammars` and `RefusingGrammars` stand in for
them where a test asks which languages were asked for, or what a grammar that cannot be
had does, and `HeardGrammars` stands in for `GrammarStates`.

## Files outside the layers

In a sorted crate every `.rs` file is in a layer directory, but for these:

- `lib.rs`: declarations of the layer modules and re-exports, nothing
  else. It keeps the crate's public names (see "Public names").
- `main.rs`, and files under `src/bin/`: a program's entry. Of the sorted crates, only
  the command-line crate has one, `crates/leyline-cli/src/main.rs`, which calls
  `sorcerer_leyline::cli::main` and does nothing else.
- `error.rs`, where a crate has one (`leyline-store`, `leyline-history`,
  `leyline-dupes`, `leyline-cli`): the crate's error types. Every layer may name
  `crate::error`.
- `crates/leyline-lang/src/budget.rs`: `Budget`, a deadline that long work looks at
  between steps. It reads the clock, and it is used in the domain and the use cases of
  four crates. Handing a clock to every place a budget is made would change all those
  places, tests included, for the same reads of the same clock, so the budget stays one
  file at the root. A time budget reads the clock; that is what it is for.
- `crates/leyline-history/src/tuning.rs`: reads the `LEYLINE_TUNE_…` environment
  variables that can replace two constants of `domain/params.rs`. It is compiled only
  under the `tuning` feature, which no shipped build has, so the shipped domain names no
  environment.

The check names `budget.rs` and `tuning.rs` one by one, each in its own crate; a file of
another name at a crate's root is refused. The check does not read these files, so keep
each to the job above.

The rule is about `.rs` files only; the check neither places nor reads any other file.
The city crate keeps two that are not Rust at the root of its `src/`:
`crates/leyline-city/src/page.html`, the page's template, and
`crates/leyline-city/src/live.js`, the script of the live page. Both are compiled into
the program by `include_str!` in `crates/leyline-city/src/domain/page.rs`.

## The two flat crates

Two crates have no layer directories, and the check passes them as they are:

- `leyline-platform`: every question put to the operating system, and nothing else. All
  of it is adapter code, so there is nothing for an inner layer to hold. Part of it is the
  monorepo core's (`sorcerer-core`), handed on under the crate's own names: `canonical`,
  `set_directory_modified` and, for `user_cache_dir`, where the folder is. Which values
  reach the core (set, not empty, absolute, UTF-8) is Leyline's. The rest is Leyline's own;
  the main parts are starting a program with `Running` and stopping its group, the files,
  the user's home, data and git configuration folders, and the reading of the program's base
  environment. Starting a program with `Running` stays Leyline's because the core's
  differs, on Windows (see `docs/decisions.md`); the rest waits for the core to have it.
- `leyline-testkit`: support for tests, and the stand-in program that plays the
  indexers and installers in tests.

## Public names

Sorting a crate moved no public name. Each library's `lib.rs` re-exports every name it
exported before, under the same path: `sorcerer_leyline_history::Repo`,
`sorcerer_leyline_store::Store`, `sorcerer_leyline_deps::deps_at` still work. The two
public modules are kept as well: `sorcerer_leyline_history::params` and, under the
`testing` feature, `sorcerer_leyline_deps::testing`. One name was added:
`sorcerer_leyline_deps::ScratchWorkplace`, which the command line hands to the
dependency crate's use cases.

The command-line crate had no library before it was sorted. Its library exports one
name, `sorcerer_leyline::cli::main`, which `main.rs` calls; the rest is the crate's
own.

The layer modules are public paths too: `sorcerer_leyline_history::domain::git::CommitId`
is the same type as `sorcerer_leyline_history::CommitId`. The inner layers use the layer
paths; the root names are for adapters, the command line and tests.

One name has two functions behind it. `sorcerer_leyline_deps::deps_at` is the adapter's,
which takes `&Repo` and the directory of the dependency file.
`sorcerer_leyline_deps::usecases::deps_of_tree::deps_at` is the use case's, which takes
any `Repository` and any `Workplace`. The same holds for `positions_at`, `edited_tree`
and `places_at`.

## The check

`scripts/check-layers.sh` enforces the rule. Its header states the rule in plain words;
the Perl below it is what is really refused.

### What it refuses

- A crate under `crates/` that is not on the list, or is on it twice (see "The list of
  crates").
- In a sorted crate, a `.rs` file under `src/` that is not in a layer directory or
  `src/bin/`, and is not `lib.rs`, `main.rs`, `error.rs` or one of the two named root
  files.
- In every layer, a path to an outer layer of the same crate, however it is written:
  `crate::adapters::…` in a `use` or an expression, an item of a `use crate::{…}`
  group on one line or several, or a chain of `super::` that climbs to `src/` and then
  names the layer.
- In the inner layers, after `crate::` or `sorcerer_leyline_NAME::`, any name that is
  not a layer the file may use, or `error`, `budget` or `tuning`. So a root re-export
  such as `crate::Repo` is refused there.
- In `domain/` and `usecases/`, the names of the outside world listed above, also as
  items of a `use std::{…}` group.
- In the inner layers, the names that write to the terminal.
- In the inner layers, `sorcerer_core::adapters`, also as an item of a
  `use sorcerer_core::{…}` group.

Each refusal is one line, `FILE:LINE: LAYER may not use WHAT` or `FILE: WHY`, and the
check exits 1.

### Running it and its test

```sh
scripts/check-layers.sh          # the repository; exit 0 when nothing is refused
scripts/check-layers-test.sh     # the check's own test
```

`scripts/check-layers-test.sh` builds a scratch repository in a temporary folder with
its own list and small crates, plants one file for each case the check must refuse or
pass, and looks for the exact line the check prints. It prints one line a case and
exits 1 if any went wrong. Change the check and its test together.

CI's `check` job runs both, on Linux only, beside the other script checks.

### The list of crates

`scripts/layered-crates.txt` names every directory under `crates/` once, after one of
three words:

- `layered NAME`: its source is sorted into layers, and the check reads it.
- `pending NAME`: it will be sorted; the check does not read it yet. No crate is
  pending now; the word stays for a crate that is to be sorted later.
- `flat NAME REASON`: it will not get layers, for the reason given.

A new crate must be added to the list, or the check refuses it by name: `layered` if
its code is sorted into layers, `flat` with the reason if it is not.

### What it cannot see

The check reads text, not Rust. Within those limits it is strict, but it has limits:

- It reads only the `.rs` files under `src/` of the crates listed `layered`, and among
  them only the layer directories. It does not read `lib.rs`, `main.rs`, `error.rs`,
  the two named root files, `src/bin/`, `build.rs`, or the tests under `crates/*/tests`.
- It stops reading a file at a `#[cfg(test)]` line followed, after any blank lines, by
  `mod tests` with a `{` on that line. Nothing after that line is read, including code
  below the test module. When the line is `mod tests;`, the module is in a file of its
  own: the two lines are left out, the rest of the file is read, and the `tests.rs`
  beside it is read as layer code like any other file. That errs toward refusing: a
  test file there is held to the layer's rule. The `{` is looked for on the line
  before any `//`, so `mod tests; // {`, with the brace in a comment, does not stop the
  reading, and `mod tests { // x` still does. A
  `#[cfg(test)]` on anything else is read as usual.
- It skips lines that are comments (`//`, `///`, `//!`, and `/* … */` blocks that start
  a line). A comment at the end of a line of code is read, and so is a string: a line
  such as `let x = "println!";` in a domain file is refused, though it prints nothing.
  Inside a `use` declaration a `//` comment is left out when the check reads the names
  the declaration brings in; a path written in full in such a comment (`crate::adapters`,
  `std::fs`) is read all the same.
- It matches names, not meanings. An alias passes it: after `use std as s;`, the line
  `s::fs::read(p)` is not refused; nor is `time::SystemTime::now()` after
  `use std::time;`; nor `h::adapters::…` after `use sorcerer_leyline_history as h;`. A
  macro from another crate that expands to such a call is not seen either.
- It accepts `error`, `budget` and `tuning` after the root of any crate, whether or not
  that crate has such a file. The compiler catches a path to nothing.
- It misreads a few forms, none of which the repository has today:
  - Inside an inline module (`mod inner { … }`), a chain of `super::` needs one step
    more to reach `src/` than the check counts. So a chain that does reach `src/` and
    names an outer layer passes, and one a step short of it is refused.
  - A `/* … */` comment inside a `use crate::{…}` group on one line drops the items
    after it: they are not judged.
  - `#[cfg(unix)] use …`, with the attribute on the same line, is not read as a `use`.
    The items of its group are not judged; a path written out in full still is.
  - A line of the list naming a crate directory that does not exist passes.
- It cannot judge a port. A port whose method does the use case's work, or hands back
  the concrete type behind it, passes the check; only a reader can see it.

### When it refuses a line

The refusal says the code is in the wrong place, or reaches the world the wrong way.
Do one of these:

- Move the code to the layer it belongs in. A function that formats text for the
  terminal belongs to the command line; one that reads a file belongs to an adapter;
  a rule over data that has no need of either belongs to the domain.
- If a use case needs something from outside (a file, a process, the clock), take it as
  a port: add a method to an existing port, or a new trait in `ports/`, implement it in
  `adapters/`, and take it as a type parameter.
- If an inner layer names another crate by a root re-export, write the layer path
  instead.

Never reword a line to get past the check: an alias, a string built in pieces, or a
file moved to a root to escape the list meets the check by placement and breaks the
rule it stands for. If you think the rule is wrong for a case, change the check, its
test and this document together, and say why in the change.
