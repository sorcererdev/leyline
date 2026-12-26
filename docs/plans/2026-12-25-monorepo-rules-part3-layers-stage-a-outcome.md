# Meeting the monorepo's rules, part 3, layers, stage A: outcome

25 December 2026. The design is
`docs/design/2026-12-25-monorepo-rules-part3-layers.md`, the plan
`docs/plans/2026-12-25-monorepo-rules-part3-layers-stage-a.md`. Built on the branch
`layers` by a builder for each of fourteen tasks, each reviewed, with CI on the three
systems read after five pushes; then a review of the whole branch, one round of fixes
and a review of those. The commit that adds this document changes documents only.
Stage A is the six library crates. Stage B, the command-line crate, has its own plan,
written after this stage is merged.

## What changed

1. **Six crates are sorted into layer directories.** Under each crate's `src/` the code
   is in `domain/`, `ports/`, `usecases/` and `adapters/`, a crate having only the
   layers it needs:

   | Crate | `domain` | `ports` | `usecases` | `adapters` | Outside the layers |
   |---|---|---|---|---|---|
   | `leyline-lang` | 14 files | | | | `lib.rs`, `budget.rs` |
   | `leyline-store` | 6 | 4 | | 4 | `lib.rs`, `error.rs` |
   | `leyline-city` | 12 | | | | `lib.rs`, and two files that are not Rust |
   | `leyline-history` | 26 | 2 | 9 | 4 | `lib.rs`, `error.rs`, `tuning.rs` |
   | `leyline-dupes` | 6 | | 2 | | `lib.rs`, `error.rs` |
   | `leyline-deps` | 15 | 2 | 9 | 7 | `lib.rs` |

   The counts are `.rs` files, each layer's `mod.rs` among them. Seventy-seven files
   moved; git shows them as renames.
2. **A check enforces the rule between the layers.** `scripts/check-layers.sh` reads
   the crates that `scripts/layered-crates.txt` calls `layered` and refuses a file
   outside the layer directories, a path from an inner layer to an outer one (in the
   crate or in another Leyline crate), and in the inner layers the names that reach
   files, processes, the environment, the network, the clock and the terminal. Its test,
   `scripts/check-layers-test.sh`, has 151 cases, each asserting the exact line the
   check prints. Both are steps of CI's `check` job on Linux.
3. **Git is behind a port.** `crates/leyline-history/src/ports/repository.rs` holds the
   traits `Repository` (eleven methods: the files of a commit, what changed between two,
   a tree's id, a blob's id and bytes, the size limit, the walk of the history, the
   attached working folder) and `Reader` (one method: read a blob, for work done on
   many threads). `Repo` implements the first, and its reader type, `RepoReader`, the
   second. The use cases of the history, duplicates and dependency crates take the
   repository as a type parameter, `R: Repository`.
4. **The place where the indexer runs is behind a port.**
   `crates/leyline-deps/src/ports/workplace.rs` holds the trait `Workplace`: take the
   lock of a tree, run the indexer on a tree and say what was exported and what came
   back, keep the end of a failed run's errors. A file of 1,360 lines, `tree.rs`, was
   cut along it: the use case in `usecases/deps_of_tree/` (eight files), the
   implementation on the disk in `adapters/scratch_workplace.rs`, and
   `adapters/tree.rs`, which keeps the four public functions (`deps_at`,
   `positions_at`, `places_at`, `edited_tree`) with their signatures and their doc
   comments as they were.
5. **A script records what the program answers.** `scripts/record-answers.sh` runs a
   fixed list of commands of a built `leyline` on the three corpora and writes each
   command's stdout, stderr and exit code: 347 entries with the real indexer. Two
   recordings are compared with `diff -r`.
6. **`docs/layers.md`** says what a layer is, what each may use, where each crate's code
   is, what the two ports hold, how to run the check and what it cannot see.

## What did not change

- **No answer.** See "How it was proven".
- **No public name of `main`.** Each crate's `lib.rs` re-exports at its root the names
  it had, the same items. What was added is under "New public names".
