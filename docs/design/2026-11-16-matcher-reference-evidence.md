# Matcher: links from what the users of a name did

Date: 16 November 2026. Status: **approved by the owner on 16 November 2026**. The plan is
`docs/plans/2026-11-16-matcher-reference-evidence.md`. Amended the same day, before the
constants were frozen and before the held-out half was read: section 14. Corrected after
the measurement, where the final review found the text promised more than the engine
does: section 15. The outcome is
`docs/plans/2026-11-16-matcher-reference-evidence-outcome.md`. Since 8 December 2026 the last
pass ends with a round that links by name:
`docs/design/2026-12-08-two-engine-limits.md`.

This is a change to the engine described in
`docs/design/2026-11-14-engine-m1-lineage-and-diff.md` (the main design). Section numbers
without a file name refer to that document.

## 1. Intent

Part 2 of the engine missed its acceptance bar: on the held-out labelled facts it got
13 of 15 right on httpx and 14 of 16 on Olifant, against a bar of 90 percent (section 11).
The owner chose more matcher work over accepting that result.

The bar must be met honestly. The facts that were held out have now been read, so a
matcher adjusted until they pass would prove nothing. This change therefore has two
halves of equal weight: a new source of evidence for the matcher, and a new measurement
that the matcher's builders cannot fit to.

## 2. What was found

All five facts the engine gets wrong (four held out, one tuning) are one pattern: a
definition renamed and rewritten in the same commit, with too little text left in common
for the similarity pass.

| Commit | Link missed | Similarity (threshold 0.55) |
|---|---|---|
| httpx `a7092af` | `percent_encode` -> `PERCENT` | 0.512 |
| httpx `910aa90` | `RedirectBodyUnavailable` -> `RequestBodyUnavailable` | not scored: both under the minimum size |
| httpx `36af9d9` | `AutoBackend.get_semaphore` -> `AutoBackend.create_semaphore` | under the threshold |
| Olifant `64ddfb2` | `nameIs` -> `nameMatcher` | 0.218 |
| Olifant `4d4869f` | `unitHeader` -> `ownerHeader` | 0.541 |

In each, some definition that survives the commit stops mentioning the old name and
starts mentioning the new one. The matcher does not look at that. It learns a rename
only from a link it has already made (section 6.3, pass 2), never from the users.

A scan of both full histories, reading source text, for this pattern (a definition gone,
one of the same kind new, and a surviving definition that swapped exactly the one name
for the other) found it about 45 times in httpx and 63 times in Olifant. Read by name
only, without labels:

- in httpx most of the pairs are real renames;
- in Olifant about half are not: one function was replaced by another and the callers
  followed. Nearly all of those have almost no text in common.

So what the users did is strong evidence, and not enough alone.

Two more findings shaped the measurement:

- Lowering the threshold to 0.50 would pass two of the four held-out misses and put both
  corpora over 90 percent. It is fitted to facts already seen, and it adds guesses
  everywhere on no new evidence.
- The bar counts only links without a guess mark as forbidden. Nobody has measured how
  many of the engine's marked guesses are wrong (674 on httpx, 124 on Olifant today), so
  a matcher that guesses more can score better however often it is wrong.

## 3. Goals

1. The matcher links a definition that was renamed and rewritten when the definitions
   that used the old name use the new one, as a marked guess.
2. The bar of section 11 (criterion 1) is measured again on facts nobody who worked on
   the matcher has seen, and the result is reported whatever it is.
3. A second number says how often the new links are wrong, with a cap.

## 4. Non-goals

- Resolving names. The evidence is by bare name, as text. Knowing which `close` a call
  means belongs to the dependency half (section 8).
- Changing any link the engine makes today. The new pass runs last and only takes what
  every existing pass left unmatched, so within a commit today's links are all kept. A
  test holds it to that (section 11).
- Changing `SIMILARITY_THRESHOLD`, `MIN_SIZE` or any other existing constant.
- A reason field on a guess (see section 10, call 3).
- Splits and merges of definitions (one becoming two, two becoming one).

