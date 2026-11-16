# Engine M1, part 2: outcome

What was built from `2026-11-14-engine-m1-part2-lineage-and-diff.md`, what was decided on
the owner's behalf while building it, and what is left for the owner and for part 3.
Branch `engine-m1-part2`, 16 November 2026. It is stacked on `engine-m1-part1`.

## What exists

Four new commands. `montjoie index` walks the history and follows every definition
through it. `montjoie lineage` lists what happened to one definition, oldest first.
`montjoie diff` says what differs between two commits, definition by definition.
`montjoie dupes` lists exact copies. Under them: an ignore file and a per-file time
budget, pragmas attached to the definitions they name, a third hash (`tree`) that covers
a container with its members, a size, a matcher, and the walk that turns matchings into
lineages, merges included.

The plan had fourteen tasks. Two were added during the build (11b, event precision; 12b,
finding a copy's source in files a commit did not touch). Each was built by a fresh
implementer and reviewed by a fresh reviewer; Task 9, the history walk, took four fix
rounds, the last by a new implementer. A whole-branch review followed, then one fix wave
and its re-review, which found two more defects. The owner asked for those to be fixed:
a second, smaller fix round and its re-review closed them, and the final review is now
clean. At the end: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
587 tests, the language-neutrality check, the nine real-corpus tests, the invariants over
every commit of both real histories and the 4,000 generated histories all pass.

The engine is about 15,000 lines of Rust under `crates/*/src`; the branch is 53
commits on top of part 1, the two that add and amend this document included.

## Measurements

Release build on an Apple-silicon laptop (M1 Max), at engine commit `25e2f01`.

| | httpx 0.28.1 (Python) | Olifant ea15e11 (Haskell and Python) |
|---|---|---|
| Commits | 1,499 | 1,038 |
| Events | 15,645 | 11,513 |
| of them guesses | 674 | 124 |
| Full-history index, empty store | 14.4 s | 44.9 s |
| Index with nothing new | 0.05 s | 0.04 s |
| `lineage`, median over 50 definitions | 76 ms (max 95) | 76 ms (max 81) |
| `created` with a known source it was copied from | 91 | 534 |
| Lineages lost, or held by two definitions, at any commit | 0 | 0 |
| Identical output with 1 and 8 threads | yes | yes |
| `dupes` | 8 groups, 16 definitions | 78 groups, 282 definitions |

The design's three speed targets (Olifant's history in under two minutes, an index with
nothing new in under a second, `lineage` in under 200 ms) are met.

`diff` between httpx 0.23.0 and 0.28.1 takes 0.2 s once indexed: 167 added, 66 removed,
541 changed, 2 reordered, 5 moved or renamed, 4 with references updated only, 2 files
changed in formatting only.

Generated histories: every commit of 4,000 random histories (43,784 commits, 12,389
merges, 2,566 of them of three parents or more) keeps the four invariants below, indexed
in six different orders each; every merge records a `reordered` exactly where the rule
says (5,993 files put together by hand from their parents, 474 from three or more); and
23,624 diffs between their commits list everything that moved or was renamed.

## Acceptance

The design's bar: on the held-out half of the labelled facts, at least 90 percent
reported correctly, and no incorrect link without the guess label.

| | held-out half | tuning half | incorrect links without the guess label |
|---|---|---|---|
| httpx | 13 of 15 (87%) | 14 of 15 | 0 |
| Olifant | 14 of 16 (88%) | 16 of 16 | 0 |

**The 90 percent is not met. The second half of the bar is.** Every miss is a link the
engine did not make; none is a wrong link. The test prints "NOT MET", asserts that there
is no unmarked wrong link, and pins the exact list of failing facts so that nothing gets
worse unnoticed. It does not assert the ratio, so the CI job is green while this
criterion is unmet. The five facts:

| Fact | Why it is missed |
|---|---|
| httpx a7092af `percent_encode` -> `PERCENT` (held out) | similarity 0.512, under the threshold of 0.55 |
| httpx 910aa90 `RedirectBodyUnavailable` -> `RequestBodyUnavailable` (held out) | both are 4 items, under the minimum size, so never scored |
| Olifant 64ddfb2 `nameIs` -> `nameMatcher` (held out) | similarity 0.218; the body was rewritten |
| Olifant 4d4869f `unitHeader` -> `ownerHeader` (held out) | similarity 0.541, just under the threshold |
| httpx 36af9d9 `AutoBackend.get_semaphore` -> `create_semaphore` (tuning) | not linked |

