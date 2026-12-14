# The working folder as a revision: outcome

What was built from `2026-12-11-working-folder.md`, how it was checked, what the build
changed in the design and the plan, and what waits for the owner. Branch
`working-folder`, 14 December 2026; the code measured is the tag
`frozen-working-folder`. The design is `docs/design/2026-12-11-working-folder.md`;
section and bar numbers below are its.

## What is built

- **`WORKTREE` names the files on disk** wherever a command takes a revision it reads
  definitions at: `--at WORKTREE` on `defs`, `show`, `lineage`, `dupes`, `users`,
  `uses`, `reach`, `changes`, `origin` and `copies`, and as the second revision of
  `changed` and `diff`. `changed` with no revision is `changed HEAD WORKTREE`.
- **The folder is read as a commit on HEAD that is never stored.** The files that
  differ from HEAD go through the step a commit goes through: the matcher, the search
  for what a new definition was copied from, the events. The record is held in memory.
  A store that would write it is refused (`FolderNotKept`).
- **A file with a syntax error is held whole or not read.** One that HEAD has at the
  same path is given as HEAD has it and listed under `held`; one that HEAD does not
  have is listed under `broken`. An answer with either is not `complete`, and in text
  each list is named on a line of the error stream.
- **`users`, `uses` and `reach` answer from HEAD's dependency half** and list, under
  `edited`, the definitions of the folder the answer cannot speak for. The indexer is
  never run on the folder. A second key, `inputs_changed`, lists the files the indexer
  would be shown that no language claims and that differ from HEAD's.
- **`diff A WORKTREE` does not look for changes through a dependency**, and says so on
  its first line. `show --at WORKTREE` gives no uses and no users, with a reason that
  names `users` and `uses`.
- `docs/json.md` has a section "The working folder"; the readme has an example.

An answer about a commit is byte for byte what it was.

## How it was checked

Five tasks, each built by a fresh builder and reviewed by a fresh reviewer against its
brief. Tasks 1 and 3 took one round of fixes, task 4 two, tasks 2 and 5 none. A review
of the whole branch on the most capable model found one Critical and ten Important
faults; one fix wave answered them, its re-review found a fault the wave itself had
introduced, and a closing fix of five small items answered that. The closing fix was
re-reviewed: five of five addressed, nothing new.

On the frozen code the whole suite passes: 1,511 tests, none failed, 53 ignored (the
tests on real histories and with the real indexer, which are run below).

### On frozen code

**Bar 6, commits are untouched.** Each history indexed from nothing with the frozen
binary, and every column of every event compared with the store made before this
branch:

| | commits | events | differing | time |
|---|---|---|---|---|
| httpx | 1,499 | 15,685 | 0 | 15 s |
| Olifant | 1,038 | 12,358 | 0 | 45 s |
| this repository | 288 | 7,740 | 0 | 6 s |
| Django 5.1 (3,000 commits) | 3,000 | 55,283 | 0 | 81 s |

Before the branch httpx took 14.6 s and Django 87.5 s. No expected file changed. The
reviewer of the whole branch also ran 76 commands about commits with the binary from
before the branch and with the new one: no byte differed.

**Bars 1 to 3, on real histories** (`tests/folder_corpus.rs`, three tests, ignored by
default, now a step of the CI job `corpus`):

- A clean folder answers as HEAD: 1,310 definitions of httpx and 5,140 of this
  repository equal, nothing in `changed`, `lineage` equal for 20 definitions of each.
- The folder answers as the commit it becomes: 50 of 50 commits of httpx (300 lineages
  compared) and 49 of 50 of this repository (982 lineages; one merge left out). No
  commit of the hundred held a file with a syntax error, and none was changed by git's
  filters on checkout.
- The same folder gives the same bytes twice, and with one thread and with eight.

**Bars 4 and 5** are planted cases in the suite (`tests/folder.rs`,
`tests/folder_questions.rs`).

**The CI job `corpus`, every step, run locally.** The dependency tests with the real
indexer: 24 passed. The history tests: 11 passed and one failed, `list_new_links`, which
fails on `main` for the same cause (it wants a variable that only a person sets); its
fix is on the branch `ci-fix`, not yet merged. The held-out facts are answered as
before: 36 of 40 on httpx, 36 of 39 on Olifant, 29 of 33 on this repository. The folder
tests: 3 passed. The property test and the four invariant tests passed. httpx has the
5,014 edges it had.