## 5. Anti-goals

- The bar met by tuning against the facts it is measured on.
- A link made on this evidence shown as anything but a guess.
- A guessed link explaining any other definition's change. Today a guess supplies no
  rename (part 2), so a caller that follows a guessed rename is still reported as
  changed. That stays.
- Work that grows faster than the size of the commit (rule 5).

## 6. Constraints

The six hard rules of the main design bind. The ones this change presses on:

- Rule 2: every link this pass makes is a guess with a score; no change is hidden.
- Rule 3: the answer depends on content and history only. Votes are whole numbers
  (section 8.2), so no result depends on the order of a sum.
- Rule 4: the pass uses bare names and identifiers, which every language's data already
  gives. Nothing in it knows a language.
- Rule 5: section 8.5.
- Rule 6: the store is rebuilt. `EVENTS_VERSION` goes to 5 and the two new constants
  join the fingerprint.

The timing targets of section 11 (criterion 3) must still hold and are measured again.

## 7. Approaches

**A. What the users did lowers the bar (chosen).** A pair left unmatched is linked, as a
guess, when surviving definitions switched from the old name to the new one and the two
still have a little in common: a floor far under 0.55. Catches all five known misses if
the floor comes out at or under about 0.2. Costs a new pass, and the floor has to be set
from labelled pairs, not by eye.

**B. Lower the thresholds.** 0.55 to 0.50, and score tiny definitions. Catches two of
the five. Cheap. Adds guesses across every commit on no new evidence, and the number
0.50 comes from the facts already seen. Rejected.

**C. Names and position.** Link pairs whose names are alike and that sit in the same
class or file. Catches `get_semaphore` -> `create_semaphore` and the two renamed
exceptions; not `percent_encode` -> `PERCENT` or `nameIs` -> `nameMatcher`. Weak where a
class has many methods with similar names. Rejected as the main signal; position is
used inside A.

The owner said "more matcher work" and left the how to the designer. A is the
designer's pick, and the owner can overrule it on reading this.

## 8. The new pass

It runs last: after the similarity pass and after a container nothing matched has
followed its members. In the main design's numbering it is pass 4. It guesses, like
pass 3. Running last costs something (a container cannot follow members this pass
links) and buys the guarantee of section 4: no link made today is taken, re-pointed or
rescored.

### 8.1 Which names take part

Everything in this subsection and the next is fixed when the pass starts, from the
links the existing passes made. Among the definitions then unmatched, leaving out files
(modules):

- an old name is **gone** when no definition on the new side of the commit's files has
  that bare name;
- a new name is **new** when no definition on the old side has it.

Only gone old names and new new names take part. A method renamed in one class while
another class keeps a method of the old name is therefore left alone: by bare name the
evidence cannot be told apart.

### 8.2 Witnesses and votes

A **witness** is a pair already linked without a guess, by any earlier pass or by its
address. For each, take the identifiers of its own text on each side (a container's
members are holes, section 5.2, so a class is never a witness to its own method's
rename):

- D: the gone old names it mentioned and no longer mentions;
- G: the new names it now mentions and did not before.

If neither is empty and `|D| x |G|` is at most `WITNESS_SPREAD`, the witness gives each
name pair in `D x G` a vote of `720720 / (|D| x |G|)`. (720720 is the least common
multiple of 1 to 16, so every vote is a whole number for a spread up to 16.) A witness
that swapped one name for one gives a whole vote; one that dropped two and gained one
gives half a vote to each. A witness that changed more names than the spread allows
says too little about any one pair and gives none. A name pair's votes are the sum over
all witnesses; "one whole vote" below means a sum of at least 720720, however it is made
up. The links this pass makes are guesses, so they are never witnesses and the votes do
not change while it runs.

### 8.3 Which pairs can be linked

For a name pair with any vote, the candidate pairs of definitions, always of the same
kind:

1. **In the same place**: an old definition of the old name and a new definition of the
   new name whose containers are linked (for a top-level definition, its file).