The threshold was tuned from 0.6 to 0.55 on the tuning half only. Lowering it further to
catch the two near misses was not done: the held-out facts have now been looked at, so
any further tuning needs fresh held-out facts to mean anything.

## The four invariants

Tested at every commit of generated histories and of both real ones:

1. A lineage is at one address.
2. A lineage a parent holds is still held, or has a `deleted` in the commit's history.
3. No lineage is `deleted` while a definition still holds it.
4. The answers depend only on the history, not on the order anything was indexed in.

Two more were added by the final review: a diff lists every definition whose address or
name differs between its two commits, and every guess is shown by `lineage` without
`--all`.

## Hidden changes found and closed

"A real change is never hidden" is the rule the reviews spent most of their time on.
Each of these was found by a reviewer or by a generated history, and has a test that
failed first:

- Unrelated one-method classes on the same base linked with certainty, because a class's
  own hash covers only its shell. Containers are now matched by their members.
- A guessed link supplied a rename, and the rename then explained another change away as
  "references updated".
- The diff gave each pair one category, so "reordered" could hide a rename.
- A statement moved across a method was reported as "members changed".
- A merge left one lineage on two definitions; the fix for that lost a lineage; the fix
  for that released a definition's own lineage at a three-parent merge. The generated
  histories were written to end this run of fixes, and found one more case.
- The diff dropped a method renamed inside a file or class that moved (real on httpx:
  the commit that moved `_dispatch/` to `_transports/` renamed three classes).
- `lineage` hid a guessed "moved with its container", and the diff could fold a guessed
  pairing into a bare count.
- A shallow clone that was later deepened kept the lineages of the truncated history.
- A merge lost its own `reordered` in four shapes: a member taken from a third parent
  and put elsewhere; a member the other parent added, put elsewhere; the other parent's
  edit of a class's own line taken with the members reversed; a file the first parent
  lacks, taken from the other with its definitions swapped. The first came from the
  first fix wave; the next two were lost before it as well. The rule was written anew
  as one function over all of a container's members and every parent, and the generated
  histories now check it at every merge.

## Defects closed by the second fix round

The re-review of the first fix wave found two defects. Both were reproduced with the
built binary, put to the owner, and fixed at the owner's word (16 November). A fresh
reviewer then checked the fixes with its own probes and found both closed, with nothing
important new.

1. **A merge could go without its `reordered` event.** Reported for hand-built merges of
   three or more parents; the fixer found three more shapes with two parents (above).
   The rule now: a merge's container is `reordered` when its members' order differs from
   some parent's order of the members the two share, unless one parent, by itself, holds
   every member the merge did not create, in the merge's order. The reviewer tried 43
   merge shapes on three binaries and 750 random histories of its own (366 merges that
   must record: all did; none hidden). Stored events did not change on either real
   history, row for row. `EVENTS_VERSION` is 4.
2. **A change to a language's data files rebuilt lineages from stale definitions.** The
   store now records, per language, the fingerprint of the data files its definitions
   were extracted under. When it differs, every command drops that language's cached
   definitions and all lineages on opening the store. The reviewer built a second binary
   with one capture renamed and ran 13 commands each way: every answer was byte-identical
   to a fresh store's. The schema version is 6.

Also fixed in that round: the acceptance test could not flag a failing `deleted` fact as
an unmarked wrong link. It can again, and a unit test of the check runs without the
corpora.

## Rulings made on the owner's behalf

In the order they were made. Each says what it costs if wrong.

1. Branched from `engine-m1-part1` without waiting for its pull request to merge. Cost:
   part 2's pull request is stacked on part 1's.
2. The crates `regex` and `ignore` were taken as approved with the plan, which names
   them. Cost: two ordinary crates.
3. The labelled facts were written and committed before the matcher existed, as the plan
   requires. The owner's review of them is asked for here, not during the build.
