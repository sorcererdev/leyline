# Matcher, links from what the users of a name did: outcome

What was built from `2026-11-16-matcher-reference-evidence.md`, what was measured, and
what is left. Branch `matcher-reference-evidence`, 16 November 2026. The design is
`docs/design/2026-11-16-matcher-reference-evidence.md`.

## The result

All three bars are met in both corpora, on facts nobody working on the matcher had
read. Two of the three are met with nothing to spare or on few links, and the report
says so below.

| Bar, each corpus by itself | httpx | Olifant |
|---|---|---|
| 1. At least 90 percent of the fresh facts correct | 36 of 40 (0.900): **met** | 36 of 39 (0.923): **met** |
| 2. No fact wrong without a guess mark; no new link without one | 0 and 0: **met** | 0 and 0: **met** |
| 3. Of the new links judged right or wrong, at most 10 percent wrong | 0 of 7: **met** | 0 of 2: **met** |
| A link today's engine makes, lost or pointed elsewhere | none | none |

- **Bar 1 is met exactly.** In each corpus one more miss would have missed it: httpx
  needed 36 of 40 and Olifant, with 39 facts, needed 36.
- **Bar 3 rests on few links**: fewer than ten judged links in each corpus (7 and 2), as
  design section 12 warned. One of httpx's seven was not unseen: `a7092af`
  (`percent_encode` to `PERCENT`) is the design's own example and an existing fact,
  whose commit happens to fall in the held-out half; the unseen links are 6 of 6.
  Two more Olifant links were unclear and count for neither side; had either been judged
  wrong, Olifant would have been at 1 wrong of 3 and missed the bar. On the tuning half
  the same engine made 19 new links, all judged right.
- **What the pass itself added on the fresh facts is one fact in each corpus.** Today's
  engine, judged on the same facts, gets 35 of 40 (0.875) and 35 of 39 (0.897): under
  the bar in both, by one fact.

## What exists

A last pass of the matcher, `referenced`, run after every other pass on what they left
unlinked. When a definition's name is gone and the definitions that used it now use a
new name, those users are witnesses: each gives a vote to the pair of names. A pair
of the same kind is then linked, always as a guess, when it is in the same place (its
containers are linked) or when each name has only that one definition, and pass 3's
score for the pair is at least the floor. The pass changes no link, score or rename of
the earlier passes and supplies no rename. `EVENTS_VERSION` is 5.

Events are derived from the finished matching, so a link this pass adds can change the
events of definitions it did not link. The final review found the cases in the corpora:
a method linked for certain whose class this pass then links is reported as moved with
its parent where it was reported as moved (httpx `2d6c30d`, `DigestApp.__init__`), and
a container linked earlier gains a `reordered` event when one of its members is now
linked (`36af9d9`, `7fa9401`, `943976a`). No link was lost, re-pointed or rescored. The
design's section 11 promised more than that ("every link, score and event"); it is
corrected in the design's section 15.

Constants, set on the tuning half only: `REFERENCED_FLOOR` 0.25, `WITNESS_SPREAD` 4.

The measurement harness: four verdicts for a fact (correct, missed, wrong guess, wrong
unmarked); a second fact file per corpus for the fresh facts, registered by hash before
the matcher was changed; an ignored test that lists the links one engine makes and
another does not, and any link lost; a `tuning` cargo feature so that only a tuning
build reads constants from the environment.

Every change to code or tests was built by a fresh implementer and checked by a fresh
reviewer: the plan's tasks and three more (removing the unscored rule, the freeze,
pinning the measurement). 634 tests pass; the 4,000 generated histories pass at the
frozen constants (43,404 commits, 641 low guesses, 1,432 renames with users).

## One change of design during the work

The design as approved also linked a pair too small to score, at a guess of 0, when it
was in the same place and its names had one whole vote. The first tuning grid showed
that rule made five links in the tuning half and all five were wrong, two of them at
every setting, so no setting could satisfy the tuning rules. The owner decided to remove
the rule and tune again (design section 14). The decision was made from the tuning half
only, before the constants were frozen and before the held-out half was read.
`docs/measurements/2026-11-16-reference-evidence/tuning.md` has both grids.

What that costs is visible in the result: two of the seven fresh facts missed are
definitions too small to score. Whether the removed rule would have linked them was not
measured.

