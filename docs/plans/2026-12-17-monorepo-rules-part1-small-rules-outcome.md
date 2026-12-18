# Meeting the monorepo's rules, part 1, the small rules: outcome

18 December 2026. The design is
`docs/design/2026-12-17-monorepo-rules-part1-small-rules.md`, the plan
`docs/plans/2026-12-17-monorepo-rules-part1-small-rules.md`. Built on the branch
`rules-part1` by a builder for each of twelve tasks, each reviewed, then a review of the
whole branch, one round of fixes, and a review of those.

## What changed

1. **The repository is under Apache-2.0.** `LICENSE` is the licence's text, `NOTICE`
   holds the monorepo's notice and the attributions the grammars ask for, the workspace
   sets `license` and each crate takes it from there. The README says so.
2. **No `mod.rs` holds code.** Six did: `matching/mod.rs` and `lineage/mod.rs` in the
   history crate and `tests/common/mod.rs` in four crates. Their code is in named files
   beside them. `scripts/check-mod-rs.sh`, whose body is the monorepo's, is a step of CI
   beside the check for language names.
3. **No function is over 100 lines of code,** tests included. 46 were: 26 in code and 20
   in tests, the longest 235 lines. Each became a short function that lists its steps
   and a private function for each step, in the order called. No function is kept long
   under an exception: there is no `#[expect]` for the lint anywhere.
4. **The gate refuses the next long one.** `clippy.toml` sets the threshold, the
   workspace's lints turn `too_many_lines` on, every crate takes the workspace's lints,
   and CI's clippy step denies warnings for every target. A function of 101 lines was
   seen refused and one of 100 accepted. The count is clippy's: lines of code, without
   blank lines and comments.
5. **Every commit of the branch is signed off.** The 408 commits before 17 December
   2026 are left as they are until the last part of the move.

Nothing a command writes or returns changed. No dependency changed: `Cargo.lock` is as
it was.

## The counts

| | Before | Now |
|---|---|---|
| Functions over 100 lines of code | 46 | 0 |
| Exceptions to the length lint | | 0 |
| `mod.rs` files holding code | 6 | 0 |
| The suite | 1,946 passed, 0 failed, 62 ignored | 1,948 passed, 0 failed, 62 ignored |
| `#[allow(clippy::type_complexity)]` | 3 | 2 |

- **No test was split in two.** A long test kept its name and became one test with
  helpers named for what they set up or check. In every test file touched, the lines
  holding an assertion are as many as before or more.
- **Two tests were added,** before the two functions they guard were split. Each pins
  which fault a person is told first when two apply: `the_first_of_two_faults_is_reported`
  (three pairs, at the start of every command) and
  `rename_reports_the_first_of_two_faults` (two pairs, with the working folder seen
  unchanged). Each second fault is shown to be refused when alone.
- **What became more or less visible:** in the lineage, `count` went from `pub(crate)`
  to `pub(super)`, and four helpers that the files of the old `mod.rs` share went from
  private to `pub(super)`. Nothing else.
- **One allowance is new:** in the four tests' `common/mod.rs`, each `pub use FILE::*`
  line carries `#[allow(unused_imports)]`, since each test binary uses part of what
  `common` offers.

## How it was proven

1. **The gates pass** on the branch's head, on a build that was seen to compile the
   branch's code: the formatter, clippy with warnings denied, the check for language
   names, the check of `mod.rs`, and the suite with `LEYLINE_REQUIRE_TOOLS` set
   (1,948 passed, 0 failed, 62 ignored;
   1,946 before the branch).
2. **A release build of every target prints no warning.**
3. **Every step of CI's job on real history passes** on a release build of the head,
   each of 53 tests with the result it had before the branch, and the judgments they
   print are the same lines: the facts on the corpora, the invariants on the real
   histories, the dependency half with the real indexer (49 causes on httpx), the
   working folder, what a folder's edits reach, the five judgments of the city, and the
   rename on Django. The same steps were run after most tasks.
4. **The binary from before the branch and the head's give the same bytes.** Each ran
   70 command lines from empty stores, on httpx between `0.27.0` and `0.28.1`, Django
   between `5.1b1` and `5.1`, and Olifant over its last 40 commits: `city` to files, as
   JSON and under a path; `changed`, `users`, `uses`, `reach`, `diff` with and without
   the dependency half, `defs`, `show`, `index`, `lineage`, `origin`, `changes`,
   `copies`, `dupes` and `doctor`, in text and in JSON; paths that match and paths that
   match nothing, a module asked for its users, unknown names and revisions, a missing
   ignore file, two faults at once, and a folder that is no repository. For all 70,
   stdout (2.85 MB in all), stderr and the exit code are the same; 60 succeed and 10
   are refused. The eight files of four cities are the same bytes, and so are the four
   stores written from empty, the largest of 197 MB.
5. **Each task was read against the code it replaced,** function by function: every
   early exit leaves from the same point with the same value, and nothing is newly
   sorted, collected or turned from a list into a map where order reaches an answer.
   The review of the whole branch read the riskiest splits whole, before and after,
   and found none of the design's four failures.

## Speed

The reports the suite prints, on a release build, each three times, the middle kept.
The machine's load was read before and after.

