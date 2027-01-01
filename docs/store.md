# The store

The store is one SQLite file: `leyline/store.db` inside the git common directory
(`.git/leyline/store.db`, shared by linked worktrees), or the file `--store PATH` names.

It is a cache. Everything in it is computed from the repository's objects and the
engine's rules, and nothing else is kept there. It is safe to delete at any time: the
next command computes again what it needs.

The record of versions (`docs/design/2026-12-30-the-record-of-versions.md`) is to be
another file with the opposite promise: it cannot be computed again, and is never safe to
delete. So it does not lie here, but in the user's own folder. No command writes it yet.
Beside the store, in the same `leyline` directory, is only the mark by which a project finds its
record: the file `record`. Leave it when you delete the store. Without it a project is
known by its first commit and its remote address. One that lacks either, or had two addresses,
begins a new record.

## What it holds

- For each blob read, under each language: its definitions, as `defs` prints them
  (name, kind, container, position, the three hashes, size).
- For each commit whose history was indexed (`index`, `lineage`, `diff`, `dupes`): its
  parents, the lineage of every definition of each file that differs from the first
  parent's, and the events the commit caused.

## What makes it rebuild

There are three checks, from the coarsest. With one process using the store at a time,
old and new results are never mixed.

1. **The file as a whole, and each language's definitions.** Every command makes this
   check when it opens the store. The file is deleted and created again when its schema
   version (`PRAGMA user_version`, now 6) is not the engine's, or when a language's
   normalisation version is not the one recorded for it. A database that is not a
   Leyline store (by its `application_id`) is never touched: the command fails.

   A language's data files (`language.toml` and `tags.scm`) decide what a definition
   is, so the store records, for each language, the fingerprint of the files its
   definitions were extracted under. When a language's files are not those, with or
   without a new normalisation version, that language's definitions are deleted, and
   every commit, state and event with them (lineages are computed from definitions).
   The other languages' definitions are kept. The command then extracts what it needs
   again, as on a fresh store.
2. **The lineage parameters.** Before indexing history the engine computes one hash and
   compares it with the one recorded under `lineage_params` in `meta`. When they differ
   every commit, state and event is cleared; the definitions of the blobs are kept (a
   change to a language's data files has dropped that language's under check 1). The
   hash covers:
   - the constants of `crates/leyline-history/src/domain/params.rs`: `MIN_SIZE`,
     `SIMILARITY_THRESHOLD`, `SKELETON_FLOOR`, `MODULE_OVERLAP`, `SHINGLE`,
     `SIMILAR_CANDIDATES`, `REFERENCED_FLOOR`, `WITNESS_SPREAD`, `NAME_FLOOR`;
   - `MAX_FILE_BYTES`, the size over which a file is not read;
   - `EVENTS_VERSION`, now 7, which is raised by any change, in any crate, that can
     alter a stored event, guess, `copied_from` or file state for some history (5: a
     last pass links what every other left, by what the users of a name did; 6: the
     last pass ends with a round that links a deleted and a created definition of one
     name; 7: that round does not link two definitions whose containers are both
     unlinked and differently named);
   - the ignore set: the pattern lines of `.leyline/ignore` or `--ignore-file`, trimmed,
     without blank lines and comments;
   - for each language: its name, its normalisation version, and the bytes of its
     `language.toml` and `tags.scm`, which decide which files are the language's, which
     directories are left out, what is a definition and what a module is called.

   It does not cover `DUPES_MIN_SIZE` (it changes no lineage) or `--file-budget` (a run
   either fails or gives the result any other budget gives), or the grammar: a grammar
   is loaded at run time at the revision the core pins, and the core is required at
   exactly one version, so a new grammar comes only with a new core, and a change to
   one that changes a hash comes with a new normalisation version.