2. **Elsewhere**: only when exactly one definition unmatched at the start of the pass
   has the old name and exactly one has the new name, and they are not in the same
   place. The counts are those at the start; a link made by this pass does not turn a
   second definition of a name into "the only one".

A candidate is **scored** when pass 3 would score the pair, and its score is then
exactly pass 3's, the lift for equal skeletons included: text similarity for a
definition, member overlap for a container with members (section 6.3). It is
**unscored** in the cases where pass 3 refuses: an end that is tiny by pass 3's own
test, a container pair whose shared members are too small, a pair where only one side
has members. An unscored candidate has too little to compare.

A candidate is eligible when it is scored and its score is at least `REFERENCED_FLOOR`.
An unscored candidate is never linked (section 14).

### 8.4 Linking

Candidates are taken by depth, outermost definitions first, so that a class this pass
links makes its methods "same place" when their turn comes. Whether a candidate is in
the same place is read when its depth is reached; nothing else is re-read. Within one
depth, eligible candidates are linked in this order: same place before elsewhere, then
more votes, then higher score, then candidate order as in pass 3. Each definition is
linked at most once.

Every link is a guess whose score is the candidate's score, so at least the floor.
A container linked here carries its same-named members with it, as any container link
does.

The link gets the events any link gets (`renamed`, `moved` when its place changed, one
content event). It supplies no rename.

### 8.5 Cost

Witnesses are read once each: two identifier lists per linked pair whose text changed.
Votes per witness are bounded by `WITNESS_SPREAD`. Same-place candidates are found by
looking up the new name under the linked container, one per old definition. Elsewhere
candidates are one per name pair. So the pass is linear in the size of the commit's
changed text, with one sort of the candidates per depth. A generated history with thousands of
same-named definitions renamed at once is among the tests.

### 8.6 Constants

| Name | Starts at | Set by | Frozen at |
|---|---|---|---|
| `REFERENCED_FLOOR` | 0.2 | tuning (section 9.3) | 0.25 |
| `WITNESS_SPREAD` | 16 | tuning, at most 16 | 4 |

Both join the parameter fingerprint. `EVENTS_VERSION` becomes 5.

## 9. The measurement

### 9.1 History is split in two

Every commit of both corpora belongs to one half by the first hex digit of its hash:
`0` to `7` is the **tuning half**, `8` to `f` the **held-out half** (httpx 772 and 727
commits, Olifant 529 and 509). The hash is unrelated to what a commit does, so the
halves are alike.

- In the tuning half anything may be looked at: engine output, labels, diffs.
- In the held-out half nobody working on the matcher looks at engine output or at
  labels until the constants are frozen.

Merge commits belong to neither half for labelling. A merge's comparison with its first
parent shows the changes of every commit it brings, from either half, so a fact or a
labelled link on a merge could not be kept unseen. Fresh facts, tuning labels and the
links of bar 3 are all taken from commits with one parent. (The existing facts that sit
on merges stay, as tuning facts.)

Said plainly, what has already been seen of the held-out half: the 62 existing facts
and the engine's answers to them (31 of them are in held-out commits), and the scan of
section 2, which listed candidate pairs from every commit by name, with no labels. The
scan's lists are deleted before work starts. All 62 existing facts become tuning facts,
whichever half their commit is in.

### 9.2 Fresh facts, written blind, before the matcher changes

Forty per corpus, from held-out commits only, in the existing format:

- 24 `continues`: 12 where the definition's own text was edited in the commit that
  renamed or moved it, 12 where it was not;
- 8 `created` and 8 `deleted`, each picked where the same commit removed or added
  another definition of the same kind nearby, so that a careless matcher is tempted.

How they are written:

- A fresh writer per corpus, given the fact format, the list of definitions the
  existing facts use (to avoid them), and these rules. It may run `git` and
  `montjoie defs --at` (to list addresses). It may not run `lineage`, `diff` or
  `index`, read the matcher's source, or read anything under `target/tmp`.
- It takes commits in order of hash, not by reputation, and at most two facts from one
  commit.
