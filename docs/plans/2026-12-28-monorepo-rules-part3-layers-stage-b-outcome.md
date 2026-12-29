# Meeting the monorepo's rules, part 3, layers, stage B: outcome

28 December 2026. The design is
`docs/design/2026-12-25-monorepo-rules-part3-layers.md`, the plan
`docs/plans/2026-12-28-monorepo-rules-part3-layers-stage-b.md`. Built on the branch
`layers` by a builder for each of eighteen tasks, each reviewed, with CI on the three
systems read after seven pushes; then a review of the whole branch, one round of fixes
and a review of those. The commit that adds this document changes documents only.
Stage B is the command-line crate. With it the seven crates the design names are
sorted, and part 3 is done.

## What changed

1. **The command-line crate is sorted into the five layers.** Under
   `crates/leyline-cli/src/` the code is in `domain/`, `ports/`, `usecases/`,
   `adapters/` and `cli/`:

   | Layer | Files | What it holds |
   |---|---|---|
   | `domain` | 41 | the reports and answers as data, the rules of the questions and of a rename, which definitions a target names |
   | `ports` | 14 | eleven traits, and two files of structs that lend ports to a use case |
   | `usecases` | 27 | one module a command, and the steps commands share |
   | `adapters` | 31 | the wiring (`Env`), one adapter a port, the live city, the stand-ins for tests |
   | `cli` | 21 | the arguments, the dispatch, every table, line and JSON shape, the words and exit code of every failure |

   Outside the layers are `lib.rs`, `main.rs` and `error.rs`. Before, the crate was 32
   files at the root of `src/`, each command reading git, the store and the disk and
   printing as it went. `scripts/layered-crates.txt` now calls the crate `layered`, and
   `scripts/check-layers.sh` refuses nothing in it.
2. **A command returns data and the command line renders it** (the design's goal 3).
   Each use case has a request type and one function named for the command. It takes
   its ports as type parameters, the repository first, and returns a report of
   `domain/reports/`, an answer, or an error. No use case holds a line for a person, a
   `*Json` type or `serde_json`. The request says what data is wanted and never the
   format: `Format { Text, Json }` is known only in `cli/`.
3. **A failure is data.** `src/error.rs` holds `Error`, every failure that can end a
   command, with the values its message names and no `Display`. Its words and its exit
   code are in `cli/failure.rs`. Every variant has a unit test of its words there.
4. **The lines a command says while it works are a port.** A use case says what
   happened through `Notes`, a method for each thing, with its data. The adapter over
   stderr gives it words; `city --watch` has its own.
5. **Eleven ports were written,** each for something a use case needs that no
   library's port gives: `Notes`, `TypedPaths`, `TypedRevisions`, `StoreFile`,
   `DepsFile`, `Indexers`, `WorkingFolder`, `Clock`, `Environment`, `Installer` and
   `Said`. `docs/layers.md` has the table of what each gives and what implements it.
   Every method of every port has a caller in a use case.
6. **`city --watch` is an adapter.** The server, the watch of the folder and the
   threads are under `adapters/live/`. Each answer is made as `city` makes its own,
   through the same use case. The command line hands it the function that gives a
   failure its words, so the adapter names nothing of `cli/`.
7. **The package has a library beside the program.** `src/main.rs` calls
   `sorcerer_leyline::cli::main` and does nothing else. Every other item is
   `pub(crate)` or narrower, so the compiler still says when nothing calls a function.
   A build that refuses unused code passes.
8. **The use cases have tests of their own,** over stand-ins for the ports
   (`adapters/testing.rs`, compiled only for tests). The stand-ins say every call to
   one recorder, which also takes what the use case says through `Notes`, so a test
   reads in one list what was asked and said, in order.
9. **The order of what a user sees is pinned.** `crates/leyline-cli/tests/order.rs` is
   new: 114 tests, each asserting the whole of stderr, the exit code and the files
   beside the store, for each command and each class of failure. Each task added its
   command's pins before cutting it, with the expectations read from a program of
   `main`'s code.
10. **What stage A left was done first** (Task 1): the check no longer stops reading a
    file at `mod tests;` with a `{` in a comment on the line (its test has 153 cases);
    the repository is the first type parameter everywhere; `ScratchWorkplace` is a
    public name of the dependency crate; the doc comment of `Ran.exported` says what
    the code gives.
11. **`docs/layers.md` describes the command-line crate:** its layers, how a command
    is cut (with `defs` as the example), why the live city is an adapter, what is text
    and where it lives, and the ports. `README.md` names the library.

In figures, before this document: 119 commits on the branch, 183 files changed, 25,281
lines added and 9,255 removed. Outside the command-line crate, 31 files changed, most by a few lines.

## What did not change

- **No answer.** Not a byte of stdout or stderr, not an exit code, not a file made, not
  the order of anything a user can observe. See "How it was proven".
- **No test file that was on `main`.** Nothing under `crates/*/tests` is modified,
  deleted or renamed. One test file was added, `tests/order.rs`.
- **No command, option or default.** No new dependency; no `Cargo.lock` change.
- **The six library crates,** but for Task 1's small changes (24 files, 127 lines
  added, 115 removed) and one new public name.