3. **A shallow clone that was deepened.** A commit whose parent is missing from the
   repository is indexed as if it had none, and is marked. When a later run finds a
   marked commit whose parents are now all present, every commit, state and event is
   cleared and the history asked for is computed again, in that run. The command says so
   on stderr: `leyline: the history is deeper than when it was indexed (a shallow clone
   was deepened); the stored lineages were cleared and computed again`.

## Tables

`languages` records the normalisation version each language had when the file was
created, and the fingerprint of the data files its cached definitions were extracted
under (check 1).

`blobs` has one row per (blob, language) whose definitions are cached, with the
normalisation version they were computed under.

`defs` holds the definitions of each cached blob, index for index with what `defs`
prints for the file: name, kind, the index of the container, byte and line ranges, the
`partial` flag, `shape`, `skeleton`, `tree` and size. Its one index, on (`tree`, `kind`,
`name`), serves the lookup of a copy's source among the files a commit does not touch.

`meta` holds the lineage parameters (check 2).

`commits` has one row per indexed commit: its position in the order commits were
written (every commit after its parents), its author time, and whether it was indexed
while a parent was missing (check 3).

`commit_parents` holds each indexed commit's parents that were present, in the commit's
own order.

`file_states` holds, for a commit and a path, the file's blob and the lineage of each of
its definitions, index for index with `defs`. A commit has a row only for a language
file whose blob differs from its first parent's (every language file, for a commit
without parents), so a file's state at a commit is found along its first parents; the
index on (path, blob) finds the candidates.

`events` holds each lineage's events: the commit, the position among the lineage's
events in that commit, the kind, the address after the event and before it, the
identifier pairs of `identifiers_changed`, the lineage a `created` was copied from, and
the score of a guess. `lineage --json` prints them ([`json.md`](json.md)).

## The dependency file

Beside the store is a second SQLite file: the store's file with the extension `deps.db`
in place of its own (`.git/leyline/store.deps.db`; beside the file `--store PATH`
names, the same: `x/store.db` gives `x/store.deps.db`). It holds what an indexer said
about a tree (design 8.6), and one thing derived from it: the table of names.

Its first table, `positions`, has a row for each tree indexed under each language,
encoded as bytes behind a version byte: the files of the tree the indexer was not shown,
each with its line of why, in the order recorded; then, for each file the index has a
document for, each name's byte range and what the index says it is; then the same for
each occurrence that defines its symbol; then each implementation the index marks (the
symbol defined at these places implements that one, defined in the tree or outside it),
sorted. The row's version byte is 2. The key of a row is
the commit's root tree id, the language, the indexer's name and the version it gives, the
mode it was run in (`isolated`), and the fingerprint of the language's `deps.toml` hashed
with the version of what the engine computes from an index (`POSITIONS_VERSION`, now 3)
and with the files left out by request, when there are any: the files of the ignore set
and those a `diff` asks to leave out (below), as two lists, each sorted. With none left
out, the key is what it was before. Two commits with the same tree share a row when they
leave out the same files. The first row stored for a key is kept.

Its second table, `failures`, has the same key and a row for each key whose last run
failed: the bytes of what the run said, which the file does not read (the kind of
failure, its reason, the budget the run had and the files it names, behind a version
byte). The last row stored for a key is kept, and storing a key's `positions` row
removes its `failures` row in the same transaction. The failures of a tree under a
language can be forgotten all at once, whatever the rest of their key.