4. The name inside an attached pragma is written as `$self`, so renaming a function that
   carries a pragma does not change its hash. Cost: one more change to Haskell hashes
   inside the same version bump.
5. Subagents keep the commit trailer of their own session, so each commit names the
   model that wrote it.
6. A parsed file remembers the length of its time budget and gives each question a fresh
   deadline; running out is an error that names the file, never an empty answer. Cost:
   every matcher and walk function returns a result.
7. A rename `a -> b` is not applied to a definition that already uses `b`: two different
   names must not collapse into one.
8. Minor review points on the test kit and the store were made required before later
   tasks relied on them: the merge helper asserts a merge is in progress; the store
   validates records on write and rejects a guess that is not a number.
9. **Plan defect: containers are matched by their members, never by their shell.** A
   class, file or other container links on its `tree` hash, on equality all the way down
   under the renames, or on the share of members it has in common. Cost: a file whose
   classes were all edited links only through the last step (ruling 14).
10. Mutually recursive renames stay guesses, and a guess never supplies a rename.
11. Members of a container matched as a guess carry the container's score, not a lower
    one of their own. Cost: a rewritten method in a guessed class shows the class's
    score.
12. The rule for tiny definitions compares the full name within the file. Cost: a tiny
    method moved alone between classes shows as deleted and created.
13. A container links on shared members only when those members together reach the
    minimum size. Cost: a class that shares one trivial member with its successor is not
    followed.
14. A last matching step was added: a container still unmatched continues into the one
    that received at least half of its members, always as a guess.
15. Tests of scaling count work, never time.
16. At a merge, a definition at the same address as a parent's is compared by `shape`. I
    first told the implementer to use `tree`; that gave files a spurious "body changed"
    at merges, and I reversed it.
17. **Plan defect: a file's state is found along the first parents.** The plan said "the
    one written last", which depends on indexing order. Cost: a lookup can walk a long
    chain.
18. **Plan gap: `lineage` shows only the history of the commit asked about.** Events on
    branches not merged into it are left out.
19. The plan's merge rule "a file that is gone produces no events" was withdrawn; it hid
    deletions. Cost: a duplicate `deleted` in some merge shape the other rules miss.
20. An event at a merge says only what no parent already says. Cost: an event missing at
    a merge that really did make that change itself.
21. At a merge, a new definition takes the lineage another parent holds at its address.
    Cost: a truly new definition that reuses an address a branch held continues that
    lineage.
22. **A lineage is at one address.** The first parent's holder keeps it; anything else
    that would take it is `created`. Cost: a definition moved on a branch and kept in
    both places after the merge is `created` at the merge.
23. "Deleted on a branch, kept by the merge" is an accepted shape, and `lineage` prints
    it in those words. Cost: a `deleted` in the list of a living definition.
24. A merge that takes one side's version records nothing. A reader should know that the
    events before such a merge include both branches'; the address shown is the truth.
25. **No lineage ends without a `deleted`.** A lineage a parent holds and the merge does
    not carry gets one at the merge. Cost: extra `deleted` events at merges.
26. After three fix rounds on the history walk each fixed one hand-built case and opened
    another, the fourth went to a new implementer on the strongest model, with a test
    that generates random histories and checks the invariants.
27. When a copy's source cannot be reached from the commit asked about, human output
    leaves the clause out. A lineage id is never printed where an address is expected.
28. **Plan defect: the diff's categories.** A change of address and a change of content
    are separate facts and no entry hides either. Cost: the JSON of an unreleased
    command changed.
29. A definition deleted and an unrelated one later created at the same address are
    paired as "body changed", with no guess. This is the address rule.
30. **Task 11b was added**: a pairing given to the matcher carries whether it is
    certain; "references updated" is judged identifier by identifier; and a new event,
    `members_changed`, for a container that only gained or lost members.
31. My first rule for `members_changed` (treat adjacent members as one gap) hid a
    statement moved across a member. It was withdrawn: the two versions must be equal
    once the members that came and went are left out. Cost: up to two more walks per
    changed container.
32. When a module is renamed, each component of its name that changed counts as a
    rename. Cost: an unrelated identifier renamed in the same way reads as "references
    updated".