## The measurement

The order was: facts written blind and their hashes committed (`69e32be`, tag
`base-harness`); the pass built; tuning on the tuning half; constants frozen (`f41c379`,
tag `frozen`); then, once, the held-out facts and the held-out commits.

`shasum -a 256 -c` on the two fact files at the freeze: both `OK`.

### Fresh facts, by kind

Correct of all, today's engine (at `base-harness`) beside the frozen one.

| Kind | httpx today | httpx frozen | Olifant today | Olifant frozen |
|---|---|---|---|---|
| continues, edited | 7 of 12 | 8 of 12 | 7 of 11 | 8 of 11 |
| continues, not edited | 12 of 12 | 12 of 12 | 12 of 12 | 12 of 12 |
| created | 8 of 8 | 8 of 8 | 8 of 8 | 8 of 8 |
| deleted | 8 of 8 | 8 of 8 | 8 of 8 | 8 of 8 |
| all | 35 of 40 | 36 of 40 | 35 of 39 | 36 of 39 |

No fact is wrong in either engine: every fact not correct is a link not made. Every
miss is of one kind, a definition renamed or moved and edited in the same commit; the
frozen engine gets 16 of 23 of those.

Olifant has 39 facts, not 40: its held-out commits ran out of renamed-and-edited
definitions at 11 of the 12 wanted.

The two facts the pass gained: httpx `8e4a8a1` (`URL.full_path` to `URL.raw_path`, score
0.309) and Olifant `ffa3c63` (`defAbove` to `defLineAbove`, 0.308).

### The seven misses

| Corpus | Commit | Fact | Why it is not linked |
|---|---|---|---|
| httpx | `83a8518` | `_utils.py:normalize_header_key` to `_models.py:_normalize_header_key` | scored 0.246, under the floor of 0.25 |
| httpx | `92fbe5f` | `StreamException` to `StreamError` | a one-line class: too small to score |
| httpx | `966550b` | `test_cannot_access_content_without_read` to `..._streaming_content_...` | not linked at any setting; a test, which nothing calls, so no witness |
| httpx | `9ab607d` | `test_http2` to `test_http2_get_request` | the same |
| Olifant | `87d03e6` | `checkLocks` to `checkSlots` | a one-line definition: too small to score |
| Olifant | `b7a69dc` | `Server/Tests.hs:testAtIn` to `Language/TestUnits.hs:testAtIn` | moved to another file under the same name and rewritten; the pass reads renames |
| Olifant | `b7a69dc` | `testLineIn`, the same move | the same |

The first row's score is measured (a tuning build with the floor at 0, run after the
measurement to explain the misses, not to choose anything). For the other six, that
they are not linked even at the widest setting is measured; the reason given is a
reading of the commit.

Three patterns, then, that this pass does not address: definitions too small to score
(two), tests and other definitions nothing refers to (two), and a move under an
unchanged name with a heavy edit (two).

### New links in held-out commits

Every link the frozen engine makes in a held-out commit that today's engine does not:
httpx 7, Olifant 4. All are marked as guesses. Each was judged from the commit alone by
two fresh readers who saw no score and not each other's answer; a pair is right or wrong
when both say so. `heldout-links-httpx.tsv` and `heldout-links-olifant.tsv` in
`docs/measurements/2026-11-16-reference-evidence/` hold both answers.

| | right | wrong | unclear |
|---|---|---|---|
| httpx | 7 | 0 | 0 |
| Olifant | 2 | 0 | 2 |

The two unclear Olifant pairs are `943976a` (`testSpanIn` to `defLineBy`) and `b06549d`
(`recognizerFor` to `deciderUnder`): in each, one reader called it right and the other
could not decide, because the new definition takes over the old one's callers but is
mostly other code. That is the risk design section 12 names, a replacement read as a
rename.

### The existing facts and the whole history

- The 62 facts that existed before this work (all tuning facts now): httpx 29 of 30
  correct (27 before), Olifant 31 of 32 (30 before). Still missed: httpx `910aa90`, a
  one-line exception class, and Olifant `64ddfb2`, whose score of 0.218 is under the
  floor.
- Guessed links over the whole history: httpx 340 before, 360 now; Olifant 60 before, 71
  now. (As events carrying a guess, where a link both moved and renamed counts twice:
  361 and 384, 64 and 78.)