**Bar 7, time.** Django 5.1: 2,788 Python files, 41,006 definitions, the history of
3,000 commits stored. Five files edited, one line added in one function of each. One
run each on a laptop; a report, not a bound.

| question | first | again |
|---|---|---|
| `defs --at HEAD` | 1.49 s | 0.25 s |
| `defs --at WORKTREE` | 1.77 s | 0.49 s |
| `changed HEAD~1 HEAD` | 2.66 s | 2.05 s |
| `changed`, folder clean | 1.11 s | 0.45 s |
| `changed`, five files edited | 3.05 s | 2.44 s |
| `diff HEAD WORKTREE` | 2.94 s | |
| `lineage` of an edited definition, at the folder | 1.90 s | |

"First" for `defs` is an empty store. The folder costs about a quarter of a second
more than HEAD on Django: every file under the root is read and hashed on each
command; git's index is not used to skip a file by its size and times. `changed` with
edits costs about what `changed` between two commits costs. With no history stored the
first question indexes it, 85 s here, as the first question about a commit does.

The dependency questions, on the same Django. The real indexer ran once on HEAD (145 s;
it could not analyse one file and ran again without it), and the half was stored. The
target of `users` is `django/utils/functional.py:cached_property`, with 274 users.

| question | first | again |
|---|---|---|
| `users` at HEAD | 0.29 s | 0.26 s |
| `users` at the folder, five files edited | 3.78 s | 2.81 s |
| `uses` at the folder | 2.78 s | |
| `reach` at the folder | 2.81 s | |
| `users` at the folder, the target renamed and no caller updated | 4.13 s | 4.19 s |

A dependency question at the folder costs what `changed` at the folder costs, about
2.5 s more than at HEAD: it reads the stored history and runs the step, which the same
question about a commit does not. With the target renamed, all 274 users are in
`edited`, and looking for other writers of the new name adds about 1.3 s; that search
reads every file in scope. The indexer ran for none of these.

**`users` at the folder, by hand, on httpx with the real indexer.** The target is
`httpx/_utils.py:to_bytes`, with six users at HEAD.

- One user edited, one unrelated function edited, one new function added that calls
  the target: the answer is HEAD's six, `edited` holds the edited user and the new
  function and not the unrelated one, and the answer is not complete. 0.30 s; the
  indexer did not run.
- A second new function that names the target only inside an f-string is in `edited`
  too.
- That folder committed, and the question asked of the commit with the real indexer:
  eight users, the six and the two new functions. Every user the commit has is in the
  folder's answer or in its `edited`. The real indexer does report the name inside an
  f-string, which the rule of section 6 as amended assumes.
- The target renamed in the folder and no caller updated: `changed` gives the one
  definition, as moved from its old name; `users` of the new name gives the eight users of HEAD with all eight in
  `edited`, not complete. 0.30 s.

## What the build changed in the design

Each is written into the design under "Amended in the build". None is the owner's yet.

- **Section 6, which definitions count as edited.** As designed, the rule left answers
  marked `complete` that the commit would contradict: a target moved or renamed, a
  used definition removed, an import changed, a member added to a class on the way.
  The rule now has five clauses (a to e) and per-question additions; the design lists
  them. The effect is that an answer at the folder is "not complete" more often, most
  after an edit to a module's imports.
- **Section 6, a new key `inputs_changed`.** The indexer is shown files no language
  claims. An edit to one changes what the commit's half would resolve, and nothing in
  the design saw it.
- **Section 3, `dupes`.** The design had `dupes` beside `defs`, running no step. It
  reads lineages, so it indexes HEAD's history and runs the step, at the folder as at a
  commit.
- **Section 2, names and ignore rules.** Names are compared as git compares them under
  the repository's settings for composed characters and letter case; the excludes file
  is the one git's configuration resolves. Section 2 also gained the rule that no name
  of HEAD's tree leads the read out of the folder (the Critical finding: a tree entry
  named `..` or `.git` was read).

## What the build changed in the plan