33. To run two tasks at once without sharing a build, one was built in a second working
    tree inside `target/`, then cherry-picked. Cost: one full rebuild.
34. **Plan gap: in `dupes` a definition's size is its whole size**, its own and
    everything inside it. Cost: sizes in `dupes` differ from `show`'s.
35. A group of copies is left out only when every copy is inside a copied container.
    Cost: a little double listing.
36. **Task 12b was added**: the copy rule only worked when the commit also touched the
    source file. A created definition now looks its source up in the store, among the
    files the commit left alone.
37. The similarity threshold was tuned from 0.6 to 0.55 on the tuning half of the facts.
38. **The missed bar is recorded as measured and put to the owner**, not decided. The
    facts, the two halves and the bar are unchanged. Cost: a green CI job while a design
    criterion is unmet, which is why the test, the design and this document say so in
    words.

From the final review and its fix wave:

39. A definition is carried by its container only when its own name is the same at both
    ends. Cost: one more line in a diff where a reader thinks the container's move
    covers it. This also lists a carried `C.f#2 -> C.f`.
40. An event with a guess is never hidden by `lineage`. Cost: more lines by default.
41. **Plan fault: "references updated" in the diff is a list of entries with their
    guess**, not addresses. Cost: the diff's JSON changed again.
42. A commit indexed while a parent was missing is marked; when the parents appear, the
    stored lineages are cleared and computed again. Cost: a full index after deepening a
    shallow clone.
43. `reordered` is not repeated at a merge when another parent holds the container with
    every continuing member in that order. Where the other parent lacks one, the event
    stays: a repeat is noise, a dropped reorder would be a hidden change.
44. The language data files and the file-size limit joined the things that rebuild
    stored lineages; the minimum size for `dupes` left them; the events version is 3 and
    the rule for raising it is written down; two unused indexes were dropped. Cost:
    every store rebuilds once.
45. The similarity step keeps the 64 best candidates of each definition. Cost: where
    more than 64 definitions on each side of a commit all resemble one another, a guess
    may be replaced by another guess, or by created and deleted. Nothing is hidden.
46. `.montjoie/ignore` must be a regular file of at most 1 MB; a symbolic link there
    fails the command. A commit with a malformed author line is dated by its committer
    line, or 0.
47. A file can be a copy of a file. A container that follows its members scores no
    higher than the weakest of their links. A corrupted store is an error, not a panic.
48. The normal test run sweeps 38 generated histories on one thread (about 4 s); the
    4,000 are an ignored test. Cost: a regression that needs a rarer history shows only
    there, and CI does not run it.
49. Left for part 3, and listed as known limits: the items under "Carried into part 3".
    There was no second fix wave, by the process's rule.

From the re-review of the fix wave, which found every finding addressed and six new
points, two of them important:

50. **The two defects it found were not fixed by me.** The process allows one fix wave,
    and Task 9 showed why: each fix to the merge rules opened another hole. They were
    put to the owner with the fix the reviewer named, and the owner asked for them to be
    fixed (rulings 53 to 58).
51. The four smaller points are recorded as known limits and carried into part 3.
52. `docs/store.md` and the README were corrected to say what the re-review found: the
    first claimed old and new results are never mixed; the second understated what the
    bound of 64 candidates can do.

From the second fix round, which the owner asked for:

53. The round also took the acceptance test's blind spot, one line of test code that
    guards "no wrong link without a guess". Cost: one item more than the owner named.
54. **The fixer replaced the merge rule for `reordered` instead of applying the named
    fix.** The named fix repaired the octopus and left three other shapes that hide a
    reorder. Accepted: the hard rule binds, not the reviewer's wording. Cost: a wider
    change than was approved by name; it is one commit, `3d03909`.
55. A clean merge of a reorder on one side and a new member on the other repeats
    `reordered`, whichever side is the first parent. Cost: a repeated event at such
    merges. Neither real history has one.
56. A change of a language's data files clears every lineage, not only that language's,
    and does so when any command opens the store. Cost: a full index after such an edit.
