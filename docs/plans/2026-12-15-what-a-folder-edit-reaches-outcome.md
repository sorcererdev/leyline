# What an edit in the working folder reaches: outcome

What was built from `2026-12-15-what-a-folder-edit-reaches.md`, how it was judged, what
the build changed in the design, and what waits for the owner. Branch `folder-reach`,
15 December 2026; the code measured is commit `8391380`. The comparison test was
changed after the first measurement (commits `f492918` and `cadfec7`: the test and its
notes, no product code). The design is
`docs/design/2026-12-15-what-a-folder-edit-reaches.md`; judgment numbers below are its.

**Judgment 1 is met, with eight misses counted apart as indexer noise.** On httpx the
folder's answer leaves out 8 of the 9,730 definitions the 50 commits list. Each was
read. None is reached by anything its commit edited: the commit lists them because the
indexer resolved a name outside the repository differently in its two runs. As first
worded the design excused only its one known limit, and the comparison test failed on
the eight. The owner decided they are counted apart, by rule; the test now passes (see
"The rule for indexer noise").

**The build's whole-branch review found three kinds of edit the design missed.** The
owner chose to close two and state one as a limit. That is built, and it is why the
code measured is not the code the plan's four tasks produced (see "After the review").

## What is built

- **`leyline diff HEAD WORKTREE` lists what the folder's edits reach.** From each
  definition the folder changed, HEAD's uses are followed backwards through HEAD's
  stored table of names. The indexer is not run on the folder and nothing new is stored.
- **The answer has the shape of a commit's.** `through_dependency` has `total`, `causes`
  and `unattributed` as a commit's answer has them, then two fields only the folder's
  has: `basis` (always `"uses_at_head"`) and `cannot_speak_for`. `inputs_changed` is a
  key of the answer. The language's entry has the status `head`.
- **It says how it was made.** The first line of the text output says the uses of HEAD
  are followed and the folder is not indexed.
- **What it cannot speak for is listed, and walked from.** These are the definitions
  whose names may be bound differently in the folder than at HEAD. What is reached only
  through them is in `unattributed`. A definition is in one list only.
- **Three rules decide what it cannot speak for:**
  1. The rule the folder's `users` already applies for what counts as edited.
  2. For a definition the folder added: every definition that writes its own name at
     HEAD, whatever the name was settled on. A name that only binds is not a use; a
     local name counts only in the added definition's own file.
  3. For a changed definition, or one of rules 1 and 2, whose kind its language gives
     as a container: every definition inside it, and every definition inside whatever
     is reached from it and holds members.
- **When HEAD's half cannot be had** the command still answers, with status 0, the lists
  it gave before this step, the reason in the language's entry, and on stderr the
  advice the folder's `users` gives.
- **Only from HEAD.** `diff A WORKTREE` for another `A` answers as before and says why.
  `--no-deps` answers as before. An answer about two commits is unchanged.

## How it was judged

All with the real indexer on the release build of `8391380`, except where a line says
otherwise.

1. **Against the commit's answer, on real history: met, with indexer noise counted
   apart.** The 50 commits before httpx's pinned commit; all 50 compared, none left
   out. The numbers are the same in the run before the rule and the run with it.

   | | Definitions |
   |---|---|
   | Listed by the commits | 9,730 |
   | Reached by the folder's answer | 9,442 |
   | Only in `cannot_speak_for` | 280 |
   | In neither (misses) | 8 |
   | Of the misses, counted as indexer noise | 8 |
   | Of the misses, from the stated limit | 0 |
   | Listed by the folder and not the commit, under a cause | 18 |
   | Listed by the folder and not the commit, apart | 2,533 |

   The eight misses, by commit:
   - `tests/test_main.py:test_download` in three commits. Its text and its uses in the
     repository are the same at both ends. The indexer gave `os.path.exists` as the
     standard library's `exists`, `isdir` or `isfile` in different runs.
   - Five definitions in one commit. The indexer gave methods of `re.Match` as the
     standard library's at the parent and as the repository's at the commit, in
     `httpx/_urlparse.py:quote` and `:urlparse`. The other three use those two.

   The commit's own answer lists all eight with no cause. The rule's evidence for
   each, as the test prints it: `python-stdlib genericpath/exists().` against
   `isdir().` or `isfile().` for the three; `python-stdlib re/Match#...` against
   `repo re/Match#...` for the five.