## New public names

- `leyline-deps`: `ScratchWorkplace`.
- `leyline-cli`: the library `sorcerer_leyline`, whose one exported item is
  `cli::main`. The five layer modules are public paths; nothing else in them is.
- Seven functions of the history crate changed the order of their two type parameters
  (`<S, R>` to `<R, S>`). No caller names them, so none changed.

## Where the result differs from the design and the plan

Each is for the owner to accept or reverse.

1. **The answer of the question commands is its own JSON shape.** The plan's
   constraint is that `cli/` holds every JSON shape. `domain/answer.rs` derives
   `Serialize`, with attributes that name and skip fields, and seven commands (`users`,
   `uses`, `reach`, `changed`, `changes`, `origin`, `copies`) write it as it is. Two
   small domain types beside it do the same. Every other command maps a report to a
   `*Json` type in `cli/`. The design places `Answer` in the domain, and the plan's
   call 1 keeps there the sentences that are values of the JSON; neither says the
   domain carries the attributes. The review of the whole branch called this the
   largest inconsistency across the cuts. It was not changed here: a second type in
   `cli/` touches the bytes of seven commands and is a task of its own (ruling 29).
   `docs/layers.md` says it openly.
2. **The words of one failure are in an adapter.** The words of a dependency half that
   cannot be had are in `adapters/half_words.rs`, because two places say them: the
   failure of a command that needs the half, and the line on stderr of a command that
   goes on without it. `cli/failure.rs` imports them. Every other failure has its words
   in `cli/failure.rs` (ruling 14). The live city solved the same need the other way,
   by being handed the function (ruling 22).
3. **Rules of three commands are called from the wiring.** The refusals of `WORKTREE`,
   the rule that the folder is answered only from the commit it stands on, and the
   root as no path must be decided before the store is made, and a use case is handed
   an open store. After the round of fixes each rule is a function of the domain with
   its own test; the command line and two adapters call it at the old place. The plan
   gave the second to the `city` use case (ruling 28).
4. **A revision resolved late goes through a port of this crate,** `TypedRevisions`,
   where the plan's call 4 says the git port gains `resolve`. The git port is
   implemented in a test file of the history crate, and no test file may change
   (ruling 15).
5. **Ports and methods the plan does not name:** `TypedPaths` (ruling 11), `StoreFile`
   (ruling 2), the struct `RepoView` (ruling 13), `DepsFile::close` (ruling 26),
   `Environment::user_folder` and `Said::installed` (ruling 27). Each exists for an
   order or a lifetime that a pin showed.
6. **No port for `city`'s page.** The plan's Task 11 has `ports/pages.rs`. The command
   line makes the JSON and the page and hands both to an adapter to write; no use case
   would call the port (ruling 19).
7. **`Notes::folder_read` is not on the port.** No use case says it; the wiring does,
   on the adapter. Task 17 measured every port method for a use-case caller and took
   it off.
8. **Smaller shapes:** `Error::FolderNotOn` holds no value (ruling 20); `Dupes` and
   `Defs` carry no flag for a path that matched no file (rulings 3 and 18); the
   request of `rename` carries `head` and `writing` where the plan has `dry_run`.