- **No test file that was on `main`.** Nothing under `crates/*/tests` is modified,
  deleted or renamed. Two test files were added (see the differences from the design).
- **Nothing under `crates/leyline-cli`,** no `Cargo.toml`, no `Cargo.lock`, no new
  dependency.
- **The platform crate and the testkit** stay flat, as the list says with its reasons.

## New public names

The layer modules are public, as the design has them, so a `pub` item of a moved file
can now be named by its layer path as well as by its root name. Beside those:

- `leyline-history`: the traits `Repository` and `Reader`; `RepoReader`; the module
  `error`. Three methods that were private to the crate are public through the trait:
  `folder_of`, `within_limit` and `has_all_parents`. Ten functions gained a type
  parameter for the repository: `index_history`, `index_folder_step`, `semantic_diff`,
  `lineages_at`, `file_lineages`, `events_at`, `names_at`, `index_tree`, `defs_at` and
  `language_files`. No caller names their type parameters, so none changed.
- `leyline-deps`: the trait `Workplace` and the types `ToRun`, `Ran` and `RunKind`;
  under `usecases::deps_of_tree`, the four functions over any repository, store and
  workplace. The four at the crate's root, which the command line calls, are as they
  were.
- `leyline-dupes`: the module `error`; `definitions` and `definitions_with` gained the
  type parameter.
- `leyline-lang`: the module `budget`. `leyline-store`: the module `error`.

No public type of the history crate names a type of the git library.

## Where the result differs from the design

Each is for the owner to accept or reverse.

1. **Two test files were added,** where the design's third proof says that in stage A
   nothing under `crates/*/tests` differs from `main`. The plan, approved after the
   design, asked for them: `crates/leyline-history/tests/repository_port.rs` (two tests)
   and `crates/leyline-deps/tests/workplace.rs` (two tests). No existing file changed
   (ruling 1).
2. **Those two files implement the ports,** where the design's call 4 says no double is
   written for a port. The first wraps the real `Repo` and counts the readers it hands
   out. The second is a workplace that is not the disk, and is the only proof that the
   use case runs without one. In source each port has one implementation (ruling 22).
3. **`testing.rs` of the dependency crate is in `adapters/`,** where the design's list
   has it in the domain. One of its functions reaches the runner's process-wide switch,
   which a domain file may not. Its public path, `sorcerer_leyline_deps::testing`, is
   kept (ruling 18).
4. **Two functions take the store as `dyn`,** where the design's call 6 says ports are
   type parameters: `index_tree` and `defs_at` of the history crate, as before this
   work. Their signatures are public and stay. The two ports this stage wrote are never
   taken as `dyn` (ruling 23).
5. **The export of a tree to a directory is not on the git port,** where the design
   says the port has the methods `Repo` has today. After the cut of `tree.rs` only the
   adapter calls it, on `Repo` itself, and a port holds what a use case calls. The same
   holds for `resolve` (ruling 5). Both stay methods of `Repo`.
6. **The duplicates crate has an `error.rs`,** which the plan made conditional. Its one
   error type builds text for a person, and a use case file is not the place for that
   (ruling 24, which reverses ruling 12).
7. **The city crate keeps `page.html` and `live.js` at the root of its `src/`.** They
   are not Rust; the check reads `.rs` files; and a test file that may not change reads
   them by those paths (ruling 7).
8. **The design's first goal names seven crates.** Six are sorted. The seventh, the
   command-line crate, is `pending` on the list and is stage B.

## How it was proven

1. **The check refuses nothing** with the six crates on its list, locally and on Linux
   in CI, and its test passes (151 cases).
2. **The counts.** On the development machine, a Mac, with the crates built anew: 2,276
   passed, 0 failed, 66 ignored. That is `main`'s 2,272 and the four tests of the two
   new files. Formatting, clippy with warnings as errors, and the five scripts pass.
   The history crate also builds and passes with its `tuning` feature, which no step of
   CI builds.