Its third table, `places`, has the same key and, for each key, the table of every name of
the language's files the engine read: each name's place, what it is and why it was not
settled, the definitions and files, and the paths of the language's files not read
(ignored, over the size limit, not UTF-8 or symbolic links), encoded as bytes behind a
version (`PLACES_VERSION`, now 3). Each name also keeps its kind, the kind of use it is,
read from the syntax where it is written: `import` inside an import line, `call` for
what a call calls, `inherits` for what a base of a class names, and `other` for any
other (see "Lines" under `city` in [`json.md`](json.md)). A name inside an import line
also keeps what the line names there, from what the index says at it: the definitions
of the tree it names, or the module of a file of the tree; for any other name that list
is empty. The city's lines are worked out from this table at each answer, and are not
stored. Beside the bytes is a hash of what else the table was derived from: that
version, each file read with its blob, the paths not read, the file budget, the
language's data and normalisation version, and the bytes of the language's query of
what a call calls (`calls.scm`), when it has one. A table is read only when that hash is
the one the command makes; then no file is read or parsed. Because a kept table is read
without deriving it again, `PLACES_VERSION` moves with any change to what the graph or
the table compute for the same files, not only with a change to the encoding. A key has
one table, the last stored. A table that cannot be read is derived again, and one this
file cannot store is derived again by the next command: neither is a failure.

A table kept under an earlier version, as every table kept before the kinds were added
was, is never read: its hash is
not the one the command makes. It is derived again from the index already stored under
the same key, since neither the version nor `calls.scm` is part of that key, and
replaces the old one. No indexer runs for it. So `calls.scm` can change, like the
version, without costing an indexer run; a change to `deps.toml` changes the key, and
the indexer runs again on every tree asked for.

What the index says depends on the tree, the indexer and the files it was not shown by
request alone, so only a change to that key costs an indexer run: changing the ignore
file runs the indexer again only for the trees where it changes what is exported. The
graph of references and the `meaning` of each definition depend also on the ignore set
and the size limit, which decide the files the engine reads; they are derived again on
every command and never stored. The table of names depends on them too, which is why its
hash holds the files read and those not read.

When a run fails naming a file of the export it could not analyse, the file is left out
of a new export and the indexer runs again, at most five times for one tree; the files
left out are stored in the row as not covered. A run that fails otherwise, ran over its
budget, or named a file that cannot be left out (a sixth, or what is not a file of the
export) is remembered in `failures`, and a later command that would run the indexer on
that tree is told so without running it: unless the run was over a budget smaller than
the one asked now, which runs it again. A run ended by a signal, and what the engine
itself failed at (the export, the lock, this file), are not remembered, and the next
command runs the indexer again. The end of the error output of the last failing run on a
tree, at most 64 KiB, is kept as `errors-<tree id>.txt` in this file's directory, for a
run that left a file out as for one that failed; a failing run that wrote no error output
removes it. It is never read back.

The file has its own `application_id` and schema version (`PRAGMA user_version`, now 3:
it moved from 2 when the `places` table was added).
When its version is not the engine's, it is deleted and created again; a database that
is not a dependency file is never touched: the dependency half cannot be had, and a
command that needs it fails, saying why ([`json.md`](json.md), `diff`). Nothing that
rebuilds the store (a new schema version, a new normalisation version, new data files,
new lineage parameters, a deepened clone) touches this file, so none of those costs an
indexer run.

To run the indexer, the files of the tree that the language's `deps.toml` lists under
`export` (for Python, the `.py` and `.pyi` files: no configuration file of the tree) are
exported to `export-<tree id>` in this file's directory, at most 500,000 files and 2 GiB
(beyond either the dependency half is unavailable), with the indexer's scratch directory
`scratch-<tree id>` beside it. Not every such file is exported: not those the ignore set
matches, not those a `diff` asks to leave out so that its two revisions leave out the
same files, and not those the indexer named in an earlier run on the tree. Both
directories are removed before the run if something is there, and afterwards whatever
happened. One process at a time indexes a tree: it holds an exclusive lock on the file
`lock-<tree id>` in the same directory from removing those directories to storing the
result or the failure, and a process that waited for the lock uses what the other stored
or remembered. The system releases the lock when the process ends, so an interrupted run
leaves none; the lock file stays.

An entry or a remembered failure that cannot be read makes the dependency half
unavailable, with a reason that names this file by its name, not the store.

Like the store, it is a cache: safe to delete at any time. The next command that asks
for the dependency half runs the indexer again for each tree it needs.