- Each fact cites what in the diff proves it, and says so when it is a judgement (a
  replacement that could be read either way).
- A second fresh reader checks every fact against the diff alone. A fact the checker
  disagrees with or cannot decide is dropped and the writer draws another.
- If a quota cannot be filled from the held-out half, the shortfall is recorded. The
  set is not padded.

The files stay out of the repository's tracked tree, under `target/heldout/`, until the
freeze. Their SHA-256 hashes are committed before any matcher work begins, so it can be
shown afterwards that they were not altered. The owner can read them at any time.

### 9.3 Tuning

Once the pass exists, it is run with the floor at 0 and the spread at 16, the widest
setting, on the tuning half, and every link it adds over today's engine is listed. A
fresh labeller, shown each pair and its commit but no score, marks it right, wrong or
unclear from the diff. Linking is greedy, so a narrower setting can make a link the
widest one did not; any such link is labelled the same way before that setting is
judged.

The constants are then set on the tuning half only. There is one set of constants for
both corpora:

- no existing fact that passes today may fail;
- in each corpus by itself, of the new links in the tuning half that are labelled right
  or wrong, at most 5 percent may be wrong: half the cap, as a margin;
- among the settings that satisfy both, the one that makes the most right links over
  the two corpora together; a tie goes to the higher floor, then the smaller spread.

If no setting satisfies both, that is the result, and it is reported.

### 9.4 Freeze, then one measurement

The constants are committed. Only then:

1. The fresh facts are copied into `crates/montjoie-cli/tests/corpus-expected/`, their
   hashes checked against the committed ones, and judged.
2. Every link the changed engine makes in held-out commits that the engine at `1f94b26`
   did not is listed (all of them up to 60 per corpus; beyond that, the first 60 in
   hash order). A fresh labeller and a checker mark each right or wrong from the diff.
   A pair they disagree on or cannot decide is counted as unclear. A container and the
   members its link carries count as one link, judged on the container.
3. The same comparison lists any link of today's engine that the changed engine lost or
   pointed elsewhere, in any commit. There should be none (section 4); one that exists
   is a defect, and is reported.

Each fact gets one of four verdicts:

| Verdict | Meaning |
|---|---|
| correct | the engine says what the fact says |
| missed | the engine made no link where the fact says there is one |
| wrong guess | the engine's answer contradicts the fact, by a link marked as a guess |
| wrong, unmarked | it contradicts the fact by a link with no guess mark |

**The bars, on the held-out half, each corpus by itself:**

1. At least 90 percent of the fresh facts are correct (36 of 40).
2. No fact is wrong, unmarked; nor is any labelled new link that carries no guess mark.
3. Of the new links labelled right or wrong, at most 10 percent are wrong.

Reported beside them, with no bar: the same facts judged against today's engine; the
result for each kind of fact; the tuning facts; how many guesses each corpus has before
and after; the unclear pairs; and, where a corpus has fewer than ten labelled new
links, that bar 3 rests on too few to mean much.

The measurement is made once. If a bar is missed, the result stands and is reported;
the constants are not adjusted against it. Another attempt would need facts from
somewhere new.

**On bar 3.** The owner agreed to a cap of 10 percent of the fresh facts answered with
a wrong guess. As worded that cap does nothing: where 90 percent of the facts are
correct, at most 10 percent can be wrong in any way. Bar 3 puts the same number where
it bites, on the links the change adds.

## 10. Calls the designer made

Each is open to the owner's correction.

1. **Approach A** (section 7).
2. **Half of the `continues` facts are the edited kind.** That is the case this work is
   about, and it may make the fresh set harder than the original one. Today's engine is
   judged on the same facts so the difference shows either way.
3. **No reason field on a guess.** A reader sees a low score and the guess mark, not
   why the link was made. Adding the reason means a store and JSON change; it can come
   later if the scores prove confusing. `docs/json.md` will say that a guess can rest
   on a low score when the users of the old name moved to the new one.
