# Decisions

A running log. `docs/PLAN.md` (8 October) is the starting point; where this file
disagrees with it, this file wins. See also
`docs/research/2026-11-14-ecosystem-review.md`.

## Decided, 14 November 2026

1. **Name.** The project is Montjoie, in a private repository under `sorcererdev`. The
   product name may change later. npm and crates.io names are free. (Renamed Leyline in
   December 2026.)
2. **Engine first.** The graph engine is the heart of the project and is built before the
   city. The city is one client of it. Others are Olifant (cross-file rules), cross-repo
   analysis, and AI agents.
3. **Rust** for the engine. The viewer is web technology whatever hosts it.
4. **A real graph database, purpose-built and embedded.** This overturns plan section 7's
   "none needs a query language". The engine has:
   - an in-memory graph with deterministic algorithms run in process;
   - durable storage that holds history and, later, many repositories;
   - a declarative query language (Datalog is the working assumption), so questions do
     not have to be hard-coded.

   It does not adopt a general-purpose graph database product. Kuzu and stack-graphs were
   archived in 2025 and CozoDB is dormant.
5. **Content-addressed definitions, in the manner of Unison.** A definition's identity is
   a hash of its normalised syntax tree together with the hashes of the definitions it
   depends on. Names point at hashes. This gives identity across renames and moves,
   detection of a change in meaning, caching keyed by hash, semantic diffs, and exact
   duplicates across repositories. Plan section 5.4's `bodyHash` is the syntactic half of
   this.
6. **Olifant, Durandal and Alder can be changed** to give Leyline what it needs. Nothing
   has to be relayed through an editor client because of the one-client stdio limit.

## Decided after part 1 of the engine, 14 November 2026

7. **Reordering definitions is an event, not a hash change.** Swapping two definitions in
   a container changes no hash. Part 2 reports it as "reordered within container".
8. **Two things open part 2**, before the history walk: attaching pragmas to their
   definitions (Haskell), and a per-file limit for hostile input with a way to exclude
   files.

9. **A part 4: tests and duplication.** After the dependency half: what each test
   reaches, which tests overlap, which tests a change affects, and near-duplicate code
   grouped into families. Valuable, not imminent. Design section 15.

See `docs/plans/2026-11-14-engine-m1-part1-outcome.md` for everything part 1 decided.

## After part 2 of the engine, 16 November 2026

- **The two defects the last review found were to be fixed before finishing.** Decided
  by the owner on 16 November; done in a second fix round with its own review.

Both questions part 2 left for the owner were answered on 16 November:

- **More matcher work, not 87 percent.** The bar stays at 90 percent of held-out facts,
  measured on fresh facts written blind, with a cap of 10 percent wrong among the links
  the new work adds. Design `docs/design/2026-11-16-matcher-reference-evidence.md`.
- **Finished work is merged locally into `main` and `main` is pushed.** No pull requests
  while the project has one developer.
- **A pair too small to score is never linked by the last pass.** Decided after the first
  tuning grid, from the tuning half only (that design's section 14).

The result, `docs/plans/2026-11-16-matcher-reference-evidence-outcome.md`: the bar is met
in both corpora, by the smallest margin, with nothing reported wrong.

Still waiting for the owner: the other items listed in
`docs/plans/2026-11-14-engine-m1-part2-outcome.md` and in the outcome above.

## After part 3 of the engine, 17 November 2026

- **Part 3, the dependency half, was designed, approved and built** on 17 November:
  design `docs/design/2026-11-17-engine-m1-part3-dependency-half.md`. It is accepted on
  httpx; a 582-file Django project is measured and reported without a bar. Both were
  the owner's choices, as was judging the edges by reading (60 blind facts and 100
  sampled edges per project) on top of the exact checks.
- **The result**, `docs/plans/2026-11-17-engine-m1-part3-outcome.md`: both bars are met
  on httpx, the first exactly (54 of 60) and with three facts found by coincidence; no
  sampled edge was wrong in either project.
- **Ten corrections to the design were made during the build** by the builder's
  rulings, each from a review or a run on real code (that design's section 11, items 15
  to 24). The ones that change what the engine says: a container's `meaning` leaves out
  its members and its imports; a reference to a module writes no `meaning`; a reference
  the index points at a definition of another name is not trusted; only source files
  are exported, within limits, and the engine writes the indexer's configuration
  itself.

Waiting for the owner, from that outcome: whether every reference to a class should
count as a use of its `__init__`; and whether exporting only source files is right.

- **Names a module re-exports are resolved by the engine**, the owner's choice among
  the three that outcome offered, designed, approved and built on 17 November: design
  `docs/design/2026-11-17-star-reexports.md`. A name the index gets wrong after a
  module is looked up in that module's own top-level bindings, star imports included;
  a bare name the index calls a module is looked up in its file's star imports. What
  the engine resolved itself is counted and shown apart from what the indexer resolved.
- **It was judged on fresh httpx facts**, the owner's choice, written blind and with
  part 3's removed. **The result**, `docs/plans/2026-11-17-star-reexports-outcome.md`:
  57 of 59 found (34 without the lookup); none of 100 sampled edges of the lookup wrong,
  nor any of all 1,089 by a script; part 3's facts go from 54 to 59 of 60; the release
  diff's group with no cause from 125 to 4.
