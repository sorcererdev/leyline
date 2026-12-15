# A first structural update, rename: outcome

What was built from `2026-12-14-structural-rename.md`, how it was checked, what the
build changed in the design and the plan, and what waits for the owner. Branch
`structural-rename`, 14 December 2026; the code measured is commit `4c0bfc5`. The
design is `docs/design/2026-12-11-structural-rename.md`; decision and bar numbers below
are its.

**Bar 1 was not met as first worded, and the owner reworded it on 15 December 2026.**
Seven of the 56 renames written on httpx passed both checks and failed httpx's tests.
None of the seven ended with the three lists empty. The bar now says that no rename
that ends with the three lists empty may fail the tests; that is met, 23 of 23. The
detail is under "On frozen code" and "After the build".

## What is built

- **`leyline rename TARGET NEW`** renames one definition and every place that refers to
  it, in the files on disk, or does nothing. `--dry-run` reports and writes nothing.
  It takes a function, a class, a constant or a method; which kinds is language data.
- **Edits come from two sources:** the occurrences HEAD's index gives the target, and
  the names the engine itself settled on the target (a name reached through a star
  re-export, which the index says nothing at). An edit is a whole identifier of the
  parsed file, or a whole entry of an export list.
- **A method is renamed with its family:** every method the index relates to it by
  "implements", up and down. A family that reaches outside the repository, or a class
  on the way whose base is not settled, is a refusal.
- **Three lists say what was not updated:** `not_settled` (places that write the old
  name and that the engine could not settle, and each method of the old name outside
  the family), `mentions` (the old name as a word in text the engine does not read as
  code) and `files_not_read`.
- **Two checks run before anything is written.** Read back: the edited files are read
  as the working folder is read, and every renamed definition must read as renamed at
  its own place, every other change as references updated. Indexed again: the indexer
  runs on the edited tree, and every name must refer to what it referred to at HEAD,
  by the index and by the engine's own graph.
- **The write is all or none.** Every file is prepared beside its place, compared with
  what was read, then moved. A file that differs from HEAD, a link, or an edit that
  takes a file past the size limit is a refusal.
- **Statuses:** 0 written with the lists empty; 3 written with a list not empty; 1
  refused or failed; 2 a wrong request. The JSON is the same bytes for the same request;
  the time each check took is a line on the error stream.
- `docs/json.md` has a section for the command with a part "What the checks cannot
  see"; the README has an example, and says what an interrupted rename leaves.

An answer about a commit is byte for byte what it was.

## How it was checked