4. ~~A guess may score 0.~~ Withdrawn with the rule that needed it (section 14).
5. **The same two corpora.** A third project that nobody has looked at would be a
   stricter test. It is left out: it needs a new clone the owner has not approved and
   its own checks, and the split of section 9.1 already keeps half of each history
   unseen. It is the natural next step if a bar is missed.
6. **A tuning margin of 5 percent** (section 9.3).

## 11. Tests

- Scripted histories, each with a golden file: one witness, one name for one; a split
  witness decided by score; four classes renaming the same method, paired by place; a
  tiny class renamed with its users (no link, section 14); an old name still defined elsewhere (no link); a
  new name that already existed (no link); a replacement under the floor (no link);
  two candidates for one new name; a merge.
- Properties, added to the generated histories: a link from this pass is always a
  guess; it supplies no rename; with the pass switched off, every link, score and rename
  of the other passes is the same as with it on (events can differ: section 15);
  indexing order and thread count change nothing.
- Work: a generated commit with thousands of same-named renames stays linear.
- The existing suite, corpus tests and timings, unchanged in what they require.

## 12. Risks

- **The fresh facts show other kinds of miss.** The five known misses are one pattern,
  but they are few. If the held-out half holds patterns this pass does not address, bar
  1 is missed and the report says which patterns.
- **Bar 3 rests on few links.** Perhaps 15 to 30 per corpus in the held-out half. One
  wrong link is then 3 to 7 points.
- **Replacements read as renames.** A function replaced by a different one that takes
  over its callers is linked if the two share enough text. The floor is the only guard,
  and labellers will disagree on some of these; that is what "unclear" is for.
- **Labels made by agents.** Writer and checker are separate and see only diffs, but
  both can be wrong the same way. The owner's review of the fact files is the backstop.

## 13. Left to the builder

- How witnesses' identifiers are read and cached within the matcher's state.
- The names of the new module and functions.
- How the lists of new links are produced for labelling (a script under `target/`).
- The wording of the amended sections 6.3 and 11 of the main design, `docs/json.md`,
  `docs/store.md` and `docs/decisions.md`, which are updated as part of the work.

## 14. Amendment: an unscored pair is never linked

As approved, section 8.3 had a second way to be eligible: a pair too small to score
was linked, at a guess of 0, when it was in the same place and its names had at least
one whole vote. Place and a clear witness were to stand in for the score.

The tuning grid of section 9.3 showed they do not. In the tuning half that rule made
five links over the two corpora, and all five were judged wrong; two of them were made
at every setting, so no setting could satisfy section 9.3. The table is in
`docs/measurements/2026-11-16-reference-evidence/tuning.md`.

The owner decided on 16 November 2026 to remove the rule and tune again. The decision
rests on the tuning half only: the held-out facts and the held-out commits had not been
read. What it costs is known: the rename of a definition too small to score (a one-line
exception class, a constant) is not linked by this pass, as it is not by any other.

## 15. Corrections after the measurement

The final review of the finished branch found three places where this document says
more than the engine does. The engine was frozen and measured by then, so the document
is corrected and the engine is not.

- **Events can change** (section 11, and the third anti-goal of section 5). The pass changes no link, score or rename
  of an earlier pass; a debug check in the matcher holds it to that. But events are
  derived from the finished matching. A definition linked for certain whose container
  this pass links is reported as moved with its parent where it was reported as moved,
  and a container linked earlier can gain a `reordered` event when a member is now
  linked. The property "with the pass off, every event is the same" does not hold and
  was never a test. The first case comes close to the anti-goal: a member's move is
  explained by a container link that is only a guess, and the member's line carries no
  guess mark.
- **An export list is a witness** (section 8.2). A module that names a member in its
  export list uses that name, so the module itself votes when one exported name is
  replaced by another, with no caller involved.
- **Work is not always linear** (section 8.5, and the fourth anti-goal of section 5). N
  definitions of one name in one container with votes for N new names are scored pair
  by pair, N times N. The per-file size limit bounds it.

Each is described with its evidence in the outcome document.