3. **The recordings.** Before the first task the release program of `main` was recorded:
   347 entries, the dependency half with the real indexer among them. The same list was
   recorded again after the sixth, ninth and twelfth tasks, on the finished code, and
   on the code after the round of fixes (`605c4dd`). Each time `diff -r` against
   `main`'s recording printed nothing.
4. **CI.** Five runs on the branch were read, each once. On the code after the round of
   fixes (`605c4dd`, run 51877439413) all six jobs passed: `check` on Linux, macOS and
   Windows, `corpus` on Linux, `deps-real` on macOS and Windows. So did all six one
   run earlier, on the last commit of the fourteen tasks that changed code (`0814c67`,
   run 51867457421). In two earlier runs GitHub cancelled a hosted macOS job for lack of a
   runner; no job failed in any run, and no re-run was asked for.
5. **CI's `corpus` job, locally.** Every test step of the job, in its order, on a
   release build with the real indexer, at `605c4dd`: the 24 tests of the
   dependency half, the 12 of the corpus, the 3 of the working folder, and the live,
   city, rename, history and diff corpus tests all pass. In CI the same job is green.
6. **Speed** is below: nothing is a tenth slower.
7. **A release build of the workspace, all targets,** has no warning at `605c4dd`,
   built after cleaning the nine crates.
8. **By reading.** The review of the whole branch compared the old `tree.rs` with the
   new files step by step (the cache, the remembered failure, the lock, the run, what
   is kept), read every changed line of the moved files, and searched the inner layers
   for a way outside that the check cannot see. It found no reordered statement, no
   moved early return and no changed message.

## Speed

The reports the suite prints, on a release build on the development machine, each three
times, the middle kept, with the load read before and after and no sleep in the span.
"Before" is `main` on 25 December; "now" is the code after the round of fixes.

| | Before | Now |
|---|---|---|
| The facts of httpx, from nothing | 0.680 s | 0.695 s |
| The facts of Olifant, from nothing | 0.656 s | 0.651 s |
| Indexing the history of httpx | 18.65 s | 19.65 s |
| Indexing the history of Olifant | 53.83 s | 54.10 s |
| A lineage on httpx, the median of 50 | 0.106 s | 0.106 s |
| `diff` on httpx from an empty store, history indexed | 19.47 s | 19.33 s |
| `diff` on httpx, both stores empty, two indexer runs | 34.17 s | 33.44 s |
| `diff` on httpx, warm | 1.291 s | 1.269 s |
| The dependency graph, both ends | 0.198 s | 0.197 s |
| The meanings, both ends, both passes | 0.345 s | 0.339 s |
| `changed` on Django, history indexed | 3.9 s | 3.7 s |
| The city of Django | 2.99 s | 3.00 s |
| `city --watch` on Django, the first answer, nothing stored | 86.0 s | 86.9 s |
| `city --watch` on Django, a save to its answer, the middle of five | 2.96 s | 2.97 s |

Nothing is a tenth slower; the largest difference is 5%, on the history of httpx. Its
three runs were 19.82 s, 19.65 s and 18.02 s as the machine's load fell from about 7 to
about 3 over the twenty minutes, so the difference is read as the machine's. The same
table taken before the round of fixes, at a like load, gave 19.68 s for that line
(runs of 19.68, 20.03 and 18.59) and was within 6% on every line.

Beside the table, the release program of `main` and the branch's were run turn about
on the two longest commands. After the ninth task, `index` from an empty store, five
runs each: httpx 19.60 s before and 19.10 s after, Olifant 54.87 s and 54.55 s. After
the twelfth, `index --deps` on httpx with the real indexer, four runs each: 24.66 s
before and 24.50 s after.

## What rests on reading and not on a run

- **The paths the recordings do not take:** an indexer that fails or is stopped under
  the real indexer, two processes asking for one tree, a run directory that cannot be
  made, and everything on Windows. The suite's tests of these, with the stand-in
  indexer, are unchanged and pass on the three systems; that the cut kept them step
  for step rests on those tests and on the review's reading.
- **`setup`, `doctor` and `city --watch`** are not in the recordings. Tests and CI's
  `deps-real` job cover them.