Nine planned tasks and two added in the build (4b, the second source of edits; 7a, the
edited tree's dependency half), each built by a fresh builder and reviewed by a fresh
reviewer against its brief. Tasks 3, 4, 6, 7a, 8 and 9 took one round of fixes, task 5
two, the rest none. A review of the whole branch on the most capable model found no
way to lose or corrupt a file and judged the two checks sound in what they compare; it
found two Critical points (the documents claimed more than the first real run showed; a
run still to make, which was made and closed), three Important faults and nineteen
minor ones. One fix wave answered them, in two commits. Its re-review found the code
clean and one fault in the documents, which was corrected without touching code.

On the frozen code the whole suite passes: 1,679 tests, none failed, 56 ignored (the
tests on real histories and with the real indexer, which are run below). The
formatter, the linter and the check that no language is named in the engine's source
pass.

### On frozen code

**Bar 7, commits are untouched.** Each history indexed from nothing with the frozen
binary, and every column of every event compared with the store made before the
working-folder branch:

| | commits | events | differing | time |
|---|---|---|---|---|
| httpx | 1,499 | 15,685 | 0 | 15 s |
| Olifant | 1,038 | 12,358 | 0 | 46 s |
| this repository | 288 | 7,740 | 0 | 5 s |
| Django 5.1 (3,000 commits) | 3,000 | 55,283 | 0 | 85 s |

No expected file changed. One pinned value moved, as planned: the version of the
positions an index is stored with, from 2 to 3. The `[rename]` table added to
`languages/python/deps.toml` changes that file's bytes, which are in the key of a
cached index. So the first dependency question on a repository stored before this
branch runs the indexer again.

**The CI job `corpus`, every step, run locally.** The dependency tests with the real
indexer: 24 passed. The history tests: 12 passed. The folder tests: 3 passed. The
property test passed. The history and diff corpora: 4 passed.

**Bars 1, 3 and 5, httpx with its tests** (`tests/rename_corpus.rs`,
`httpx_renames_pass_its_tests`, ignored by default). Sixty definitions outside the
tests, picked by the rule in `scripts/rename-sample.md`, written down before the first
run. Each is renamed in a fresh clone, as a dry run and then for real, and httpx's
tests are run after each write. **The tests ran without the 94 that need a local
server**, because the port they use was held by another program on the machine: 1,324
of 1,418 tests. The run took 926 s.

| | not methods (40) | methods (20) |
|---|---|---|
| written, the three lists empty | 22 | 1 |
| written, a list not empty | 17 | 16 |
| of those, `not_settled` not empty | 0 | 12 |
| of those, `mentions` not empty | 17 | 14 |
| refused | 1 | 3 |
| the command failed | 0 | 0 |
| the dry run and the real run disagree | 0 | 0 |
| **passed both checks and failed the tests** | **4** | **3** |
| of those, the three lists empty | 0 | 0 |

The refusals: the class `Client`, by the second check, because its name is written
inside a string the type checker reads (`TypeVar("T", bound="Client")`), which the
index says nothing of and the command does not edit; and three methods that implement
a method of the standard library (`Cookies.get`, `Headers.update`, `QueryParams.get`).

The seven that passed both checks and failed the tests:

| renamed | what failed | named by a list |
|---|---|---|
| `LocalProtocolError`, `ReadTimeout`, `UnsupportedProtocol` | a test compares the names of httpx's exception classes with those of the library under it, as text, while it runs | no: `mentions` holds other lines |
| `QueryParams` | a test compares `repr()` with a literal; the class builds its name into the text while it runs | in part: `mentions` names the literal's line, one of 31 |
| `Response.num_bytes_downloaded` | a test reads the attribute on a value the engine could not settle | yes: `not_settled` names the line |
| `URL.path` | the same | yes: `not_settled` names the line |
| `FileField.render` | a loop calls `render` on a value that is one of two unrelated classes; the indexer gives the call to one, and the other class keeps the old name | yes: `not_settled` names the other class's method |

Every rename that ended with the three lists empty, 23 of 23, passed the tests. Every
rename that failed them ended with status 3. In three of the seven the first list names
the place that breaks. In four, the program reads a class's own name as text at run
time, which no index holds. For one of those the mentions list holds the line that
fails, among thirty others; for the three exception classes no list names anything
that fails.

Bar 5: after each of the 56 writes, `changed` showed the target renamed and its users
as `references_updated`, with `body_changed` on no definition beyond the two
exceptions the report counts (a user that also holds an unsettled name of the same
spelling, and the holder of an edited export list).

The checks on httpx: the read back took 0.013 s at the median for what is not a method
and 0.037 s for methods, 0.167 s at most. Indexed again took 5.15 s at the median, 5.6 s
at most; nearly all of it is the indexer.

**Bar 2, Django without its tests** (`django_renames_pass_the_checks`). Twenty
definitions by the same rule, dry runs on Django 5.1 (2,788 Python files) read in
place; its clone was unchanged afterwards. The run took 1,781 s, 89 s a rename.

| | not methods (14) | methods (6) |
|---|---|---|
| would be written, the three lists empty | 0 | 0 |
| would be written, a list not empty | 14 | 5 |
| of those, `files_not_read` not empty | 14 | 5 |
| of those, `mentions` not empty | 11 | 4 |
| of those, `not_settled` not empty | 2 | 4 |
| refused | 0 | 1 |
| the command failed | 0 | 0 |

No rename of Django ends with the lists empty: the indexer cannot analyse one of its
test files, and that file is in `files_not_read` every time. The one refusal,
`ChoiceField.to_python`: a class defined inside a test function overrides the method
it overrides, and the engine reads no definition inside a function, so the family
cannot be completed. The refusal names the file and line of that class.

The read back took 0.007 s and 0.031 s at the median, 0.304 s at most. Indexed again
took 69 s at the median, 70 s at most. Beside the two checks the command spends about
15 s of its own on a repository of this size, so a rename of Django takes a little
under a minute and a half, and a refusal that runs no indexer about 15 s.

**Bar 4, twice the same bytes** (`a_rename_twice_gives_the_same_bytes`): five
definitions of httpx, each renamed in two fresh clones; the four that are written give
the same files and the same report in both, and the fifth is refused in both.

**Bar 6, planted cases** are in the suite: 112 tests in `tests/rename.rs` and the unit
tests of the command's six modules. The cases the design lists were also run by hand
with the real indexer on a planted package (a method family, an import under an alias
with an export entry, a property with its setter, a class in two export lists, a
method that implements one of the standard library's): each behaved as designed, and
`changed` read each write as a rename. One fault was found there; it is under "Found
while measuring".

## What the build changed in the design

Each is written into the design under "Amended in the build". The first two were put
to the owner and approved on 14 December; the rest are rulings.

- **A second source of edits: names the engine itself settled on the target.** Without
  it, renaming httpx's `Client` edited 8 places and none of the 127 tests that use it.
- **The second check also compares what the engine concludes**, not only the index.
- **When a base is known** is read from the engine's graph; no class-to-base relation
  is asked of the index, which does not carry it reliably.
- **The first list** also holds every place the index gives the target where no edit
  was made, with two kinds of place left out; and, for a method, each method of the
  old name outside the family.
- **The read back accepts a guessed link** when it goes to the definition at its own
  place; the rules on what the change may be are unchanged.
- **A place of the target in a file the engine does not read is not compared** by the
  second check; the third list names the file.
- **The time each check took is on the error stream**, not in the report.
- **The kinds a rename takes are language data.**
- Smaller: a target whose file the indexer did not read is refused; an edit past the
  size limit is refused; a refusal for a symbol the engine reads no definition of
  names where it is.

## What the build changed in the plan

- Two tasks added: 4b (edits from the engine's own graph) and 7a (the dependency half
  of the edited tree).
- `written` is true only when files were written; a dry run says false and its status
  tells what the run would give. `family` is a key of the report.
- The plan's `checks` key in the JSON became the line on the error stream.
- The harness runs every rename and fails at its end, naming each rename that passed
  both checks and failed the tests. It takes extra arguments for the tests from a
  variable, which also waives its check that the server tests' port is free.
- The tree-sitter queries are compiled once per language. They were compiled four
  times per file, which cost 72 s before a refusal on Django; it is 15 s now.

## Rulings made in the build

Each is the owner's to reverse. The cost if the ruling is wrong follows each.

- **The base rule** (the graph's reading, no class relation, the walk up through every
  class above a member). Cost: a base whose relation points at another outside class of
  the same name is accepted; more or fewer methods refused, counted above.
- **What the first list leaves out** (a use under an alias an edited import binds; a
  place the engine settled on another definition). Cost: none seen; the second check
  compares those places.
- **A method of the old name outside the family is listed, not refused.** Cost: more
  renames end with status 3. Refusing would stop 45% of httpx's methods and 29% of
  Django's, by a count of names.
- **The read back accepts a guess at the definition's own place.** Cost: none seen;
  the pairing is by place and the second check stands behind it.
- **A place of the target in a file the engine does not read is not compared.** Cost:
  none beyond what the third list already says.
- **Timings on the error stream; `written` false in a dry run.** Cost: one line and
  one key's value.
- **Status 3 is for the three lists only; a link is a refusal; no signal handling.**
  Cost: a user interrupted in the middle of a write reads the README, not a message.
- **The documents were corrected and bar 1 left as worded** in the build. Cost: none.
- **A place that writes the new name before the rename, unsettled, is in no list.**
  Cost: after the rename it reads like a use of the target, unnamed.
- **A file read only in part at HEAD can hold an edit.** Cost: that edit is less well
  checked.
- **A relation from a member to what the index calls a local or a module is not
  kept.** Cost: such a member is renamed as if it implemented nothing.
- **The speed fault went to the fix wave's builder as a second part**, and the files
  are still parsed twice. Cost: about 1.3 s on Django.
- **httpx's tests were measured without the 94 server tests.** Cost: a rename that
  breaks only a server test is not seen. A rerun with the port free takes about twenty
  minutes.
- Smaller: a test of the plan that did not exist was replaced by the one that does; a
  test of task 4b was removed when the read back began to refuse its tree; the review
  of the whole branch was started while the harness's own fix was still being built;
  several minor findings were fixed in their round and not deferred.

## Found while measuring

- **Renaming a property that has a setter over-lists.** The setter's own name is in
  `not_settled` although it was edited, so the rename ends with status 3 where 0 is
  right. The places `users` could not settle are listed without asking whether an edit
  was made there. It erred on the safe side. Not fixed in the build: the process allows
  one fix wave. **Fixed on 15 December 2026**, after the measurements above, on the
  owner's word: a place that holds an edit is not in the first list (branch
  `rename-setter-listed`, built and reviewed apart). With the real indexer on the
  planted package the property is renamed with status 0, and an unresolved call
  elsewhere is still listed. What it changed in the numbers above is under "After the
  build".
- Nothing else. No number moved on any history, and the seven renames of bar 1 are the
  seven the first trial found.

## After the build, 15 December 2026

- **Bar 1 reworded by the owner:** "No rename that ends with the three lists empty may
  fail the tests. A rename that ends with a list not empty and fails them is reported,
  with whether a list names what failed." The design keeps the first wording beside it.
- **The httpx test judges by the bar as reworded.** It fails for a rename written with
  the three lists empty that fails the tests, and as before for a dry run that
  disagrees with its real run and for a command failure. A rename written with a list
  not empty that fails the tests is printed after the totals, with the lists that were
  not empty.
- **The sixty renames of httpx were run again** with the real indexer, on the code with
  the setter fix and the changed test, again without the 94 server tests. The test
  passes. Every count of the table above is the same, and the same seven renames are
  reported, each with a list not empty. One number moved: `BaseClient.base_url`, a
  property with a setter, has two items in its first list where it had three. No rename
  moved from status 3 to status 0: the one rename the fix touched still has other
  items and mentions.

## Known after this

Beside the design's own list, which now holds what the build found:

- A class whose name is inside a string the type checker reads cannot be renamed.
  httpx has six, `Client` among them.
- A method that a class defined inside a function overrides cannot be renamed. Django's
  tests do this to at least five methods of its forms and views.
- On a repository with one file the indexer cannot analyse, every rename ends with
  status 3.
- The command's own time is about 5 ms a file beside the indexer's run.
- The write: a directory on the way replaced by a link between the two comparisons
  leaves the prepared files where the directory was moved. Owner, group and extended
  attributes of a file are not kept.
- The test of a new name allows `_` by a literal in the engine's source, not by
  language data.
- The harness: two addresses could share one log's name; a refusal that is an internal
  error still counts as a refusal, with its reason shown.

## What is left

- **What bar 1 no longer asks.** A rename that ends with a list not empty can break the
  code, and four of the seven did so where no list names the cause. Extending the
  command (edit a name inside a string the type checker reads; say when a sorted export
  list stops being sorted; point out a mention that sits in a comparison) is a later
  step, not designed.
- The owner's word on the rulings above.
- A rerun of bar 1 with the server tests, if wanted.
- Later, not designed: export entries read as references by the whole engine; moving a
  definition; changing a signature; the same for a second language.