2. **A folder with no change:** met. `total` 0 and empty lists. The bytes are those of
   `--no-deps` but for the keys `dependency_half`, `through_dependency` and
   `inputs_changed`. The first run on a fresh clone of httpx took 21 s: the history of
   1,499 commits and one indexer run on HEAD.
3. **Twice the same bytes:** met, for the clean folder and for every one of the 50
   commits.
4. **Answers about two commits are what they were:** met. No expected file differs from
   `main`; the suite is 1,768 passed, 0 failed, 57 ignored (1,685 and 56 before: 83 new
   tests and the ignored comparison test); `deps_corpus` passes with the real indexer.
5. **The time on Django** 5.1 with HEAD's half stored, median of five runs:

   | Edit | Time | `--no-deps` | Cannot speak for | Reached |
   |---|---|---|---|---|
   | None | 0.80 s | 0.32 s | 0 | 0 |
   | Five function bodies | 2.77 s | 2.26 s | 0 | 3,437 |
   | One import line added to `django/db/models/query.py` | 2.73 s | 2.24 s | 1,892 | 10,230 |
   | A method named `get` added to a class | 2.77 s | 2.22 s | 3,028 | 15,922 |

   The walk adds about half a second to the syntactic answer.

For the demonstration: editing the body of `httpx/_utils.py:to_bytes` gives "Changed
through a dependency (570)", 6 of them direct.

## The rule for indexer noise

Decided by the owner after the first measurement: a miss that indexer noise explains is
counted apart, by rule. A fixed list could not name such misses, because the indexer's
choice changes from run to run. The rule lives in the comparison test, not in the
product. A miss is noise when all three hold:

- **The commit finds no cause for it.** It is in the commit's `unattributed`.
- **What it uses in the repository is the same at both ends.** This is asked of the
  miss and of every listed definition the commit's own search for causes passes
  through from it. That search never passes through a module, so neither does the rule.
- **A name outside the repository differs.** At least one of those definitions refers
  to other symbols outside the repository at the parent than at the commit.

The test asks `show` for each definition at both ends and runs no indexer for it. A
definition that cannot be shown at an end makes the miss no noise. The test fails on a
miss that is neither noise nor an entry of its list for the stated limit.

The rule was tried on the eight misses of the stored run before it was built, and all
eight satisfied it. Two of them use the module `httpx/__init__.py`, which the commit
lists under a cause; the rule does not pass through it, as the commit's search does
not.

## The extras and their causes

No bar was set before the first measurement. What was measured:

- **Apart: 2,533, in 12 of the 50 commits.** In every commit read, a module's own text
  changed (import lines, top-level statements, definitions moved between files). That
  makes every definition of the file one the answer cannot speak for, and everything
  that uses them is listed. The largest: a commit that moves utilities between two
  files lists 1 definition, and the folder lists 660; "Import ssl on demand" lists 0,
  and the folder 258.
- **Under a cause: 18, in one commit.** Three functions had an import statement moved
  into their body. Their text changed and their meaning did not, since import
  statements are left out of meaning. The folder has no meaning at its end and takes
  every changed definition as a cause.
- **Before the review's two rules** (commit `e444b1b`) the same run gave 9,562 reached,
  160 only in `cannot_speak_for`, 237 under a cause and 2,140 apart, with the same
  eight misses. The rules moved definitions from "reached" to "cannot speak for" and
  added about 170 extras.
- **On Django the answer is very large for some single edits** (the table above): an
  import line in a central file, or an added method with a common name.

## Known limits

- **A name a file gets through another file's import line is not followed.** When that
  line is changed or removed, what uses the name in other files is in neither list. A
  planted test pins this and is to be turned around when the limit is closed.
- **Indexer noise on names outside the repository** makes a commit's answer list
  definitions nothing reaches. This is a weakness of the commit's answer that this step
  found and did not change.
- **The noise rule cannot tell noise from one form of the stated limit.** When the name
  a file gets through another file's import line is itself one from outside the
  repository, and the commit edits that line, the miss has the shape of noise and is
  counted as noise. Each miss counted as noise is printed, and written to the test's
  `definitions.tsv`, with the symbols that differ, to be read.
- **`unattributed` means something else at the folder** than at a commit: reached only
  through what the answer cannot speak for, against no changed definition found. The
  key and the section title are the same; a reader tells them apart by `basis`.