- **The review before the freeze changed four rules**, each from a run with the real
  indexer (that design's section 13): the star-imported module is read from the
  statement where the index does not name it, so the result no longer depends on the
  order the indexer visits files; a bare name the file's own top level writes is left
  alone; a bare name stops at the first star import that exports it; "bare" is tested
  on the source.

Waiting for the owner, from that outcome: the bare-name rule is unmeasured on real
code; whether to honour `__all__`; a name that is both a sub-module and a name imported
from it.

- **Which file a module reference means is decided by the import statement**, the
  owner's choice of all the wrong answers of part 3's rule at once, designed, approved
  and built on 18 November: design `docs/design/2026-11-18-module-files.md`. A relative
  import is the file the statement means; an absolute one is the file the index defines
  it in, else a file of that name from the importing file's base directory or the
  root; a module a package re-exports is what the package's own import means. The
  positions keep what the index said, so every store indexes once more.
- **It was judged by an oracle built on Python's own import machinery**, not by blind
  facts, since httpx holds one instance of what it corrects. **The result**,
  `docs/plans/2026-11-18-module-files-outcome.md`: no disagreement among 1,945 decided
  references on httpx nor among 8,299 on a 582-file Django project; httpx's edges
  unchanged; on the Django project the 25 edges that gave a standard-library module a
  project file are gone, and nothing else moved.
- **The build changed the approved design in six places**, each from a run with the
  real indexer (that design's section 13). One reverses a call the owner approved: an
  absolute name is looked for from the importing file's base directory and then the
  root, not from the root only, because a project that does not sit at the root would
  otherwise have lost every module reference.

- **Imports written script-style from inside a directory that is a package stay
  outside references**, the owner's choice on 18 November when shown the cost (a
  project below the root with a stray `__init__.py`, a test importing a sibling helper
  from inside a `tests` package). Finding them again would mean looking in every
  directory above the importing file, which gives an uninstalled package a sibling's
  file: a missing edge was preferred to a wrong one.

The base-directory rule, which reversed an approved call, was accepted by the owner on
19 November. Nothing from that outcome is waiting.

## After part 4a of the engine, 19 November 2026

- **Copies and near copies are built** (`docs/design/2026-11-19-duplication.md`, the
  owner's choice of both tiers among three approaches): `dupes` reports families at
  four levels, identical, the same but for names, the same but for names and values,
  and alike, by the lines they repeat, with test code apart. Nothing is stored and no
  existing hash moved.
- **The result**, `docs/plans/2026-11-19-duplication-outcome.md`: the probe holds (44
  of 44), the exact levels agree with an independent oracle on every function it
  decides on both projects, and `dupes` takes half a second on the 582-file Django
  project. The bar on the alike level is **not met** there: a blind reader found 3 of
  14 families outside tests not copies (migration files and argument set-up), against
  a bar of 10 percent.
- **The alike threshold is 0.8**, settled on httpx alone by a reader's judgement at
  four thresholds.
- **A rule the owner approved was replaced during the build**: which families inside
  other families are listed (design section 13, item 3).

- **Merged as built**, the owner's choice on 3 December when shown the missed bar and
  the replaced nesting rule.

Waiting for the owner, from that outcome: what to do about code written by rote.

## After the dependency half was made to fail loudly, 3 December 2026

- **A command that needs the dependency half and cannot have it fails** (the owner's
  choice, reversing part 3's "degrade"): `diff`, `index --deps` and `show --deps` exit
  1 and say what to do; `--no-deps` is the written choice to go without, and says so at
  the top. `docs/design/2026-12-03-setup-and-fail-loudly.md`.
- **`leyline setup` installs the pinned indexer** into the user's folder, the owner's
  choice among four ways of getting it. It runs `npm ci` from a lockfile the binary
  carries, with install scripts off, and proves the copy before keeping it.
- **"The engine installs and fetches nothing" now excepts `leyline setup`**, and only
  when the user runs it. No other command installs or reaches the network.
- **The indexer is found** by the variable, then `setup`'s copy, then `PATH`.
- The result: `docs/plans/2026-12-03-setup-and-fail-loudly-outcome.md`.

Waiting for the owner, from that outcome: what the engine does when the indexer fails
on one file (three defects found on Django 5.1).

## After a file the indexer cannot analyse, 4 December 2026

- **The engine leaves such a file out and says so** (the owner's choice, over failing
  until the user skips the file): it runs the indexer again without the file, up to
  five files, stores which files the half does not cover, and `show`, `index --deps`
  and `diff` name them. `docs/design/2026-12-03-indexer-failures.md`.
- **A failed run is remembered**; `index --deps --retry` runs it again.
- **A file named in the ignore file is kept from the indexer**, and the files left out
  are part of the key.
- **`diff` leaves the same files out at both revisions**, asking each end again at
  most twice.
- **All four bars were met** with the real indexer, on Django 5.1, httpx and a
  582-file Django project.
- **Three amendments to the approved design were made during the build** (6.4, 6.6,
  6.8); the owner confirmed them with the merge.
- The result: `docs/plans/2026-12-03-indexer-failures-outcome.md`.

## After the question commands, 5 December 2026

- **Seven commands answer one question each** (`users`, `uses`, `reach`, `changed`,
  `changes`, `origin`, `copies`), and every answer says whether it is complete and
  lists what the engine did not settle. `docs/design/2026-12-03-question-commands.md`.
- **The guarantee is a partition, not the indexer's types**: every place that writes
  the target's name is in the answer, in `elsewhere` or in the remainder.
- **Bars 1 and 2 were met** with the real indexer on four keys (httpx, Django 5.1, a
  582-file Django project, and a new key of twenty questions on Django): no true item
  missed, none in `elsewhere`, no answer marked complete that lacks one.
- **Bar 3 (half the tokens of reading, no more items wrong) is not met.** Run with
  the commands on 8 December, one run an arm: 67 and 79 percent of the tokens of
  reading on the two models, and 19 of 24 questions right on each, where reading got
  23 and 24. Every run starts at 47,000 tokens before its first question, which the
  bar counts; net of it the mid-priced model used 46 percent. Of the five questions
  each model lost, two are the key's (Q10, Q11) and two the engine's queued limits
  (Q14, Q18). The owner kept the bar on tokens on 5 December, with the minutes
  reported.
- **A second question takes 0.2 to 0.3 seconds**; the first runs the indexer (6 s on
  httpx, 255 s on Django).
- **Ten amendments to the approved design were made during the build** (section 17);
  they are the builder's rulings and wait for the owner. Among them: `users` of a
  module is refused; in `uses` and `reach` a target stands for everything inside it;
  a file with a syntax error counts as not read.
- **Not built, and owed:** listing the places of `elsewhere` on request.
- The result: `docs/plans/2026-12-05-question-commands-outcome.md`.

## After the two engine limits, 9 December 2026

- **A definition inside an `if`, `try` or `with` statement is a definition**, at the
  top of a file or in a class body, and so is a module-level constant there. On Django
  5.1 that is 253 more definitions of 41,006; none is lost and no address is
  renumbered. `docs/design/2026-12-08-two-engine-limits.md`.
- **A deleted and a created definition of one name are linked as a guess** when each
  is the only unlinked definition of that name on its side, they are of one kind,
  neither is a class, and their code is alike by a quarter. A leading underscore does
  not count (language data).
- **The bar was met, narrowly.** Before the rule was built, two readers judged every
  pair it would link in 3,000 commits of Django and 1,499 of httpx: of 46, 4 are
  wrong (8.7 percent, against one in ten). On frozen code the rule links those 46 and
  changes nothing else. Sixteen pairs the readers judged the same stay unlinked.
- **The two exam questions it was built for now equal their keys** (Django Q14 and
  Q18), and so does httpx Q17. Bars 1 and 2 of the question commands hold as before.
- **Three things wait for the owner**: a name a language mandates (`__init__`) links
  methods of unrelated classes when neither class is linked (2 of the 4 wrong pairs);
  over a range the rule sees more than it was measured on; and it links in Haskell,
  where no reader judged it (4 links in Olifant's history).
- The result: `docs/plans/2026-12-08-two-engine-limits-outcome.md`.

## After the name round asks about containers, 9 December 2026

- **Two same-named methods whose containers are both unlinked are linked by name only
  when the containers have the same name.** The owner chose it over never linking them
  and over leaving the rule as it was, for Rust, where every method of a trait's
  implementation has a mandated name. `docs/design/2026-12-09-name-round-containers.md`.
- **On frozen code it does what was designed and nothing else:** six links in httpx go
  back to created and deleted (two judged wrong, four right); Django and Olifant are
  unchanged. Of the judged pairs, 40 are linked and 2 are wrong.
- The result: `docs/plans/2026-12-09-name-round-containers-outcome.md`.

## After Rust, step one, 10 December 2026

- **Rust is read: definitions and history.** `users`, `uses` and `reach` wait for step
  two, which needs an indexer. `docs/design/2026-12-08-rust-definitions-and-history.md`.
- **An `impl` block is a container named by its header as written,** so a method's
  address is `src/a.rs:impl Display for Foo.fmt`. An item begins at its first
  attribute.
- **The key's bar was missed by one:** 29 of 33 facts right on frozen code, none wrong.
  The four misses are a rename with a rewrite in one commit. The matcher is unchanged;
  changing it is the owner's decision.
- **Rust's normalisation is comments and layout only.** Under another line width 59
  percent of this repository's definitions change hash, from trailing commas and from
  braces around a match arm or a closure body. Whether either becomes a rule is open.
- **A new language makes every existing store compute its history again, once.**
- The result: `docs/plans/2026-12-09-rust-definitions-and-history-outcome.md`.

## After the rename to Leyline, 10 December 2026

- **The engine is Leyline.** The command is `leyline`; the crates are `sorcerer-leyline`
  and `sorcerer-leyline-*`. The owner chose the name and the crates' names knowing that
  `leyline` and `leyline-cli` belong to another project on crates.io. No name is
  reserved there. `docs/design/2026-12-10-rename-to-leyline.md`.
- **Nothing old is read.** `.montjoie/ignore`, `MONTJOIE_*` variables, an old store and
  the old cache folder are not looked at; each is moved or set again by hand, and
  history is computed again once.
- **Data keeps the old name:** the bytes mixed into hashes, the corpus of the engine's
  own history, the fact files, the hashed sample files. No hash moved, and on four
  histories every event is the same before and after.
- The result: `docs/plans/2026-12-10-rename-to-leyline-outcome.md`.

## After the CI fixes, 11 December 2026

CI had been red since 17 November, for four causes. None was a fault in the engine, and
the engine's code did not change.

- **The time bound on finding near-duplicates is 10 s, not 3 s.** A debug build on the
  CI machine takes 3 to 4 s for the 3,500 units; scoring every pair would take about
  14 s there, so the bound still catches that method on CI. On a fast machine it no
  longer does. The sibling test already had 10 s.
- **The dependency tests read the store's entry through a function that exists only for
  tests** (`testing::stored_positions`). The entry itself stays private to its crate.
  Fifteen of the 23 tests with the real indexer had decoded the stored bytes as raw
  positions, which they stopped being when the store began to remember failed runs.
- **"Reach stops at a module" is tested on a planted package, with the real indexer.**
  httpx no longer has a case: its one function used by a module that is itself used was
  an accident. `httpx/__init__.py` holds `try: from ._main import main` and, under
  `except ImportError:`, a fallback `def main()`. The indexer gives the fallback's name
  the imported function's identity, so while the fallback was module code the module
  counted as a user. Since a definition inside a `try` is a definition (8 December),
  the fallback is one of its own and the edge is gone, rightly. On httpx that change
  lost this one edge and gained three true ones (5,012 to 5,014). The httpx test keeps
  its other five cases and takes the sixth if a corpus ever has one.
- **Known, not fixed: a name re-exported through a package's `__init__` by a plain
  import is not followed.** The eleven calls of `httpx.main` in httpx's tests are not
  seen as uses of `httpx/_main.py:main`, before or after 8 December. Not measured on
  the other corpora. It needs a design of its own.
- **A tool kept as an ignored test does nothing when its variable is not set.**
  `list_new_links` needs a second binary named by `LEYLINE_BASE_BIN` and is run by hand.
  CI runs every ignored test of its file, so it had failed the `corpus` job since the
  day after it was added, 17 November, and nothing after it in that job had run since.
  The three causes above came later and were found first.
- The tests with the real indexer are ignored by default and no builder runs them, so
  for a week only CI saw them fail. They now number 24.
- **Before a change is said to fix CI, every step of the failing job is run locally,**
  not the failing step alone. The first fix was reported as the whole of it twice.

## After the working folder, 14 December 2026

- **`WORKTREE` names the files on disk.** The folder is read as a commit on HEAD whose
  record is never stored; `changed` with no revision is `changed HEAD WORKTREE`.
  `docs/design/2026-12-11-working-folder.md`.
- **A file with a syntax error is held whole or not read** (the owner's choice of
  11 December, in place of reading per definition). The answer lists it under `held`
  or `broken` and is not complete.
- **Dependency questions at the folder answer from HEAD's half and say what they cannot
  speak for**, under `edited` and `inputs_changed`. The indexer is not run on the
  folder.
- **Amended in the build, for the owner to confirm:** which definitions count as
  edited. The designed rule left answers marked complete that the commit the folder
  becomes would contradict; the rule now leans to "not complete". The design lists the
  clauses.
- **Measured:** on four histories every event is the same before and after. On httpx
  and on this repository the folder holding a commit on its parent answers as that
  commit, for 99 of 100 commits (one merge left out). On Django the folder costs about
  a quarter of a second more than HEAD.
- The result: `docs/plans/2026-12-11-working-folder-outcome.md`.

## After the structural rename, 14 December 2026

- **`leyline rename TARGET NEW` renames one definition and what refers to it, or does
  nothing.** It is the engine's first command that writes in the working folder.
  `docs/design/2026-12-11-structural-rename.md`.
- **Edits come from HEAD's index and from the names the engine itself settled on the
  target**, and the second check compares what the engine concludes as well as what
  the index says (both approved by the owner on 14 December, in the build).
- **A rename that passes both checks can still break the code.** On httpx, seven of 56
  written renames failed its tests: four where the program reads a class's own name as
  text while it runs, three at places the first list named. None ended with the three
  lists empty, and all 23 that did passed the tests. The documents tell the user to
  run the tests.
- **Bar 1 of the rename's design was reworded by the owner on 15 December:** no rename
  that ends with the three lists empty may fail the tests; one that ends with a list
  not empty and fails them is reported. The httpx test judges so and passes.
- **A place the rename edited is never listed as not settled** (15 December): a
  property with a setter is renamed with status 0.
- **A method of the old name outside the family is listed, not refused.** The indexer
  gives a call on a value of several unrelated classes to one of them. Refusing would
  stop 45% of httpx's methods.
- **What cannot be renamed today:** a class whose name is inside a string the type
  checker reads (httpx's `Client`); a method that a class defined inside a function
  overrides; a method that implements one of the standard library's or of an installed
  package's.
- **Measured:** on four histories every event is the same before and after. On httpx
  the two checks take about 5 s, on Django 5.1 about 70 s, nearly all of it the
  indexer; the command's own time on Django is about 15 s.
- **The kinds a rename takes are language data.** Adding them changed the key of every
  cached Python index, so a stored repository is indexed again on its next dependency
  question.
- The result: `docs/plans/2026-12-14-structural-rename-outcome.md`.

## After what a folder's edits reach, 15 December 2026

- **`diff HEAD WORKTREE` lists what the folder's edits reach, from HEAD's uses.** The
  owner chose this over running the indexer on the folder. The answer has a commit's
  shape, says its basis, and lists apart what it cannot speak for.
- **The users of what the answer cannot speak for are in the answer, apart.** The owner
  chose the promise over a small answer, before the build.
- **An added definition's name is matched against every writer of it.** The owner first
  chose the narrow rule (only names not settled on a repository definition). The
  build's review showed that an override or a shadowing definition then lists nothing,
  and the owner chose the wide rule.
- **The members of a class whose bases may have changed are not spoken for,** nor the
  members of what is reached from it. Decided by the owner after the same review.
- **One stated limit:** a name a file gets through another file's import line is not
  followed.
- **The design's reasoning was wrong in two places and the builder check did not catch
  it.** The whole-branch review did, by reasoning; the real indexer on small
  repositories confirmed it, and later caught a hole in the fix that a planted test
  had passed. A rule about what a name may come to refer to is tried on a real index
  before it is called closed.
- **Measured:** on httpx, of 9,730 definitions 50 commits list, the folder's answer
  leaves out 8, all from indexer noise on names outside the repository, none from the
  folder. On Django the command takes about 2.8 s with HEAD's half stored.
- **Indexer noise is counted apart, by rule.** Decided by the owner after the
  measurement. A miss is noise when the commit finds no cause for it, what it uses in
  the repository is the same at both ends, and a name outside the repository differs.
  A fixed list could not name such misses: the indexer's choice changes from run to
  run. The rule cannot tell noise from the stated limit when the name got through
  another file's import line is one from outside the repository, so each miss counted
  as noise is printed with the symbols that differ.
- **Open:** whether the extras need a bar.
- The result: `docs/plans/2026-12-15-what-a-folder-edit-reaches-outcome.md`.

## After the city of a change, 16 December 2026

- **`leyline city` draws one change as a map.** A page for the browser and the
  description it draws, for two revisions or for the working folder. A file is a block,
  a definition is a building, and what `A` had and `B` has not is an outline at its old
  place. The design was approved by the owner on 15 December and confirmed on 16
  December.
- **What is drawn is plain data.** A crate of its own takes the definitions and the
  list of changes and knows nothing of git or the store, so that the editor can feed
  it later in place of a file.
- **With `--deps` the map lights what the change reaches,** as `diff` finds it, and
  marks the files of which the engine cannot tell. A half that cannot be had fails the
  command; it does not quietly draw less.
- **Measured:** the map holds exactly what `changed` lists on httpx between two tags
  (267 items) and on this repository over 30 commits (898), byte for byte the same
  twice; what is lit equals `diff --deps` on httpx (583 definitions). On Django between
  two tags (38,236 buildings) the command takes 2.9 s with the history indexed, the
  page is 10.4 MB, and it first draws in 68 ms.
- **A page is opened in a browser before it is called done.** A page that threw on
  its first frame passed every gate and a review of its diff, and was found by opening
  it: the suite then read the page only as text. A test now runs the page's script
  under `node`, with stand-ins for the browser and nothing installed
  (`crates/leyline-city/tests/page_script.rs`), in the suite wherever `node` is on the
  `PATH`. It proves the script runs and answers, not what is drawn.
- **A string that a tool decodes is checked by its bytes.** The page's escape for a
  less-than sign was written three times as a bare less-than sign, in the plan, a
  comment and the reference, because the tool that carried the text decoded it.
- **When the engine did not look, it does not say it found nothing.** With `--deps`
  and no language's half had, the sentence of what uses the change is left out.
  Decided in the build, for the owner to confirm, with two other changes a reader
  sees: a block that holds something lit is lit at the far view, and the joins of
  moved things are drawn in the quieter ink.
- **Answered, 17 December 2026:** the owner opened three real changes (a release of
  httpx, a branch of this repository, a folder with an edit) and found that each reads
  as what happened. The branch was merged that day.
- **Open:** the sentences read by someone who does not program; two points of wording
  ("in 1 of 1 files", and a renamed file counted twice among the files).
- The result: `docs/plans/2026-12-16-city-of-a-change-outcome.md`.

## After the city page's polish, 17 December 2026

- **The page shows what the command was given.** The heading reads `0.27.0 .. 0.28.1`
  and not two ids; the description holds both.
- **The page writes no line of its own.** What a reader must be told about how far the
  map can be trusted is made by the engine as `notes`, beside the sentences, in plain
  words, and tested there. A later viewer fed by the description shows the same lines.
- **A file's name is drawn at every zoom when it fits, and the pointer names what it is
  over.** On a large map few names fit from afar; the pointer's label is how the rest
  are read, and it shows a long name whole.
- **Measured:** on Django between two tags the names about double a frame at the far
  view (7.3 ms against 3.3 ms), under the 16 ms of a smooth frame; the first draw is
  unchanged.
- **A build in a worktree under the shared target directory is checked before it is
  trusted.** Cargo keeps one record of a crate's sources for all such worktrees, by a
  path from the target directory, and judged a build fresh against another worktree's
  files. The tests of real history passed against the binary of the day before. Before
  a run counts, the changed crates are cleaned in that profile, and the run shows a
  `Compiling` line or a word only the new code has.
- **For the owner to confirm:** the plan's six calls and the build's eight rulings,
  listed in the outcome.
- The result: `docs/plans/2026-12-17-city-page-polish-outcome.md`.

## After reading code in the city, part A, 17 December 2026

- **The page shows the code of what changed.** The engine cuts each changed definition's
  text from the file at its revision, compares the two ends line by line, and says what
  to fold; the page draws what it is given and compares nothing.
- **The code travels with the page unless told otherwise.** `--no-code` leaves it out,
  and the page says so. `--code-limit` is the most code a page may carry (2,000,000
  bytes by default); past it the command fails.
- **A definition that holds others shows its own lines,** with each member cut after its
  first line. Two things follow that the owner has yet to judge: a member with a
  decorator or an attribute is stood for by that line and not by its name, and a change
  to a member's first line is marked in its holder too.
- **With a reach, a cause lists who uses it directly,** and the page goes there and back.
- **The comparison is bounded** at 20,000 lines left after the common head and tail.
- **Measured:** on httpx the code is 201,527 bytes for 267 items, on this repository
  over 30 commits 759,799 bytes for 898, on Django between two tags 130,928 bytes for
  142; about one entry in thirteen is folded. On Django the code adds 2.5% to the page
  and nothing measurable to the first draw.
- **A style rule is measured in a browser before it is trusted.** The page's tests have
  no layout and pin a rule's text, so a rule that does nothing passes them. A rule for
  the width of the code's rows passed its test and made the page worse; the one that
  works was measured in the live page first.
- **The panel's width can be changed by the reader,** by dragging its left edge or with
  the arrow keys; 360 pixels at the start, and nothing is stored. The owner asked for it
  after seeing the pages.
- **The first city's two points of wording are closed,** on the owner's word: a file
  whose path changed is counted once in `in F of T files`, and one file reads `in the
  only file.` A file is the same file when the engine carries its own definition from
  the old path to the new.
- **For the owner to confirm:** the plan's nine calls and the build's fifteen rulings,
  listed in the outcome.
- The result: `docs/plans/2026-12-17-reading-code-in-the-city-outcome.md`.

## After meeting the monorepo's rules, part 1, 18 December 2026

- **No function is over 100 lines of code,** tests included, as clippy counts them:
  blank lines and comments are not counted. `clippy.toml` sets the threshold, the
  workspace's lints turn `too_many_lines` on for every crate, and the gate's
  `-D warnings` refuses a longer one. There are no `#[expect]` exceptions; one is only
  for a body that is one table of data.
- **A `mod.rs` holds only `mod` and `use` lines.** `scripts/check-mod-rs.sh` is the
  gate, and it runs in CI beside the check for language names.
- **The code is under Apache-2.0,** with `LICENSE` and `NOTICE`; each crate's `license`
  comes from the workspace.
- **Every commit is signed off** from this part on. The earlier ones are left as they
  are until the last part of the move.
- **A split is not a change of behaviour.** A long function became named steps in the
  same order. On the branch's head the answers on real histories are the same, and so
  are the bytes of 70 command lines, four real cities and four stores, each made by the
  binary from before the branch and by the head's.
- **Lesson: a gate that builds in debug does not see a warning that only a release
  build gives.** An import used only under `debug_assertions` was left by one task and
  found when a release build was read. Whoever closes a branch reads a release build
  of every target for warnings first; no gate does it yet.
- **Lesson: a timing counts only on a quiet machine.** One run showed a history
  indexing a sixth slower; the machine's load was the cause, and the same commit
  measured level when repeated. A figure more than a tenth slower is repeated, with the
  load read before and after, before it is believed.
- **For the owner to confirm:** the build's nine rulings, listed in the outcome, and
  whether the one test of the rename that could not run here is run before the move.
- The result: `docs/plans/2026-12-17-monorepo-rules-part1-small-rules-outcome.md`.

## After the live city, 19 December 2026

- **`leyline city --watch` keeps running and a page follows the working folder.** It
  serves on the loopback address, with a token in the printed address and checks of
  where a request says it comes from. It writes no file, and nothing in the working
  tree.
- **The page is given whole descriptions, the ones `leyline city --json` prints.** The
  test of the live city is equality with the command, byte for byte, after each edit.
  Nothing smaller than a description is sent.
- **What travels beside a description is not in it:** the state, the answer's number,
  and whether what the edits reach is in. The description's format did not change.
- **An answer is made when a change is heard, never on a timer:** after 200 milliseconds
  of quiet, or 2 seconds after the first thing heard. What is heard while one is made
  asks for exactly one more.
- **The page never says it is current when it is not.** Its labels come from the last
  state and from what the page holds. So the command ends, with a line and exit code 1,
  when it can no longer hear the folder; it does not go on half-blind.
- **The repository gained no code of its own that differs by operating system.** The
  watcher, the server, the signals and the randomness come from four crates; which way
  the folder is watched is chosen from the watcher's backend when the command runs.
- **The written page changed only inside its script,** and every other command gives
  the same bytes as before the branch.
- **Measured:** a save reaches the page in about 350 milliseconds on httpx and about 3
  seconds on Django; with what the edits reach, about 0.7 and 3.4 seconds. A first
  answer with nothing stored takes 19 and 86 seconds. Over an hour of edits every 3
  seconds on httpx (1,197 of them) the command's memory went from 72,304 to 73,440 KiB.
- **Lesson: a wait that every new event restarts needs a ceiling.** The wait for quiet
  was restarted by each write, so a log written without pause beside the code held
  every answer back while the page said it was following. No task's review saw it; the
  review of the whole branch did.
- **Lesson: a thread that can end must be watched by something.** The thread that makes
  the answers could end, on a closed stderr for one, and the server went on serving the
  last answer. A writer to stderr on such a thread ignores its own errors, and the
  command ends when the thread does.
- **Lesson: what runs only on the developer's system has not run.** Every check of the
  branch was on macOS, and the path Linux takes was fed by hand in unit tests. The
  branch was pushed for CI before it was merged, not after.
- **For the owner to confirm:** the build's rulings, listed in the outcome; the look,
  with the page open while an agent works; whether Django's three seconds call for the
  larger step of sending only what changed.
- The result: `docs/plans/2026-12-18-the-live-city-outcome.md`.

## After meeting the monorepo's rules, part 2, 22 December 2026

- **Leyline builds and passes on Linux, macOS and Windows.** CI's `check` job runs on
  the three with the tools required, and nothing in it may fail.
- **Every question to the operating system is asked in one crate,**
  `crates/leyline-platform`, and `scripts/check-platform.sh` refuses such code anywhere
  else. A function there answers a need and none says which system this is, so no
  caller branches on the system.
- **No test is gated to a system outside that crate.** A test that meets what its
  system can never do says so in one fixed phrase and passes; one that lacks a tool
  fails where the tools are required. Each CI run prints those lines for each system.
  No list of them is compared in CI: a reader compares.
- **One stand-in program written in Rust plays the indexer, the installer and the
  helpers in tests.** No stand-in is a shell script.
- **A stop ends everything a command started, and then the command ends as its system
  ends a stopped program:** on Unix by the same signal, as before; on Windows with exit
  code 130. The indexer runs in a group of its own on both, so that it can be stopped
  with what it started.
- **The tree is not trusted on Windows either.** A child gets a fixed list of program
  extensions and no search of the current folder. An export refuses a name the system
  cannot hold, and one Windows would write under another name or to a device.
- **A release build of every target fails CI on a compiler warning,** on each of the
  three. Part 1's lesson had no gate; this is it.
- **The real indexer is proven on Linux and macOS, not on Windows.** The pinned
  scip-python cannot start there, by a fault of its own (upstream's issue 210, open).
  `leyline setup` on Windows installs it, reports its failure and leaves no copy, and
  CI asserts exactly that, so the job turns red on the day a pinned indexer starts.
  Leyline patches no third party's program and pins no fork.
- **Measured on macOS, before and after:** nothing is a tenth slower. Indexing the
  history of httpx took 18.7 s and takes 19.9 s on a busier machine, 19.3 s on a calmer
  one; a save in `city --watch` on Django reaches its answer in 3.1 s where it took 2.9.
- **Known limits,** each in the outcome: a helper under a path that is not ASCII on
  Windows; a keyboard Ctrl-Break there reaches the indexer too; some held files still
  fail at once in `city --watch` on Windows; line endings on a converting checkout;
  Ctrl-Z on Unix stops `leyline` and not the indexer.
- **Lesson: evidence before a fix.** Twice a failure showed on Windows only. Each time
  a commit that only traced what happened was pushed, read in CI and reverted before a
  fix was written, and each time the cause was not the one guessed.
- **Lesson: a ruling made for one system can move another.** Giving the indexer its own
  process group changed what an interrupt at a terminal does on Unix, and for a while a
  stopped command exited where it had died of the signal. No task's review weighed it
  against "no answer moves on Linux or macOS"; the review of the whole branch did.
- **Lesson: a test that returns early must say so where a run shows it.** A list made
  by search missed eight. The list is now read from what each run prints.
- **Lesson: a job that asserts a failure must assert its reason.** The Windows job
  first passed on any failure of the indexer's check.
- **For part 4:** the monorepo's platform crate replaces this one. Its answer for the
  user's cache folder on macOS is another place than Leyline's, and its process code
  is `process-wrap`'s, where this one calls the system directly.
- **The owner accepted the Windows limit as it stands,** on 22 December 2026: Leyline
  waits for upstream. A patch after install and a pinned fork were offered and not
  taken.
- **For the owner to confirm:** the build's other rulings, listed in the outcome;
  whether the message for an indexer that dies under node should show its error and
  not node's version line, which would change a message on Linux and macOS.
- The result: `docs/plans/2026-12-20-monorepo-rules-part2-three-systems-outcome.md`.

## After meeting the monorepo's rules, part 3, stage A, 25 December 2026

- **Six library crates are sorted into layers:** `domain`, `ports`, `usecases` and
  `adapters` under each crate's `src/`, a crate having only the layers it needs. The
  rule points inward, and `scripts/check-layers.sh` enforces it in CI on Linux. The
  command-line crate is stage B; the platform crate and the testkit stay flat.
- **The check is stricter than the monorepo's** in the four ways the design names, and
  it reads text: an alias passes it, a name in a string is refused. `docs/layers.md`
  says what it cannot see.
- **Two ports were written.** `Repository`, with `Reader`, stands between the use cases
  and git. `Workplace` stands between the dependency half's use case and the place
  where the indexer runs. A use case takes a port as a type parameter. A port holds
  only what a use case calls: the export of a tree and the resolving of a revision
  stay methods of `Repo`.
- **No public type names a type of the git library.**
- **No answer moved.** A fixed list of 347 commands on the three corpora, the real
  indexer's among them, prints the same bytes with the same exit codes as on `main`.
  `scripts/record-answers.sh` makes such a recording, for the next stage and for any
  change that promises the same.
- **No public name of `main` changed,** and no test file of `main`. The layer modules
  are public, so more can be named than before; none of that is promised to stay.
- **Measured on macOS, before and after:** nothing is a tenth slower; the largest
  difference is 5%, on a busier machine.
- **Where the result differs from the design,** each in the outcome and each for the
  owner: two test files were added, and they implement the ports; the dependency
  crate's `testing.rs` is an adapter; two functions still take the store as `dyn`; the
  export is not on the git port; the duplicates crate has an `error.rs`.
- **Lesson: a design's list and its rule can disagree.** The design placed a file in
  the domain by name and forbade by rule what the file does. The rule won.
- **Lesson: a port is measured again after the last cut.** A method was on the git port
  for a caller that a later task moved into an adapter. Only the review of the whole
  branch looked back.
- **Lesson: a check that stops reading must stop for one reason only.** The cut-off
  for test modules also matched a form that hid the rest of a file.
- **Lesson: a long proof runs on a clean, committed tree with no builder at work,** or
  cargo builds another program than the one being proven.
- **For the owner to confirm:** the build's rulings and the differences from the
  design, listed in the outcome; whether the check should also refuse the git and
  database libraries by name in the inner layers; whether CI should build the history
  crate's `tuning` feature.
- The result: `docs/plans/2026-12-25-monorepo-rules-part3-layers-stage-a-outcome.md`.

## After meeting the monorepo's rules, part 3, stage B, 28 December 2026

- **The command-line crate is sorted into the five layers:** `domain`, `ports`,
  `usecases`, `adapters` and `cli` under `crates/leyline-cli/src/`, with `lib.rs`,
  `main.rs` and `error.rs` outside them. The seven crates the design names are sorted,
  and the check refuses nothing in any. Part 3 is done.
- **A command returns data and the command line renders it.** A use case has a request
  and one function, takes its ports as type parameters with the repository first, and
  holds no sentence, no `*Json` type and no `serde_json`. Every table, line, JSON shape
  and failure's words are in `cli/`, with the exceptions named below.
- **A failure is data.** `Error` in `src/error.rs` has no `Display`; its words and its
  exit code are in `cli/failure.rs`.
- **The lines a command says while it works are a port,** `Notes`, a method for each
  thing that happened. Eleven ports were written for the command line, each for
  something a use case needs that no library's port gives. Every method of every port
  has a caller in a use case.
- **`city --watch` is an adapter.** The command line hands it the function that words a
  failure.
- **The package has a library beside the program,** and exports one item,
  `cli::main`. Everything else is `pub(crate)` or narrower, and a build that refuses
  unused code passes.
- **No answer moved.** Two fixed lists of commands on the three corpora, 306 without
  an indexer and 347 with the real one, print the same bytes with the same exit codes
  as on `main`. `crates/leyline-cli/tests/order.rs` is new and pins, for each command
  and each class of failure, the whole of stderr, the exit code and the files beside
  the store, on the three systems. No test file of `main` changed.
- **Measured on macOS, before and after:** nothing is a tenth slower; the largest
  difference is 3%.
- **`Answer` is its own JSON shape.** The answer of the seven question commands is in
  the domain and derives `Serialize`, where every other command maps a report to a
  `*Json` type in `cli/`. It was not changed in this stage: a second type touches the
  bytes of seven commands and is a task of its own, for the owner to want or not.
- **The words of a dependency half that cannot be had are in an adapter,** because a
  failure and a line on stderr both say them. The live city was handed the function
  instead. One way for both is for the owner to choose.
- **Three rules of commands are called from the wiring:** the refusals of `WORKTREE`,
  the rule of the folder's commit and the root as no path. They must be decided before
  the store is made. Each is a function of the domain with its own test.
- **Lesson: a pin written on one system holds that system's words.** Two pins passed
  on macOS and Linux and failed on Windows, where the program's name and a path's root
  are written another way. A pin takes the system's words from the system at run time.
- **Lesson: the order test comes before the cut, and it corrects the plan.** Three
  times a pin showed that a step the plan put first comes after something a user can
  observe. Each became a small port.
- **Lesson: how long a file is held open is behaviour.** A cut that kept the dependency
  file open longer would have left two log files beside the store at an interrupt.
  Reading found it; no test had.
- **Lesson: rules drift to where the data is.** Rules that must be decided before the
  store is made ended in the wiring, which holds no store yet. Only the review of the
  whole branch saw it.
- **For the owner to confirm:** the build's thirty-one rulings and the nine
  differences from the design and the plan, listed in the outcome.
- The result: `docs/plans/2026-12-28-monorepo-rules-part3-layers-stage-b-outcome.md`.

## The record of versions, decided 30 December 2026

- **Every version of every definition is kept for good, with its text,** beside the
  store, which stays a cache. Versions come from saves, from agents' changes, from the
  disk and from commits.
- **The files stay the code that runs.** The record never writes a file.
- **Local only for now, with a remote store kept possible:** no id holds a machine, a
  place on a disk or a number counted in one place.
- **No tables for other concepts.** Notes, reviews and the like are designed when their
  turn comes.
- **The record lives in the user's own folder,** one for each project, not inside `.git`:
  deleting or cloning a project anew does not lose what was never committed. A
  project is known again by a mark in its `.git`, or by its first commit and remote address
  together; where that is not enough the person is asked. Only a person deletes a record.
  The question and the deletion are not built yet.
- **When in doubt, a new record.** Two can be joined later, and never parted. So an address is
  that of `origin` alone, and a folder inside a repository is not the repository's.
- **No remote address is stored,** as it can hold a password: only the BLAKE3 of what is
  compared. The records' files are for the user alone to read.
- **An author is named only for what they surely wrote.** What the record finds, and what a
  change does not say, is nobody's. Each change has an id that its
  maker draws once: handed in again it makes nothing, and no other change is ever dropped.
- **A file that git ignores is never handed in.**
- This takes up two of the directions of 20 December, "a permanent handle for a
  definition" and "history finer than commits" (listed below).
- **For the owner to confirm before real data is written:** what is in each id. A
  step's id is of its text, its parents and its place. Who, when and by what cause are
  notes beside it, all kept: so a rebase makes no new definitions, and two people who
  write the same from the same step made one step with two notes.
- The design: `docs/design/2026-12-30-the-record-of-versions.md`.

## Languages from the core, decided 31 December 2026

The owner decided two things:

- **A grammar not on the machine is fetched at its first use,** as the monorepo's other
  tools do. Leyline's rule that only `setup` uses the network gains this one exception.
- **The tests' grammars are built from the pinned sources by a script,**
  `scripts/test-grammars.sh`, the monorepo's way, not downloaded prebuilt.

The rest are the design's calls, approved with the design:

- **No grammar is compiled into Leyline.** Each is a shared library, loaded at run time
  through the monorepo's core crate, `sorcerer-core`, at exactly 0.17.1. Only the
  grammar comes from the core: Leyline's rule files stay in `languages/`, so no hash
  moved and no store needs rebuilding.
- **How a first use fetches.** The core downloads the library from the monorepo's
  release for its version and checks its SHA-256, from the same release; when that
  fails, it fetches the pinned source with `git` and compiles it with the first of `cc`,
  `gcc` and `clang`. A line on stderr says so first.
- **No test touches the network.** CI runs the script on each system, and one step on
  each system does the real fetch, with an empty cache.
- **A grammar library in the user's cache, or in the folder `LEYLINE_GRAMMARS` names, is
  trusted by its name.** The name holds the revision, the grammar format's number, the
  system and the processor. A library is code that runs inside Leyline; one that was
  downloaded is trusted as far as GitHub's https and the release are.
- **A grammar that cannot be had stops the command,** with exit 1 and the core's reason.
  A command never goes on without a file's definitions: a store filled that way would be
  wrong and nothing would say so.
- **`LEYLINE_GRAMMARS` names a folder** that grammars are loaded from and never fetched
  into: for the tests, and for a machine with no network.
- **A repository's own language folder is never read,** so a repository cannot choose
  the grammar, which is code that runs.
- The design: `docs/design/2026-12-31-monorepo-rules-part4-languages.md`.

Two calls made in the build, after the final review, not the owner's decisions:

- **A relative `LEYLINE_GRAMMARS` is refused.** Found: it was read from the directory
  leyline runs in, normally the repository being read, and a library's file name can be
  computed by anyone, so a repository could carry one there and have it loaded, a
  failure the design names. Leyline now fails every ask for a grammar with a reason
  that says the variable must be an absolute path; `doctor` says each grammar is not
  known. A relative value of the variables the user's cache is found by is ignored, as
  if unset.
- **The core is never let start `git` under git's own variables.** Found: with
  `GIT_DIR` and `GIT_INDEX_FILE` set, as git sets them for a hook in a linked worktree,
  the core's build from source (`git init`, `fetch`, `checkout` in a folder of its
  cache) acted on the user's repository instead: its worktree left at the grammar's
  commit, the repository made shallow, its index rewritten. When any of git's
  repository variables is set, Leyline hands the core the pin with no address, so only
  the download is tried, and a grammar that then cannot be had says which variable
  kept the build from being tried and what helps. The fault is the core's (its `git`
  should drop those variables, as Leyline's own test kit does) and has not yet been
  reported to it.

## After exact lines in the city, 1 January 2027

Piece A of "Scaffolding in the map" (under "Proposed, not yet confirmed"). It is built
on the branch `exact-lines` and is not on `main`: merging it is the owner's word.

What was built:

- **A line is a settled use.** With `--deps`, the city's description has a key `lines`:
  every line between two definitions drawn, with how many names stand behind it by
  kind (`call`, `inherits`, `import`, `other`, and `implied` apart), the sums of those
  lines between files and between areas, the names that could not be followed, and
  which lines are not certain. `docs/json.md` says it all, under "Lines".
- **Each cause of the reach names, for each definition under it, the one it was
  reached through** (`through`), so the page can show the chain of a change.
- **The table of names keeps the kind of each name, and what an import line names.**
  What a call calls is a new data file, `languages/python/calls.scm`. A table kept
  before is derived again from the stored index: no indexer runs (`docs/store.md`).
- **The page draws the lines it is given,** plainly: sums between areas from far, the
  lines of a thing chosen, the chain of a definition chosen, one kind at a time, and
  dashed for a line that is only implied and for one that is not certain.
- **No other answer is to move.** `users`, `uses`, `reach`, `diff`, `changed` and the
  rest are to print what they printed, and the suite holds it for its trees. Measured
  on httpx at the checkpoint, the description without `--deps` differs only by
  `"lines": null`. The recording that compares every answer on the corpora is made
  after the last task. On httpx, with the real indexer, 200 definitions were compared
  with `users`, and every chain and every sum was checked.
- **The look of lines is not designed.** It is the owner's. What the page does now is
  enough to prove the data, and is meant to be replaced.

The owner decided two things:

- **The design and the plan,** approved on 31 December 2026. The design's calls were
  approved with it; the plan's are for the owner to check (listed below).
- **Each row of `lines` is printed on one line,** chosen on 1 January 2027 at the
  plan's checkpoint after Task 6, when only the city of two commits had lines.
  Measured on Django between 5.1b1 and 5.1 (125,641 rows between definitions), the
  printed description was 2.03 times its size before, over
  the plan's limit of twice; and `city --deps` on httpx was 12 to 15 per cent slower on
  a repeat, over the limit of a tenth. With each row on one line the large description
  is 1.37 times its size before, and the small one about 1.1 times. The page carries the
  description compactly, as before.

The design's calls, approved with it:

1. Every settled use is in the description, not only the lines of a change.
2. The kinds are `call`, `inherits`, `import` and `other`, read from the syntax by rules
   in the language's data.
3. An import is a line and not a use: no answer the engine gave before changes.
4. Counts are kept kind by kind; `uses` leaves `import` out.
5. The chain shown is the one of the walk the engine already makes, a shortest one
   through definitions lit under the same cause, the smaller address winning a tie. It
   can be longer than the chain `reach` gives.
6. "Not certain" means a line of HEAD out of a definition whose text the folder
   changed, or one the engine cannot speak for. A name that could not be followed is
   not a line: it is a count on its definition.
7. One kind is shown at a time, or all uses together.
8. No new command: the city with nothing changed is the city at a glance.
9. Lines need `--deps`; without it there are none.
10. Lines are drawn plainly until the owner designs their look.
11. A method that replaces one of a base class is not a line.
12. A name has one kind, an import before a call before a base. A base that is a call
    is a call.
13. A mention of a class gives an implied line to the members it has without their
    being written, kept apart and counted nowhere.
14. Between two commits the lines are those of the later one. Outlines have no lines,
    and a line to a removed definition is left out.
15. With a `PATH`, only lines with both ends drawn are given; the rest are counted, and
    a chain that leaves what is drawn is shown as cut.

The plan's calls, for the owner to check:

1. What a call calls is a new data file, `calls.scm`; `deps.toml` is not touched, since
   a change there would run the indexer again on every tree.
2. The city of two commits also asks for the later commit's table of names.
3. Sums are written between any two files, and between two areas side by side in the
   same folder. Two folders that are not side by side have no sum of their own: their
   parents' holds them.
4. An import of a module is a line to that module's file. A star import names its
   module and nothing more. The second name of `f as g` names nothing.
5. A decorator is not a call in the Python data: in `@d` the name `d` is `other`. In
   `@d(x)` the name `d` is called, and is a `call`. The data file can be widened later
   without touching the engine.
6. The design's second file, for lines too large to open at once, is not built. If the
   description or the speed failed the checkpoint, the build was to stop and the
   figures go to the owner, as they did (above).
7. What the page does until the look is designed (above).
8. Rows are lists of numbers, not objects with names, to keep the description small.
   `version` stays 1.
9. The proof on httpx samples 200 definitions against `users`, not all 1,310.
10. Lines are worked out from the kept table at each answer, and not stored.
11. The existing tests of the two walks compare whole values, so their expected values
    gained `through`.
12. Two existing tests of the order of keys changed their lists, for the new key.

Made during the build, beyond the design and the plan, and not confirmed by the owner:

- **One command asks an indexer its version once.** After the owner's choice above the
  speed was still over, and the printing was not why: one `city --deps` of two commits
  started the indexer program three times only to ask its version (twice before this
  piece). Now a command finds an indexer and asks its version once, for every command
  with the dependency half, not only `city`; a command over several revisions asks it
  once for the whole command. No answer changes. The live city finds
  them again for each answer, so an indexer installed or upgraded while it watches is
  seen at the next refresh. After it `city --deps` on httpx is about a tenth faster than
  before this piece, and on Django about one per cent slower.
- **The lines of a HEAD are not kept,** against the design's words ("worked out once
  and kept"): each answer works them out from the kept table, as the plan's call 10
  says. Measured after the folder had lines, a refresh of the live city on Django went
  from 3.52–3.56 s to 3.65 s with 125,641 rows in the answer: within a tenth.
- **What `not_yet` holds.** At the working folder, a definition the folder added, in a
  language whose table was had at HEAD; between two commits and at the folder, every
  present thing of a file the table did not cover; between two commits, every present
  thing of a language whose table could not be had. In each, what the thing uses is not
  known. An added definition of a language with no table is not in it.
- **A language whose table cannot be had at the later commit,** after its half was
  had, does not fail the command: the reach stands, its present things are in
  `not_yet`, and one line on stderr says so. An error of the store or the repository
  still fails it. The live city writes no such line.
- **A file left out of the later commit's half only to match the earlier commit keeps
  its rows,** since they are settled uses in the later commit's own table, though the
  reach may mark its block as not known. One test holds this, and is the one to turn
  round if the owner rules the other way.
- **What is not certain at the working folder:** a definition that starts a row and
  whose text the folder changed, or that the reach cannot speak for. So every
  definition of a file that does not parse in the folder has its lines out marked. A
  changed definition that starts no row is not named.
- **The page's words beyond the plan's:** `What it uses is not known.` for a thing in
  `not_yet` that the folder did not add, and `1 name here could not be followed.` for
  one name. The page writes the kind `import` as a plain word; the test that forbids the
  page to name another origin keeps its whole list, and takes that word out of the
  page's text in exactly two forms first (a whole quoted string, and the whole text of
  an element). The words are the owner's to change.
- **When the page says what a thing uses is not known.** A present thing's uses are not
  known when it is in `not_yet`, or when the reach marks its file's block not known and
  no row of `between` starts at that block or at any building of its file. For such a
  thing the panel says `What it uses is not known.` (or, for one in `not_yet` the folder
  added, `It has no lines until it is committed.`), and its count leaves off how many
  lines go out. So a thing of a file whose language has no dependency half is not shown
  as using nothing; a file the reach left out only to match the earlier commit, which
  keeps its rows, is counted as any other.
- **One step of a chain is not a row.** The walks of the reach keep a step between two
  parts of one definition, such as a setter whose decorator names the getter, while the
  lines leave such a pair out. So a setter listed under its getter has `through` the
  getter, and that step is no row of `between`. The reach is not changed and no row is
  added; the proof on httpx allows this step, and only this one, not to be a row, and
  counts it.
- **Existing tests changed beyond the two the plan names:** the pinned hash of the
  table's encoding, pinned again when the version moved, as its comment says to; the
  expected values that compare a whole cause gained `through`, and two counts of keys
  moved by one; one assertion that the folder had no lines, replaced by the lines it now
  has.

Not built, and said so: the design's second file (the checkpoint did not need it); the
look of lines; the design's proof of chains at the working folder on a real repository
(the chains are proven on httpx between two commits, and at the folder on small trees).

- The design: `docs/design/2026-12-31-exact-lines-in-the-city.md`. The plan:
  `docs/plans/2026-12-31-exact-lines-in-the-city.md`.

## The platform functions from the core, 2 January 2027

Stage B of part 4. It is built on the branch `languages`. The older sentence in the part 2
section ("**For part 4:** the monorepo's platform crate replaces this one") is the record
of what was thought then; this section says what was done.

- **Two functions are the core's as they are.** `paths::canonical` and
  `paths::set_directory_modified` were the same code, line for line, in Leyline and in the
  core (`sorcerer-core` 0.17.1). The platform crate now hands them on with a `pub use`, so
  the crate's names are kept and no caller changed.
- **The cache folder is the core's answer to what Leyline lets through.**
  `dirs::user_cache_dir` keeps its signature. Leyline's rules are these: a variable that is
  unset, empty or a relative path tells nothing, and each of `XDG_CACHE_HOME`, `HOME` and
  `LOCALAPPDATA` reaches the core only when it is set, not empty, UTF-8 and absolute. Where
  the folder is, and that a value is text, are the core's rules: on every Unix system it is
  `XDG_CACHE_HOME`, else `.cache` under the home; on Windows it is `%LOCALAPPDATA%`.
- **On macOS the user's folder moves.** It was `~/Library/Caches/leyline`. It is now
  `$XDG_CACHE_HOME/leyline` when that is an absolute path, else `~/.cache/leyline`, as on
  Linux. `LEYLINE_HOME` still takes any path. On Windows the place is unchanged
  (`%LOCALAPPDATA%`); the one change there is the bullet on a value that is not UTF-8. The data folder
  (`dirs::user_data_dir`) is unchanged on every system, a value that is not UTF-8
  included (on Windows it reads `LOCALAPPDATA` itself).
- **Nothing looks at the old folder.** Nothing reads, moves or removes
  `~/Library/Caches/leyline`. On a Mac that ran `setup` before, `doctor` says what it says
  on a new machine, and the README says to run `setup` once more; the old folder can be
  removed by hand.
- **A value that is not UTF-8 now tells nothing** for the cache folder, on every system
  (`XDG_CACHE_HOME`, `HOME` or `LOCALAPPDATA`). Before, such a value gave a folder on the
  system that read its variable: `HOME` on macOS, `LOCALAPPDATA` on Windows, `XDG_CACHE_HOME`
  and `HOME` on other Unix systems.
- **`process::start` with `Running` stays Leyline's own.** Reading the core's code shows
  two differences on Windows from what Leyline's comments promise. The core's start sets
  the creation flags to "suspended" alone, so the new console group with Ctrl-C turned off
  is lost. The core's `try_wait` answers "still running" until the whole job is empty, and
  its wait for the job has no limit; Leyline's answers the program's own exit and waits for
  the job five seconds at most. The design had asked for a trial of the core's code in CI
  on the three systems. The owner dropped the trial on 2 January 2027, on what was read.
  The plan's task 4, that trial, is not built. A test in the platform crate now holds that `try_wait`
  answers for the program itself when something it started still runs, so whoever replaces
  `start` at the move meets it.

The calls of the plan (`docs/plans/2027-01-02-monorepo-rules-part4-languages-stage-b.md`)
were approved by the owner as a whole on 2 January 2027, not one by one. The exception is
call 7, which is the owner's own decision, in words, that day.

1. The platform crate keeps its names and hands the core's functions on, so no caller
   changes. The other way, each caller naming the core, is left to the move.
2. `user_cache_dir` keeps Leyline's rule that an empty or a relative value tells nothing,
   by what it passes to the core.
3. A value that is not UTF-8 now tells nothing for the cache folder. `LEYLINE_HOME` still
   takes any path.
4. On macOS `XDG_CACHE_HOME` is read, as the core reads it.
5. On Windows the data folder reads `LOCALAPPDATA` itself, so nothing but the cache folder
   changes in this stage.
6. Nothing looks at the old folder on a Mac: `doctor` says what it says on a new machine,
   and the README says to run `setup` once more.
7. The owner's decision: the trial is not run, and `start` stays Leyline's on what was
   read.
8. The test that `try_wait` answers for the program is kept without the trial: it holds a
   promise that no test held, and that the core's code does not keep on Windows.
9. Stage B is built on the branch `languages`, as the design names one branch for both
   stages.

- The design: `docs/design/2026-12-31-monorepo-rules-part4-languages.md`, "Stage B". The
  plan: `docs/plans/2027-01-02-monorepo-rules-part4-languages-stage-b.md`.

## Proposed, not yet confirmed

- **Where Leyline sits.** It is the third pillar of the Durandal pitch ("organizational
  insight"): the comprehension engine beside Olifant's conventions engine. Durandal is the
  product; Alder is a separate bet.
- **No editor of our own.** The plan's "the floor becomes the editor" is a someday idea.
- **Hosts for the city.** One viewer bundle served on localhost: a browser tab beside any
  editor first, with a small Neovim bridge, then a VS Code webview.
- **Olifant's `plans/*.md` replace Leyline's own plan format.** Leyline draws them.
- **What the city grows into,** noted by the owner on 17 December 2026 after the first
  demo, so that it is not lost. None is designed, and their order against the other
  work is not set. The first is the one the owner said to work on; the rest are for
  later.
  - **A live city:** the code changing is read by the city and updates in real time,
    both for edits in an IDE and for edits done by an agent. Built on 19 December 2026:
    see "After the live city" above.
  - **A proposed view:** an agent's proposal of edits, with an ADR or the like, shows
    up as a proposed view on the city.
  - **Visual effects,** so that one can see things happening: highlighting files,
    for one.
  - **Keys to navigate the city,** in the manner of vim's key combinations.
- **What an editor built on Leyline would need beyond the plans,** noted on 20 December
  2026 from comparing a mock-up of such an editor with `main`. Directions only: none is
  designed or approved, and their order is not set.
  - **Who uses what for more languages.** Only Python has a dependency half. Rust and
    TypeScript have definitions and history, but no `users`, `uses`, `reach` or reach of
    a change. The largest gap.
  - **A permanent handle for a definition,** which records kept outside the engine
    attach to and which follows it through renames and moves. The lineage id is such an
    id inside the engine; no command takes one and says where the definition is now,
    and whether it holds as a permanent handle has not been examined.
  - **History finer than commits:** each save, who or what made it, and the session and
    request behind it.
  - **More edits than rename:** add an argument and pass it down, write one definition
    back to its file, place a new function, manage imports (the hard one, specific to
    each language).
  - **Links across languages, each with its source** (derived, or said by a person):
    for one, a request in TypeScript that reaches a route's handler in Rust.
  - **Calls in order.** `uses` lists what a definition uses, sorted, each once, and
    `reach`'s chain is a shortest one; neither gives the order in which calls are made.
- **Scaffolding in the map,** talked through with the owner on 31 December 2026. The
  goal, in the owner's words: "to be able to do code scaffolding entirely in the map
  view", placing things, drawing lines between them, then filling them in "with simple
  functions or with a generative model". The owner agreed what follows and the order of
  the four pieces. None is designed, and it does not change the order of the work
  towards the monorepo.
  - **What is placed is coarse first:** a service, what may import it, then smaller
    parts inside it. A part carries a name, a signature, a sentence of what it does, or
    any mix of the three.
  - **A line joins two definitions only when one uses the other.** What is affected
    through others is shown as the chain, never as one line. Today the city draws no
    line for what a change reaches: it lights the definitions and says of each only
    whether it uses the cause itself.
  - **A line has a status:** real, planned, a broken promise, or not certain. One kind
    of line is shown at a time. The kinds of use are told apart (import, inheritance,
    call), which the engine does not do today.
  - **A drawn line is a promise, and stays a rule once the code is written.** A rule
    ends only when someone deletes it: a rule whose service or definition is gone is an
    error, not a rule that no longer applies. Whatever fills in code does not edit the
    drawing.
  - **What one places from is the project's own patterns,** the generators of the
    monorepo's Spellbook, by default. A plain box shaped by hand is allowed and says
    that it is a new pattern to decide on; once it works it is offered as a pattern.
  - **The monorepo's tools do the filling:** Spellbook writes files with holes, Conjure
    or Lackey fills them. Either may be changed a little to keep Leyline's rules.
  - **A service is reached by an import for now.** Calls over a network are for later,
    with the owner's idea that the real service could be asked, to find a break.
  - **The order.** A, exact lines: the city draws real uses and chains and tells the
    kinds apart; nothing is placed or written (built on 1 January 2027, not yet on
    `main`: see "After exact lines in the city" above). B, the drawing as rules:
    services, what each lets others import, and promised lines in a file, with a check;
    the file is written by hand at first. C, placing in the map: the page writes the
    drawing. D, filling. A and B need nothing from the monorepo; C and D are easier
    after the move.

## Open

- What the engine proves first, and on which language.
- Which editor the people building this use daily.
- A one-page map of how the Sorcerer projects fit together.
