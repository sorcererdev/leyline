# The store

The store is one SQLite file: `montjoie/store.db` inside the git common directory
(`.git/montjoie/store.db`, shared by linked worktrees), or the file `--store PATH` names.

It is a cache. Everything in it is computed from the repository's objects and the
engine's rules, and nothing else is kept there. It is safe to delete at any time: the
next command computes again what it needs.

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
   Montjoie store (by its `application_id`) is never touched: the command fails.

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
   - the constants of `crates/montjoie-history/src/params.rs`: `MIN_SIZE`,
     `SIMILARITY_THRESHOLD`, `SKELETON_FLOOR`, `MODULE_OVERLAP`, `SHINGLE`,
     `SIMILAR_CANDIDATES`, `REFERENCED_FLOOR`, `WITNESS_SPREAD`;
   - `MAX_FILE_BYTES`, the size over which a file is not read;
   - `EVENTS_VERSION`, now 5, which is raised by any change, in any crate, that can
     alter a stored event, guess, `copied_from` or file state for some history (5: a
     last pass links what every other left, by what the users of a name did);
   - the ignore set: the pattern lines of `.montjoie/ignore` or `--ignore-file`, trimmed,
     without blank lines and comments;
   - for each language: its name, its normalisation version, and the bytes of its
     `language.toml` and `tags.scm`, which decide which files are the language's, which
     directories are left out, what is a definition and what a module is called.

   It does not cover `DUPES_MIN_SIZE` (it changes no lineage) or `--file-budget` (a run
   either fails or gives the result any other budget gives). A grammar is a compiled
   dependency: a change to one that changes a hash comes with a new normalisation
   version.
3. **A shallow clone that was deepened.** A commit whose parent is missing from the
   repository is indexed as if it had none, and is marked. When a later run finds a
   marked commit whose parents are now all present, every commit, state and event is
   cleared and the history asked for is computed again, in that run. The command says so
   on stderr: `montjoie: the history is deeper than when it was indexed (a shallow clone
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