- **`rename --dry-run`** is recorded only with the real indexer, as are the other
  commands that cannot answer without it.

## Known limits

- **The check reads text, not meaning.** A name behind an alias passes it. A refused
  name inside a string is refused. Calls such as `Path::exists`, and the libraries for
  git and for the database, are not on its list: that the git library is named only
  under `adapters/` was checked by search, and no gate holds it. `docs/layers.md` lists
  the forms it misreads; none occurs in the repository.
- **One form still stops the check's reading of a file:** `#[cfg(test)]`, then
  `mod tests;` with a `{` in a comment on the same line (ruling 27).
- **The doc comment of `Ran.exported`** says it holds every exported path. After an
  export that failed partway it holds the paths accepted up to the failing one, as the
  code always gave them (ruling 28).
- **The layer modules are public,** so more can be named from outside a crate than
  `main` allowed. Nothing of that is promised to stay.
- **Text for a person is still built in inner layers** where it was before: the city's
  page and sentences are in its domain, and some use cases format the detail of an
  error. Goal 3 of the design, that a command returns data and the command line
  renders it, is stage B's.

## For the first task of stage B

So that none is lost between the stages:

- The two points just named: the check's cut-off when a `{` stands in a comment after
  `mod tests;`, and the doc comment of `Ran.exported`.
- The order of type parameters differs: the history crate appends the repository
  (`<S, R>`), the duplicates and dependency crates put it first (`<R, S>`,
  `<R, D, W>`). One order is to be chosen where the callers are written (ruling 25).
- Ten doc lines over 100 columns in the six crates, most of them links that grew with
  the layer paths.
- Smaller notes of the tasks' reviews that were left: a loose bound in
  `repository_port.rs` on how many readers are made; `R` naming two unrelated type
  parameters in `usecases/syntactic.rs`; doc links in two files of the language crate
  that go by root names; a helper in `adapters/folder.rs` that is pure and could be in
  the domain; the recording script's path replacement, which would miss a path followed
  by a colon or a quote (none is printed today).

## Lessons of the build

- **A design's list and its rule can disagree.** The design placed a file in the
  domain by name and forbade, by rule, what that file does. The rule won, and the
  difference is written here. A placement list is checked against the rule before a
  plan is written from it.
- **A port is measured again after the last cut.** The export was on the git port
  because a use case called it when the port was written. Nine tasks later only an
  adapter did. No task's review looked back; the review of the whole branch did.
- **A check that stops reading must stop for one reason only.** The cut-off for test
  modules also matched a form that hides everything after it. Each form the check skips
  now has a test case that says what is skipped.
- **A proof that runs for an hour is run from a clean, committed tree with no builder
  at work.** A builder editing a file under a release test would have had cargo build
  another program than the one being proven. The fix builder waited for the proofs.

## Rulings made in the build

Each was made by the one who ran the build, where the design and the plan left a
choice. They are the owner's to confirm or reverse. The cost if wrong follows each.

1. "No test file changes" means no file under `crates/*/tests` is modified, deleted or
   renamed; a new test file is allowed. *Two added files to move or drop.*
2. The result types of the history crate's semantic diff are in its domain, since the
   dependency crate's domain names them. *A small move.*
3. The plan's example of a `super::` chain was wrong by one level; the true form
   stands. *A plan line.*
4. The flags a review found unexercised joined the recording's list: the global
   `--ignore-file` and `--file-budget`, `dupes --level names`, `city --code-limit`, and
   with the indexer `show --deps` and `index --deps`. *A longer recording.*
5. `resolve` is not on the git port: no use case calls it. *One line in a later task.*
6. The fourth task's path change in `check-language-neutral.sh` went with the move, so
   that every commit passes the gates. *None.*
7. The city crate's two embedded files stay at the root of its `src/`. *A move of two
   files.*
8. In the history crate, `lineage/summary.rs` and `lineage/counters.rs` went to
   `domain/lineage/`, and `matching/` to `domain/matching/`. *Two renames.*
9. `ports/repository.rs` names layer paths from the seventh task on, and
   `pub use domain::params;` keeps a public path the command line and three test files
   name. *None.*