- Tuning half, chosen setting: 19 new links (httpx 12, Olifant 7), all judged right;
  6 pairs across the grids were unclear.

### Timings

Release build, Apple silicon laptop (M1 Max), `report_history_timings` run alone, at
`ba4669a`: httpx 1,499 commits, 15,650 events, cold index 14.3 s, warm 0.050 s,
`lineage` median 74 ms (max 81 ms); Olifant 1,038 commits, 11,518 events, cold 45.2 s,
warm 0.044 s, `lineage` median 74 ms (max 85 ms). The same as before the pass, within
noise, and within the main design's three targets.

## What this does and does not show

- The engine's central promise held on fresh facts: across 79 facts and 11 new links
  nothing was judged wrong, and no link was made without a guess mark. Two of the 11
  links were left undecided by the readers. One of them, `testSpanIn` to `defLineBy`,
  goes against the notes of the blind fact writer, who called `testSpanIn` removed and
  unrelated to what the commit adds; no fact was written about it, so no fact is wrong,
  but it is the likeliest wrong link in the set.
- The 90 percent bar is met, by the smallest margin possible, and most of that is today's
  engine: the new pass moves each corpus from one fact under the bar to exactly on it.
- The weak kind is clear: a definition renamed or moved and edited in one commit is
  followed about 70 percent of the time (16 of 23). Everything else in the fresh facts
  is followed every time.
- The labels were made by agents. Writers, labellers and checkers were separate and saw
  only diffs, but they can be wrong in the same way. The owner's reading of the fact
  files and the link labels is the backstop, and has not happened yet.
- The measurement was made once. The fresh facts are now tuning facts; another
  measurement needs facts from somewhere new, and a third project is the stricter test
  (design section 10, call 5).

## Found by the final review, and left as they are

The matcher was frozen before it was measured, so a finding about its rules is reported
here, not fixed: a fix would make the measurement describe a different engine. The
second and the fourth each come close to an anti-goal of the design (section 5): work
that grows faster than the commit, and a guess explaining another definition's change.

1. **A module's export list is a user of its own members.** In Haskell a module that
   lists `fetchRows` among its exports and then lists `loadTable` instead counts as a
   witness for that rename, with no caller anywhere. Nearly every Olifant module has an
   export list, so there the pass often means "one export removed, one added, and the
   two score at least 0.25", which is weaker than "its users switched names". The
   measurement includes these links, so the result is not flattered by it, but it is not
   what design section 8.2 intends.
2. **Work can grow with the square of a group.** When N definitions of one name in one
   container have votes for N new names, the pass scores N times N pairs. On a generated
   file with 3,200 such definitions a commit took 4.3 s where the engine without the
   pass took 1.4 s. The per-file size limit bounds it; the test for linear work does not
   count this pass's scoring and cannot see it.
3. **Two old definitions of one name in one container** both try the first free new one,
   so the second is never linked: a missed link, never a wrong one.
4. **A guessed link on a container changes how its members' moves are reported** (the
   events paragraph above). The member's line then appears only with `--all`, and carries
   no guess mark although it rests on the container's guess.

## Left for the owner

- Read the two fresh fact files (`crates/montjoie-cli/tests/corpus-expected/*-heldout.toml`)
  and the label files under `docs/measurements/2026-11-16-reference-evidence/`.
- The four findings above: whether any is worth reopening the matcher for, which would
  need a new measurement on facts from somewhere new.
- Whether the three patterns of miss are worth more matcher work, or whether part 3 (the
  dependency half) comes first. Part 3 would give resolved references, which is stronger
  evidence than the names this pass reads.
- The items part 2 left open still stand: the `members_changed` event, the licence,
  whether Olifant and Montjoie share one copy of the language files.

## Smaller things recorded during the build

Found in review and left, none affecting the measurement: the well-formedness check
does not look for a fact given twice; the tuned floor has no range check in a tuning
build; the listing of links writes a malformed line for a name holding a tab; the base
store's name does not record which baseline binary made it; a Haskell operator name
with a dot is split when its container is read; the hash check on the fact files shells
out to `shasum`; two tests of the pass decide on narrow margins (a body scoring 0.50
under a 0.55 ceiling, a split vote decided 0.41 to 0.40).