57. `montjoie_lang::for_test` became public and hidden from the documentation, so that a
    test in another crate can build a language with other data files. Cost: one more
    test hook in the public interface.
58. The four smaller points of the second re-review are recorded as known limits, and
    `docs/store.md` now says its "never mixed" holds for one process at a time. Cost: as
    each says; none hides a change.

## Known limits

In the README, where a user will meet them:

- A file over 1 MB is skipped; when a file grows past the limit its definitions read as
  deleted.
- Renames are matched by name, not by language.
- `lineage`, `diff` and `dupes` do not show the `partial` flag.
- The similarity step's bound of 64 candidates (ruling 45).
- A merge can repeat a `reordered` (ruling 55).
- Hostile inputs that are slow inside the parser libraries, and the time budget.

Not in the README:

- A diff looks only at files that differ between its two commits. A lineage that went
  between a changed file and one that is byte-identical at both ends reads as removed or
  added, not moved.
- `show` and `defs` never index history, so after a shallow clone is deepened `show` can
  print a lineage id from the old store until the next `index`, `lineage`, `diff` or
  `dupes`.
- The history commands do not count skipped files in their summary.
- A Haskell pragma that names an operator in parentheses with spaces,
  `{-# INLINE ( <+> ) #-}`, is not attached.
- The generated histories never contain a reference between two definitions, so
  "references updated" is tested by scripted histories and the real ones only.
- A few tests still assert wall-clock time (the tests of the budget itself, and one
  bound in the extractor's tests).
- Beyond the bound of 64 candidates, a link can carry a lower score than its likeness
  deserves (the floor, 0.80, where the true score was 0.96 in the reviewer's case), and
  the file that held the definitions can lose its own link. `diff` between the two
  commits still pairs them.
- A merge is quadratic in the size of one file, as it was before part 2's fix rounds: a
  history with a 1 MB file of 12,500 small classes, all reordered on a branch and
  merged, indexes in about 9 s. No test counts that work.
- Two binaries with different language data files using one store at the same time can
  leave definitions extracted under the old files in it. One after the other, they
  cannot.
- At a merge, a container's `reordered` comes after its other events of that commit. No
  order within a commit is promised.
- `.montjoie/ignore` is refused when it is a symbolic link, but a `.montjoie` directory
  that is itself a link is followed. The file read is still a regular file of at most
  1 MB.
- A commit whose author line has a time zone and no time is dated 1970.

## Decisions for the owner

1. **The acceptance bar.** Accept 87 percent with no wrong links for this milestone, or
   put more work into the matcher first. More work needs new held-out facts, since the
   present ones have been seen.
2. **The two labelled-fact files** (`crates/montjoie-cli/tests/corpus-expected/`): 32
   facts for Olifant and 30 for httpx, written before the matcher and checked by a
   reviewer against the commits. They are the yardstick, so they deserve the owner's
   eye.
3. **The CI corpus job is green while the bar is unmet** (ruling 38). The alternative is
   a red job until the bar moves or the matcher does.
4. **The new event kind `members_changed`** and the diff's JSON as amended (rulings 28,
   30, 41). Both are documented in `docs/json.md`.
5. Still open from part 1: the licence; whether Olifant and Montjoie share one copy of
   the language files; the "code the language accepts" standard; the documented Haskell
   limits.

## Carried into part 3

- Scope renames by language.
- Show `partial` in `lineage`, `diff` and `dupes`; count skipped files in the history
  commands.
- Keep the dependency half's results out of the tables that a change of lineage
  parameters clears.
- A reusable position map for `events_at`, which now walks the history on each call.
- Split `normalize.rs` (over 1,800 lines); put the test-only counters behind a feature;
  share the test helpers that two crates now each have a copy of.
- Fresh held-out facts before the matcher is measured again.
- Run the 4,000 generated histories in CI, or on a schedule. Have them generate
  references between definitions, methods that move between classes, and merges that
  reorder a class's methods (they now reorder a file's definitions only).
- The smaller points of the two re-reviews (known limits above), and a work-counting
  test for the merge path.
- The copy lookup reads every cached version of a file that ever held the same code.
- From part 1, unchanged: `source` nodes hide references; store edges so they can be
  walked backwards.