10. `Skipped`, which only two adapter files name, stays in the adapters. *None.*
11. The first doc line of the history crate's `lib.rs` was reworded so that the git
    library is named only under `adapters/`. *One doc line.*
12. `GatherError` stays in `gather.rs` while only that file names it. *Reversed by
    ruling 24.*
13. In the dependency crate an `error.rs` is made only if an inner layer would have to
    name an error type that lives further out: `IndexError` moved with `index.rs` into
    the domain, `SetupError` stays with `setup.rs`. *One file move.*
14. `Ask`, the use case's request, stayed in `tree.rs` until the cut; the constants a
    pure function needs went to the domain with it, visible in the crate. *A
    visibility.*
15. A failure to make ready the place of a run stays a different thing, in what the
    port gives back, from a run that failed: the first returns before anything is run
    and touches no error file, as before. *A variant in a domain type.*
16. The adapter gives every file a failed run names within the export. No path read
    the raw name before. *One line to revert.*
17. The suite's count is 2,276 passed, 0 failed, 66 ignored; the testkit was not
    changed for the new tests. *None.*
18. `testing.rs` of the dependency crate is in `adapters/`, whole, with its public path
    kept. *A split of one file.*
19. A doc link that no longer resolved, in `domain/unavailable.rs`, became a code
    span. *One doc line.*
20. Dated files under `docs/design/` and `docs/plans/` keep the paths of their day;
    only the living documents were corrected; `docs/demo.md` was not touched. *An edit
    later, if a living document was missed.*
21. `docs/layers.md` says what the store's `ports/` holds (three traits that were
    traits before) beside the two ports this stage wrote. *None.*
22. The two test files that implement the ports stand, against the design's call 4.
    *Two test files to drop, and with them the proof that the use case runs without
    the disk.*
23. `index_tree` and `defs_at` keep the store as `dyn`. *Two public signatures to
    change, with their callers.*
24. `GatherError` and its text moved to `crates/leyline-dupes/src/error.rs` in the
    round of fixes, on the word of the review of the whole branch. *One file move
    back.*
25. Three of that review's points were not fixed: the order of type parameters waits
    for stage B; a tighter bound on the readers made would pin how the thread library
    splits work and not the code; a test of the tuning feature with its variable set,
    and a CI step that builds that feature, are the owner's to want. *A reorder of
    type parameters on about ten functions; a looser test; a file that CI does not
    build.*
26. What that review set aside without judging is each outside stage A: text built in
    inner layers is stage B's; the size rule behind the git port, and which files a
    run exports being the adapter's, are as the design placed them; reads through the
    shared repository on many threads in two crates are as on `main`; refusing the git
    and database libraries by name, and refusing code after a test module, go beyond
    the design's check. *Each is a known limit here; none changes an answer.*
27. The check's cut-off still fires when a `{` stands in a comment after `mod tests;`.
    Real, rare, and left for stage B's first task. *A file passing unread, if someone
    writes that line.*
28. The doc comment of `Ran.exported` overstates what it holds after a failed export.
    Left for stage B's first task. *A second implementation written from that sentence
    would differ on a failed export.*
29. This document carries the list for stage B's first task. *None.*

Two differences from a brief's wording, beside the rulings: the round of fixes gave a
first doc line to six files where the brief named two, since its own search found six;
and it left one doc line the brief called too long, which was 94 columns.

## What is left

- **For the owner:** the rulings above; the eight differences from the design; whether
  the check should also refuse the git and database libraries by name in the inner
  layers, and refuse code after a test module; whether CI should build the history
  crate's `tuning` feature.
- **Stage B:** the command-line crate, with its own plan: its use cases, its adapters,
  `city --watch` as an inbound adapter, and goal 3, that a command returns data and the
  command line renders it. Its first task takes the list above.
- **For part 4:** the languages come from the monorepo's core, and its platform crate
  replaces Leyline's. The size rule behind the git port and the two functions that take
  the store as `dyn` are looked at again there.
- **Not examined:** speed on Linux and Windows.