- `Repo::set_folder` beside `with_folder`; `index_folder_step`, which runs the one step
  for `show` and never rewrites the store; `LineageStore::recorded_params` and
  `keeps_unwritten`; `Error::FolderNotKept`.
- `leyline-deps` computes the reached set in one place and exports `reached` and
  `wanted_texts`, so the folder asks "might this text name X" exactly as a commit does.
- The folder's part of the questions is its own file, `question/folder.rs`.
- Three direct dependencies, all already in the lock file, nothing fetched:
  `unicode-ident` (the command), `libc` and `unicode-normalization` (history).
- `index nosuch` and `changes --since nosuch` no longer create an empty store before
  they fail.

## Rulings made in the build

Each is the owner's to reverse. The cost if the ruling is wrong follows each.

- **The widened rule for `edited`** (clauses b to e, the alias names taken from every
  file, a turned-away name counted as a use of each candidate, the additions for
  `reach`). Cost: more answers "not complete" than strictly needed.
- **A renamed target and the module whose import was updated.** A definition whose
  references were updated and that wrote no text of the new name at HEAD is not counted
  as a new writer of it. Cost: a stale binding under a renamed import goes unflagged,
  only where the diff calls it references updated.
- **One notion of "might name X"**, the commit's own. Cost: more definitions listed in
  `edited`.
- **`inputs_changed`.** Cost: one more key, and a hash of those files on each
  dependency question at the folder.
- **`dupes` runs the step.** Cost: one step's time on `dupes --at WORKTREE`.
- **Names as git compares them, letter case folded for ASCII only.** Cost: a rename in
  letter case alone shows as no change on a case-folding file system until committed; a
  rename in the case of a non-ASCII letter shows a second path, as `git status` does.
- **A path the excludes file matches by letter case alone is left out, even where a
  `.gitignore` takes it back.** Cost: one rare file not read.
- **A file HEAD has over the size limit, edited into a syntax error, is `broken`, not
  `held`.** Cost: one branch and one test.
- **At the folder, `skipped` keeps HEAD's counts for paths no language claims.** Cost:
  `defs`'s `skipped` can differ from the commit's by such paths; `complete` and
  `files_not_read` do not.
- **A file already read in part at HEAD is held on any edit until committed**, as
  section 5 is written. Cost: none beyond section 5's.
- **A second, small round of fixes after the one fix wave the process allows.** The
  fault was the wave's own and showed under this machine's default git settings. Cost:
  one more builder run and one short re-review.
- Smaller: the JSON reason that said `--no-deps was given` when it was not, and the
  `indexed history:` line that counted the folder, were fixed though reviewed as minor;
  store tests compare the order of commits, not its number; the planted cases were
  worded where the plan left them open.

## Found while measuring

- **`list_new_links` fails on this branch as on `main`.** The fix is two commits on
  `ci-fix`, which this branch does not hold. Both branches add to `docs/decisions.md`,
  so merging both needs that file joined by hand.
- Nothing else. No number moved on any history.

## Known after this

Beside the design's own list:

- On a `yes`, `reach` shows HEAD's chain. When the folder adds a definition under a
  name a member of the chain already wrote, the commit might choose another.
- The folder reads and hashes every file on each command (bar 7). Using git's index to
  skip unchanged files was left to the builder and not done.
- A name re-exported from one language's file into another's is not among the names
  taken for `users`.
- Git's look-alikes of `.git` on HFS and NTFS are not covered by the rule that keeps
  the read inside the folder. A directory swapped for a link between the check and the
  open is a race the read does not close.
- An input or output error while reading the folder is worded as a git error.
- No test repository uses SHA-256 object ids.
- `files_not_covered` is HEAD's and can name a file the folder deleted.
- The text of `defs` and `show` at the folder names held and broken files on the error
  stream, not in the answer; the JSON carries both.
- The corpus test does not compare lineage for removed definitions, and leaves out a
  commit with a held or broken file without checking the commit's side (none in the
  hundred).

## What is left

- The owner's word on the rulings above, and on merging: this branch and `ci-fix` are
  both unmerged.
- Later, not designed: reading a broken file per definition; running the indexer on
  the folder; the folder as the first of two revisions; text that is not saved.