- **`diff` has no `complete` key.** To know whether the folder's answer is whole a
  reader combines `cannot_speak_for`, `held`, `broken`, `inputs_changed` and each
  language's status and files not covered.
- **The first `diff HEAD WORKTREE` on a repository may run the indexer on HEAD**, which
  takes as long as an indexer run.
- **The comparison on httpx is not in CI.** It needs about 51 indexer runs and takes
  about six and a half minutes locally.

## After the review

The whole-branch review of the four tasks found that the design's first "must not
happen" did not hold for three kinds of edit, and that the reference said otherwise.
The cause was in the design, not in the build. Each case was reproduced with the real
indexer on a small repository before anything was changed. The design's section "After
the build" has the finding and the decision.

| Kind of edit | Before | Now |
|---|---|---|
| An override added to a subclass | Callers listed nowhere | Callers in `cannot_speak_for`, their users apart |
| A definition added under an import or a star import of the same name | Users listed nowhere | The same |
| The bases of a class changed | A subclass's member that calls an inherited member listed nowhere | In `cannot_speak_for` |
| An import line edited in a file other files get a name through | Users listed nowhere | Unchanged: the stated limit |

Three further variants of a changed base were checked and needed nothing: an instance
held in a module-level variable, one set as an attribute in `__init__`, and one
returned from a function.

The review's other findings were fixed in the same pass: the walk from the definitions
the answer cannot speak for was one walk per definition and is now one walk; five more
planted tests compare the folder's answer with the commit it becomes; the comparison
test fails when the commits list nothing.

## The plan's nine calls

1. The walk reads HEAD's stored table of names, not the derived graph: as built.
2. HEAD's half is had as the folder's `users` has it: as built.
3. A half that cannot be had does not fail the command: as built, and the advice is now
   printed on stderr.
4. "HEAD" is the commit the folder stands on: as built.
5. The key's fields: as built.
6. A language's entry has the status `head`: as built.
7. The names an added definition may take: **replaced** by the owner's decision after
   the review. Every writer of the name is taken.
8. The sample of judgment 1 is the 50 commits before httpx's pinned commit: as built.
9. The comparison test is not in CI: as built.

## Rulings of the build

Made by the controller while building; each is for the owner to check.

- Where a table of expected values in the plan disagreed with the plan's steps, the
  steps bound. Both doubtful values turned out to hold.
- An added definition's name is matched within its own language's table. A language
  with a file in the folder and none at HEAD is `skipped`, whatever its indexer.
- The review's fixes were done in two passes: first what needed no decision, then the
  owner's decision.
- A local name is taken only in the added definition's own file. The first form of the
  rule left local names out everywhere, on a property only one language's data gives.
- The rule for a changed class also starts from classes the answer cannot speak for,
  and from a class with no members of its own. The second was a correction: the first
  form of the rule missed a class with an empty body, which the real indexer showed
  and the planted test did not.
- Builders shared the main checkout's build folder, because the disk was nearly full.
- The noise rule's three conditions are the controller's wording of the owner's
  decision. It follows the commit's own search for causes, so it does not pass through
  a module. It was built as a change to the comparison test alone.

## Checked before this was written

- The four gates on `8391380`, run by the controller: tests as in judgment 4;
  formatting, lint and the language-neutral check clean.
- Every step of CI's corpus job, run locally on `8391380` with the real indexer:
  `deps_corpus` 24 passed, `corpus` 12, `folder_corpus` 3, the rename property 1, the
  two history tests 2 and 2.
- The README's example was compared with real output.
- After the noise rule: the four gates on `cadfec7`, run by the controller, and the
  comparison on httpx with the real indexer, which passes. The run was on `f492918`;
  `cadfec7` changes the rule's unit tests and the notes only.

## Waits for the owner

- **Whether the extras need a bar.** The numbers are above.
- **The wording of the noise rule,** to check: it is the controller's reading of the
  decision to count indexer noise apart.

## Left as it is

Smaller points the reviews raised and the build did not change: `walk_back` has no note
on what its ids must be; the address and causes cells of the comparison's
`definitions.tsv` are written as they are, with no tab replaced; one test compares the
entry of a language with no indexer with a written value; the text output is tested for
one count of each line only; the comparison test's clone keeps untracked files between
commits, which the commits of the sample do not make.