9. **A task is a file's commands,** where the design says each command is its own
   task (the plan's call 3). `rename` was three tasks.

## How it was proven

1. **The check refuses nothing** with the crate on its list, locally and on Linux in
   CI. Its test passes (153 cases), as do the three other scripts.
2. **The counts.** On the development machine, a Mac, with the crates built anew:
   2,513 passed, 0 failed, 66 ignored. That is `main`'s 2,276, the 114 of
   `tests/order.rs`, and a net 123 more unit tests, of the use cases, the adapters,
   the domain and the failures' words. Formatting and clippy with warnings as errors pass.
3. **The pins.** Each pin of `tests/order.rs` was run against a program of `main`'s
   code before the cut it guards, and passes against the branch. The file passes three
   times in a row, and on Linux, macOS and Windows in CI.
4. **The recordings.** Two fixed lists of commands on the three corpora were recorded
   from the release program of `main`: 306 commands without an indexer (919 files) and
   347 with the real indexer (1,061 files). The first was recorded again after every
   task that cut a command, the second after Tasks 5, 6, 9, 10, 11, 12 and 15, and
   both on the last commit of the tasks and on the code after the round of fixes.
   Each time `diff -r` against `main`'s recording printed nothing.
5. **CI.** Seven runs on the branch were read, each once. On the code after the round
   of fixes (`7855a5a`, run 52448226632) all six jobs passed: `check` on Linux, macOS
   and Windows, `corpus` on Linux, `deps-real` on macOS and Windows. So did all six
   after Tasks 2, 14 and 16. In the runs after Tasks 6, 10 and 13 GitHub cancelled the
   two hosted macOS jobs at fifteen minutes; the Mac's proof for those commits is the
   local suite. In the run after Task 13 `check` failed on Windows: two new pins held
   macOS's and Linux's words (see the lessons). The program was right, the pins were
   corrected in the next task, and the run after it passed. No re-run was asked for.
6. **CI's `corpus` job, locally.** Every test step of the job, in its order, on a
   release build with the real indexer, on the code after the round of fixes: the 24
   tests of the dependency half, the 12 of the corpus, the 3 of the working folder,
   and the live, city, rename, history and diff corpus tests all pass.
7. **Speed** is below: nothing is a tenth slower; the largest difference is 3%.
8. **A release build of the workspace, all targets,** has no warning on the code after
   the round of fixes, built after cleaning the nine crates.
9. **A build that refuses unused code** (`-D dead_code` on the command-line crate, all
   targets) passes, run in a target folder of its own.
10. **By reading.** Each task's review compared the cut command with the old file step
    by step: every failure, every line on stderr and every write in its old place. The
    review of the whole branch read every use case, port and command file and most of
    the adapters, compared the order of steps with `main` for `lineage`, `changed`,
    `dupes`, `changes --since`, the checks of a rename and the write of stdout, and
    found nothing that changes a byte, an exit code, a file made or an order. It
    judged no ruling wrong.

## Speed

The reports the suite prints, on a release build on the development machine, each three
times, the middle kept, with the load read before and after and no sleep in the span.
"Before" is `main`'s code, the "now" column of stage A's table, taken on 25 December;
"now" is the code after the round of fixes.

| | Before | Now |
|---|---|---|
| The facts of httpx, from nothing | 0.695 s | 0.695 s |
| The facts of Olifant, from nothing | 0.651 s | 0.624 s |
| Indexing the history of httpx | 19.65 s | 18.69 s |
| Indexing the history of Olifant | 54.10 s | 53.95 s |
| A lineage on httpx, the median of 50 | 0.106 s | 0.106 s |
| `diff` on httpx from an empty store, history indexed | 19.33 s | 19.18 s |
| `diff` on httpx, both stores empty, two indexer runs | 33.44 s | 33.26 s |
| `diff` on httpx, warm | 1.269 s | 1.278 s |
| The dependency graph, both ends | 0.197 s | 0.197 s |
| The meanings, both ends, both passes | 0.339 s | 0.336 s |
| `changed` on Django, history indexed | 3.7 s | 3.8 s |
| The city of Django | 3.00 s | 3.02 s |
| `city --watch` on Django, the first answer, nothing stored | 86.9 s | 86.3 s |
| `city --watch` on Django, a save to its answer, the middle of five | 2.97 s | 3.01 s |

Nothing is a tenth slower. The largest difference is on `changed` on Django, which the
report prints to a tenth of a second: 3.8 s in each of three runs, where the earlier
runs gave 3.7, 3.7 and 3.8. The machine's load was between 3 and 5 through the twenty
minutes of the runs.

Beside the table, after Task 13 the release program of `main` and the branch's were
run turn about on the live city of Django, with no indexer. A save to its answer, the
middle of five, twice each: 2.96 s and 2.97 s before, 2.98 s and 2.98 s after. The
first answer with nothing stored, on a quiet machine: 90.7 s before, 85.4 s after.

## What rests on reading and not on a run

- **An interrupt of a command other than `city --watch`.** That the files beside the
  store are the old ones when a `rename` is stopped between its two dependency halves
  rests on an adapter test (the dependency file is closed and its log files are gone)
  and a use-case test of the order (ruling 26). A kill at a chosen moment is not
  deterministic in a test.
- **Refusals that only the real indexer reaches** (some of `rename`'s, some of the
  live city's) have tests of their words and of the rule, and no run end to end
  outside the recordings and CI's `corpus` and `deps-real` jobs.
- **`setup` is never run for real** on the development machine. Its use case is
  tested over stand-ins, its lines are pinned with a stand-in installer, and CI's
  `deps-real` job runs it on macOS and Windows.
- **Everything on Windows and Linux** rests on CI.

## Known limits

- **The check reads text, not meaning,** as stage A's outcome says. It does not read
  test modules: test modules under `adapters/live/` import `cli::failure::words`,
  which a source file there may not.
- **The live adapter knows one thing of the command line's framing:**
  `adapters/live/reach.rs` strips the prefix `leyline: ` from the words it is handed.
- **`src/error.rs` names four libraries' error types** (the file watcher's, the
  interrupt handler's, the random source's and the JSON library's), so the type every
  use case returns is not free of them. Two of its variants word one sentence.
- **The `Indexers` port mirrors the dependency crate's signatures.** `find` reads the
  process's environment behind the port, so a test's `Environment` cannot steer it.
- **Some stand-ins cannot fail.** The stand-in indexers are always found and the
  stand-in dependency file always opens, so "indexer missing" and "dependency file
  unusable" are proven only end to end, by `tests/order.rs` and the older tests.
- **`domain/clean.rs`** (text made safe for a terminal) has no caller in the domain,
  the ports or the use cases; the command line and adapters call it.
- **`NotesInForce`** forwards ten methods by hand to the notes in force.
- **A stage of the build is not a stage of history:** some commits hold two cuts, one
  subject miscounts, and one failing test was committed with its fix. Commits are not
  rewritten.

## Smaller notes that stay

From the tasks' reviews, each judged by the review of the whole branch as able to
stay: `Lineage.names` is an `Option` with a default; `changed_between` builds an
`About`; `whole_sizes` is an `Option` read with `expect`; a test of `dupes` is tied to
the order of files; `data_languages` takes a `bool`; `with_their_tables` has an
`expect`; `reach_of` matches twice and an arm of `domain/reports/city.rs` cannot be
reached; `cli/show.rs` hands the whole `Env`; `StdoutLines::ended` returns a copy; a
test of `setup` hands one language twice; `tests/order.rs` has one line of 102
columns.

From the review of the round of fixes: the rule of the folder's commit might sit
better in `domain/through_folder.rs` than in `domain/folder_keys.rs`; and `city --deps`
asks the refusal of `WORKTREE` twice, as it did before, the second time to no effect.

## Lessons of the build

- **A pin written on one system holds that system's words.** Two pins of Task 13
  passed on the Mac and on Linux and failed on Windows, where the program's name ends
  in `.exe` and a path's root is written another way. The program was right. A pin
  takes the system's words from the system at run time, and every later task's review
  looked for the assumption.
- **The order test comes before the cut, and it corrects the plan.** Three times a pin
  showed that a step the plan put first comes after something a user can observe: the
  store of a question at a commit, the path of `defs`, a revision of `index --deps`.
  Each became a small port, so that the use case does the step at the old moment.
- **How long a file is held open is behaviour.** The first cut of `rename` kept the
  dependency file open across the search for the target, where the old code had two
  halves. A stop in between would have left two log files beside the store. The
  task's review saw it by reading; no test had.
- **A plan's order can put a file where the rule forbids it.** The plan moved the
  wiring to the adapters one task before the type it returns existed outside `cli/`.
  The file waited at the root for a task.
- **Rules drift to where the data is.** Three rules of commands ended in the wiring,
  because they must be decided before the store is made and the wiring is what holds
  no store yet. No task's review saw it, since each cut was right in itself. The
  review of the whole branch did.
- **A script of gates must fail when a gate fails,** and a commit is never amended:
  one builder's script printed a failure and exited with success, and one builder
  amended a commit before building on it.

## Rulings made in the build

Each was made by the one who ran the build, where the design and the plan left a
choice. They are the owner's to confirm or reverse. The cost if wrong follows each.

1. The wiring takes a small struct of the four global options, made by the command
   line. *A few lines.*
2. The store is opened where it was opened. Where that is after an observable step
   (a question at a commit), the use case gets it through a port that opens late.
   *One port.*
3. The use case says "no file matches" through `Notes`; `Defs` carries no flag.
   *None.*
4. A typed PATH is made a path of the repository by the command line only where that
   was the first step. *Amended by 11.*
5. The dependency half's data type came in Task 5; files not yet cut kept the old one
   until their task. *None.*
6. The record of a file not covered moved to the domain with `Answer`, under a name
   without `Json`; its bytes stay. *A rename; see the first difference.*
7. A port gets a method in the task whose use case first calls it. *None.*
8. One function stayed in `cli/city.rs` for two tasks so that every commit compiles.
   *None; it is gone.*
9. The build that refuses unused code uses a target folder of its own, removed after.
   *Disk for a few minutes.*
10. The wiring waited at the root of `src/` for one task, until `error.rs` existed.
    *One more move.*
11. For `defs` too the PATH is resolved after the tree is indexed and said, so the use
    case asks a port, `TypedPaths`. *One small port.*
12. The format of an answer is `Format { Text, Json }`, made at the dispatch; the
    tests' shared support is in `adapters/testing.rs`; `Request.under` was renamed.
    *Cheap then, twelve copies later.*
13. `RepoView`, the repository, the options and the notes without the store, is what
    the dependency-half use cases take. *One struct.*
14. `DepsFile::open` returns a failure as data, as the code did in every branch; one
    workplace an asking; the words of a half that cannot be had are in an adapter.
    *See the second difference.*
15. A revision resolved late goes through `TypedRevisions`, not the git port. *One
    small port.*
16. "Repository not found" is not pinned for each command, since what it prints
    depends on where the test's folder is. *Amended by 31.*
17. The functions that make the dates inside the JSON stay in the domain; a time shown
    only in text is the command line's. *A small move.*
18. `Dupes` carries no flag for a path that matched no file. *A field to add.*
19. No port for `city`'s page. *One file, if a use case ever writes it.*
20. `Error::FolderNotOn` holds no value. *None.*
21. What a check of a rename expected and found stays in the domain, as the plan's
    constraints name it. *One more move of sentences, under the stricter reading.*
22. The live adapter is handed the function that words a failure. *The function
    becomes a port.*
23. `changed_request.rs` and `city_description.rs` are adapters: wiring that both the
    command line and the live city call. *None.*
24. Task 14 added port methods one task ahead of their use case, as the plan orders.
    *None; Task 17 measured every method.*
25. "Only `system_clock.rs` reads the system's clock" means the clock a use case is
    timed by; the live adapter's own clocks stay. *None.*
26. The old lifetime of the dependency file is kept: the `rename` use case closes it
    after HEAD's tables are read, through `DepsFile::close`. *One port method; a
    factory of halves replaces it.*
27. `Environment::user_folder` and `Said::installed` stand, beyond the plan. *None.*
28. The review's first finding was fixed in its small form: the rules are the
    domain's, called at the old places. The `city` use case does not take a store that
    opens late. *A later task.*
29. `Answer` as the JSON shape is not changed in this merge and is put to the owner.
    *One more task, with the recordings as proof.*
30. The round of fixes also took a pin of a failed write of stdout for a plain
    command, the split of a function at the 100-line limit, and the small points; it
    did not take the structural points under "Known limits". *Each a later change no
    user sees.*
31. The pin of "not a git repository" for `doctor` stands; it holds on the three
    systems. *None.*

The plan's ten calls, checked against the code by the review of the whole branch:
calls 2, 5, 6, 7, 8 and 10 are as the code is; call 4's last clause was replaced by
ruling 15; call 1 is the first difference above; call 3 is about the tasks; call 9 was
not checked hunk by hunk by that review, and was by Task 1's.

## What is left

- **For the owner:** whether `Answer` should stop being its own JSON shape (one task);
  whether an adapter gets the command line's words one way, handed in, instead of two;
  the rulings and the differences above; and, from stage A, whether the check should
  also refuse the git and database libraries by name in the inner layers, and whether
  CI should build the history crate's `tuning` feature.
- **Later, if wanted:** the `city` use case taking a store that opens late, so that
  its refusals are its own steps; stand-ins that can fail; `Indexers::find` given the
  environment; `error.rs` free of the libraries' error types.
- **For part 4:** the languages come from the monorepo's core, and its platform crate
  replaces Leyline's.
- **Not examined:** speed on Linux and Windows. The review of the whole branch did
  not read the bodies of most of `tests/order.rs`, the test modules, most of the
  domain's rules of the questions and of a rename, or `adapters/rename_write.rs` and
  three files of the live city; each was read by its task's review.