| | Before | Now |
|---|---|---|
| The facts of httpx, from nothing | 0.483 s | 0.464 s |
| The facts of Olifant, from nothing | 0.507 s | 0.450 s |
| Indexing the history of httpx | 15.04 s | 14.58 s |
| Indexing the history of Olifant | 47.39 s | 45.18 s |
| A lineage on httpx, the median of 50 | 0.079 s | 0.078 s |
| `diff` on httpx from an empty store, history indexed | 15.21 s | 14.79 s |
| `diff` on httpx, warm | 1.201 s | 1.150 s |
| The dependency graph, both ends | 0.197 s | 0.188 s |
| The meanings, both ends, both passes | 0.351 s | 0.335 s |
| `changed` on Django, history indexed | 3.00 s | 2.90 s |
| The city of Django | 2.87 s | 2.85 s |

All eighteen figures of the reports are level with the baseline or a little faster;
the table holds eleven of them. Nothing is a tenth slower.

**One report of the matching is a twentieth slower.** The matching has timing reports
of its own on made-up cases. Classes of three methods, and definitions gone and come,
are within 4% of what they were. The case of thousands of getters with one skeleton is
4 to 5% slower, steadily, over eight runs: 0.461 s to 0.479 s for 3,000 and 1.473 s to
1.542 s for 6,000. The review's reading is that the innermost loop of `link_by_class`
now makes three calls where it had one body, and the compiler may not join them again.
It is under the design's tenth, and the indexing of real histories, which runs the
same code, is faster than before. It was left, and is named here.

## Two lessons of the build

**A gate that builds in debug does not see a warning that only a release build
gives.** The task that emptied the `mod.rs` files shortened an import whose only use
stands under `debug_assertions`. The gates build in debug and passed; a release build
warned of an unused import. It was found four tasks later, when a release build was
read, and repaired in a commit of its own. Since then a release build of every target
is read for warnings before a task is closed, and whoever closes a branch reads one
too.

**A timing counts only on a quiet machine.** After the sixth task one run showed
Olifant's history indexing a sixth slower, three times in a row. Each file of the task
was put back in turn and timed, and none carried a difference; the same commit, timed
again an hour later, was level with the baseline. The three slow figures were one
disturbed run. A figure more than a tenth slower is now repeated, with the load read
before and after, before it is believed.

## Rulings made in the build

Each was decided without stopping the build, and is the owner's to overturn.

1. **Speed is measured on httpx and Olifant, and on Django through the city's own
   report.** The design names httpx and Django; the suite's history reports index httpx
   and Olifant. No cost.
2. **The length check for one crate needs `--no-deps`.** Without it clippy also reports
   the crates the named one depends on. The plan was corrected in a commit of its own.
   No cost.
3. **`httpx_renames_pass_its_tests` is not part of this build's proof on this
   machine.** It needs port 8000, which another program held throughout. It is not in
   CI's job either. If wrong: a rename that breaks httpx's own tests after the split of
   `rename` is not caught here. See "What is left".
4. **The tests' `common/mod.rs` may allow unused imports.** First for the whole file;
   the round of fixes narrowed it to each `pub use` line. If wrong: explicit lists of
   names in place of the globs, and an allowance would still be needed for a test
   binary that uses none of a file.
5. **The release-only warning was repaired by the next builder in the history crate,**
   as its own first commit, and not by a builder sent for it alone. If wrong: one small
   commit stands where another would.
6. **The tenth task's checks on real history were run with the eleventh's,** in one job
   at the eleventh's commit, since the eleventh changed tests only. If that job had
   failed, the two steps would have been run at the tenth's commit to tell them apart.
   It passed.
7. **`related_to` in the rename's family collects a member's related definitions and
   joins them afterwards.** It is the one place where the code's shape changed and not
   only its place. The result is the same, by reading and by the rename's tests. It was
   left so, and not changed a second time after the long run on real repositories. If
   wrong: one small list per member of a family, in a command that is not timed.
8. **What the review asked of `docs/decisions.md` was written with this outcome,** once
   the last runs were in. No cost.
9. **The twentieth on the matching's one report was left.** It is under the design's
   tenth, real histories index faster than before, and the remedy the review names,
   an `#[inline]` on three functions, would be a change made after the last review. If
   wrong: one made-up worst case of the matching is a twentieth slower until someone
   adds three attributes.

## What is left

- **One test of the rename has not run on this branch:** `httpx_renames_pass_its_tests`,
  which renames in a clone of httpx and runs httpx's own suite. It is the only test on
  a real repository of the one command that writes files. What a rename writes is
  decided by code this branch moved but did not change, and the rename's other tests
  pass, on Django too. It runs when port 8000 is free.
- **Some functions stand at 95 to 100 lines** and will trip the lint on their next
  added line: `run` of the cli's `diff.rs`, `decode` in the dependency crate's
  `places.rs`, `read` in the history crate's `folder.rs`, `changes_told` in the city's
  `sentences.rs`, and four tests. That is the lint doing its work.
- **What the lint does not reach:** the projects under `spikes/`, which are outside the
  workspace; the code behind the `tuning` feature, which the gate does not build; and
  the few functions compiled only where the system is not unix. Part 2, three operating
  systems, brings the last into a gate.
- **Nothing checks that a new crate takes the workspace's lints.** A crate added
  without `[lints] workspace = true` would escape the length lint.
- **Two allowances for a complex type were there before the branch** and are there
  still, in the history crate's `diff.rs` and `lineage/merge.rs`.
- **Four of the branch's commits carry the sign-off line after the co-author line.**
  Both lines are there; the order is left.
- **Small points of taste the reviews named and left:** the README's licence line is a
  paragraph of its own at the end; a few helpers stand above the function that calls
  them; three steps take five to seven parameters.
- From part 1's design, not in this part: layers, operating-system code, grammars and
  language data, the books, and the 408 earlier commits.
