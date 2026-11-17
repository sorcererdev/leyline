# Tuning the last pass: the grid on the tuning half

Date: 16 November 2026. Design: `docs/design/2026-11-16-matcher-reference-evidence.md`,
section 9.3. Engine: branch `matcher-reference-evidence` at `b6955d3`, built with the
`tuning` feature. Baseline: the engine at tag `base-harness`.

**Result.** As first built, no setting on the grid satisfied both rules of section 9.3
(the first grid, below). The owner then decided to remove the rule for unscored pairs
(design section 14), and the grid was run again on the amended engine, `c102955` (the
second grid, at the end). **Chosen: a floor of 0.25 and a spread of 4**: 19 new links in
the tuning half, all judged right. The held-out half had not been read when the choice
was made.

## What was run

For each floor in 0.00 to 0.50 by 0.05 and each spread in 1, 4, 16 (33 settings), on
both corpora:

- every link the pass adds over the baseline in the tuning half (commits whose hash
  starts `0` to `7`, merges left out), listed by the ignored test `list_new_links`;
- the 62 existing labelled facts, judged by `labelled_facts_hold` in report mode.

Each listed pair was labelled right, wrong or unclear by a fresh reader who saw the pair
and its commit and never a score: `tuning-labels-httpx.tsv` (22 pairs: 15 right, 5 wrong,
2 unclear) and `tuning-labels-olifant.tsv` (38 pairs: 20 right, 14 wrong, 4 unclear).
The first 53 pairs are those of the widest setting of the first grid; six Olifant pairs
that only narrower settings make were labelled in a second round, and one that only the
amended engine makes in a third. The label files hold every pair any setting of either
grid made.

No setting loses a link the baseline makes, and no setting makes a link without a guess
mark.

## The rules

1. No existing fact that passes today may fail. Today 27 of 30 httpx facts and 30 of 32
   Olifant facts pass.
2. In each corpus, of the new links labelled right or wrong, at most 5 percent may be
   wrong.

## The first grid: the pass as first built

`right`, `wrong`, `unclear` count the new links in the tuning half. `% wrong` is
`wrong / (right + wrong)`. `not ok` counts the existing facts that are not correct (3
and 2 at the baseline). `fact broken` says whether a fact that passes today fails.

| floor | spread | httpx right | wrong | unclear | % wrong | not ok | Olifant right | wrong | unclear | % wrong | not ok | fact broken |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.00 | 1 | 9 | 1 | 1 | 10% | 2 | 12 | 6 | 2 | 33% | 0 | yes |
| 0.00 | 4 | 15 | 4 | 2 | 21% | 1 | 17 | 8 | 1 | 32% | 0 | yes |
| 0.00 | 16 | 15 | 5 | 2 | 25% | 1 | 18 | 11 | 2 | 38% | 0 | yes |
| 0.05 | 1 | 9 | 1 | 1 | 10% | 2 | 12 | 1 | 0 | 8% | 0 | yes |
| 0.05 | 4 | 15 | 2 | 2 | 12% | 1 | 17 | 3 | 0 | 15% | 0 | yes |
| 0.05 | 16 | 15 | 2 | 2 | 12% | 1 | 18 | 4 | 1 | 18% | 0 | yes |
| 0.10 | 1 | 9 | 1 | 1 | 10% | 2 | 11 | 1 | 0 | 8% | 0 | yes |
| 0.10 | 4 | 15 | 2 | 2 | 12% | 1 | 13 | 1 | 0 | 7% | 0 | yes |
| 0.10 | 16 | 15 | 2 | 2 | 12% | 1 | 14 | 3 | 1 | 18% | 0 | yes |
| 0.15 | 1 | 9 | 1 | 1 | 10% | 2 | 8 | 1 | 0 | 11% | 0 | yes |
| 0.15 | 4 | 14 | 1 | 1 | 7% | 1 | 10 | 1 | 0 | 9% | 0 | yes |
| 0.15 | 16 | 14 | 1 | 1 | 7% | 1 | 11 | 3 | 0 | 21% | 0 | yes |
| 0.20 | 1 | 9 | 1 | 1 | 10% | 2 | 7 | 1 | 0 | 12% | 0 | yes |
| 0.20 | 4 | 14 | 1 | 1 | 7% | 1 | 9 | 1 | 0 | 10% | 0 | yes |
| 0.20 | 16 | 14 | 1 | 1 | 7% | 1 | 10 | 3 | 0 | 23% | 0 | yes |
| 0.25 | 1 | 7 | 1 | 0 | 12% | 1 | 5 | 1 | 0 | 17% | 1 | no |
| 0.25 | 4 | 12 | 1 | 0 | 8% | 0 | 6 | 1 | 0 | 14% | 1 | no |
| 0.25 | 16 | 12 | 1 | 0 | 8% | 0 | 7 | 3 | 0 | 30% | 1 | no |
| 0.30 | 1 | 5 | 1 | 0 | 17% | 1 | 3 | 1 | 0 | 25% | 1 | no |
| 0.30 | 4 | 10 | 1 | 0 | 9% | 0 | 4 | 1 | 0 | 20% | 1 | no |
| 0.30 | 16 | 10 | 1 | 0 | 9% | 0 | 5 | 3 | 0 | 38% | 1 | no |
| 0.35 | 1 | 3 | 1 | 0 | 25% | 2 | 2 | 1 | 0 | 33% | 1 | no |
| 0.35 | 4 | 7 | 1 | 0 | 12% | 1 | 3 | 1 | 0 | 25% | 1 | no |
| 0.35 | 16 | 7 | 1 | 0 | 12% | 1 | 4 | 3 | 0 | 43% | 1 | no |
| 0.40 | 1 | 2 | 1 | 0 | 33% | 2 | 2 | 1 | 0 | 33% | 1 | no |
| 0.40 | 4 | 5 | 1 | 0 | 17% | 1 | 3 | 1 | 0 | 25% | 1 | no |
| 0.40 | 16 | 5 | 1 | 0 | 17% | 1 | 4 | 2 | 0 | 33% | 1 | no |
| 0.45 | 1 | 0 | 1 | 0 | 100% | 2 | 2 | 1 | 0 | 33% | 1 | no |
| 0.45 | 4 | 2 | 1 | 0 | 33% | 1 | 3 | 1 | 0 | 25% | 1 | no |
| 0.45 | 16 | 2 | 1 | 0 | 33% | 1 | 3 | 2 | 0 | 40% | 1 | no |
| 0.50 | 1 | 0 | 1 | 0 | 100% | 2 | 1 | 1 | 0 | 50% | 1 | no |
| 0.50 | 4 | 0 | 1 | 0 | 100% | 1 | 1 | 1 | 0 | 50% | 1 | no |
| 0.50 | 16 | 0 | 1 | 0 | 100% | 1 | 1 | 2 | 0 | 67% | 1 | no |

Every row fails rule 2 in both corpora, or in one. Rows with a floor of 0.20 or less
also fail rule 1.

## Why no setting passes

**1. The unscored rule makes wrong links that no constant governs.** Section 8.3 links a
pair too small to score when it is in the same place and its names have one whole vote;
the link is a guess of 0. In the tuning half that rule makes five distinct links, and all
five are labelled wrong:

| corpus | commit | from | to | settings |
|---|---|---|---|---|
| httpx | `2d6c30d` | `tests/client/test_auth.py:SyncMockTransport` | `tests/client/test_auth.py:App` | all 33 |
| httpx | `302fe93` | `httpcore/utils.py:requote_uri` | `httpcore/models.py:URL.is_absolute` | 2 |
| Olifant | `7fa9401` | `ConjureNext.hs:offersFor` | `ConjureNext.hs:conjureAskGate` | all 33 |
| Olifant | `04ec524` | `LanguageInit.hs:withPin` | `LanguageInit.hs:errandQueries` | 3 |
| Olifant | `7fa9401` | `ConjureNext.hs:conjureTestQuestion` | `ConjureNext.hs:causeWords` | 2 |

Two of them are made at every setting, one in each corpus. With one wrong link, a corpus
needs 19 right links to stay within 5 percent; the most any setting makes is 15 (httpx)
and 18 (Olifant). That alone rules out the whole grid.

The same rule is, as far as the report shows, what makes one existing fact pass that the
baseline misses: `910aa90`, the rename of a one-line exception class
(`RedirectBodyUnavailable` to `RequestBodyUnavailable`), correct at all 33 settings. Its
commit is in the held-out half, so its score was not looked at.

**2. A floor of 0.20 or less breaks a fact that passes today.** The fact says
`httpx/_exceptions.py:request_context` was created in `1a6e254`. With the floor at 0.20
or less the pass links it from `httpx/_models.py:Response._wrap_decoder_errors` with a
guess of 0.239. The blind reader of that pair called it unclear. By rule 1 the floor must
be at least 0.25.

**3. A spread of 16 lets through one wrong link with a high score.** In Olifant
`3ca9c36`, `Lsp.hs:choiceOf` is linked to `Lsp.hs:textParam` at 0.548; the real
continuation is `choiceParam`. The link is made at spread 16 at every floor on the grid
and not at spread 4 or 1.

## The scores against the labels, at the widest setting

Leaving the unscored links out, the score separates right from wrong fairly well. In
httpx every scored link from 0.20 up is right or unclear (14 right, one unclear at 0.239),
and the three scored wrong links are at 0.12 or less. In Olifant every scored link from
0.058 up is right except the one at 0.548 above and one unclear at 0.122; the seven
scored wrong links below that are at 0.054 or less, with one right link at 0.046 among
them.

## An estimate without the unscored rule

This is the table above with the guess-0 links taken out. It is an estimate by
subtraction, not a run: without those links the definitions they used are free for other
links, so the counts may move. Only the rows where neither rule fails are shown.

| floor | spread | httpx right | wrong | Olifant right | wrong | right in all |
|---|---|---|---|---|---|---|
| 0.25 | 4 | 12 | 0 | 6 | 0 | 18 |
| 0.30 | 4 | 10 | 0 | 4 | 0 | 14 |
| 0.25 | 1 | 7 | 0 | 5 | 0 | 12 |
| 0.35 | 4 | 7 | 0 | 3 | 0 | 10 |
| 0.30 | 1 | 5 | 0 | 3 | 0 | 8 |
| 0.40 | 4 | 5 | 0 | 3 | 0 | 8 |
| 0.35 | 1 | 3 | 0 | 2 | 0 | 5 |
| 0.45 | 4 | 2 | 0 | 3 | 0 | 5 |
| 0.40 | 1 | 2 | 0 | 2 | 0 | 4 |
| 0.45 | 1 | 0 | 0 | 2 | 0 | 2 |
| 0.50 | 1 | 0 | 0 | 1 | 0 | 1 |
| 0.50 | 4 | 0 | 0 | 1 | 0 | 1 |

By section 9.3's ordering the choice would be a floor of 0.25 and a spread of 4. At that
setting today all 30 httpx facts pass and 31 of 32 Olifant facts; without the unscored
rule the `910aa90` fact would probably be missed again, as it is at the baseline.

## Unclear pairs

Six: two in httpx, four in Olifant. They count for neither side.

## The second grid: unscored pairs never linked

The same 33 settings on the engine at `c102955`, where a pair too small to score is
never linked. `passes` says whether both rules hold; `right in all` is the count the
choice is made on.

| floor | spread | httpx right | wrong | unclear | % wrong | not ok | Olifant right | wrong | unclear | % wrong | not ok | fact broken | passes | right in all |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 0.00 | 1 | 9 | 0 | 1 | 0% | 3 | 12 | 5 | 2 | 29% | 0 | yes | no | 21 |
| 0.00 | 4 | 15 | 3 | 2 | 17% | 2 | 18 | 7 | 1 | 28% | 0 | yes | no | 33 |
| 0.00 | 16 | 15 | 4 | 2 | 21% | 2 | 19 | 10 | 2 | 34% | 0 | yes | no | 34 |
| 0.05 | 1 | 9 | 0 | 1 | 0% | 3 | 12 | 0 | 0 | 0% | 0 | yes | no | 21 |
| 0.05 | 4 | 15 | 1 | 2 | 6% | 2 | 18 | 2 | 0 | 10% | 0 | yes | no | 33 |
| 0.05 | 16 | 15 | 1 | 2 | 6% | 2 | 19 | 3 | 1 | 14% | 0 | yes | no | 34 |
| 0.10 | 1 | 9 | 0 | 1 | 0% | 3 | 11 | 0 | 0 | 0% | 0 | yes | no | 20 |
| 0.10 | 4 | 15 | 1 | 2 | 6% | 2 | 14 | 0 | 0 | 0% | 0 | yes | no | 29 |
| 0.10 | 16 | 15 | 1 | 2 | 6% | 2 | 15 | 2 | 1 | 12% | 0 | yes | no | 30 |
| 0.15 | 1 | 9 | 0 | 1 | 0% | 3 | 8 | 0 | 0 | 0% | 0 | yes | no | 17 |
| 0.15 | 4 | 14 | 0 | 1 | 0% | 2 | 11 | 0 | 0 | 0% | 0 | yes | no | 25 |
| 0.15 | 16 | 14 | 0 | 1 | 0% | 2 | 12 | 2 | 0 | 14% | 0 | yes | no | 26 |
| 0.20 | 1 | 9 | 0 | 1 | 0% | 3 | 7 | 0 | 0 | 0% | 0 | yes | no | 16 |
| 0.20 | 4 | 14 | 0 | 1 | 0% | 2 | 10 | 0 | 0 | 0% | 0 | yes | no | 24 |
| 0.20 | 16 | 14 | 0 | 1 | 0% | 2 | 11 | 2 | 0 | 15% | 0 | yes | no | 25 |
| 0.25 | 1 | 7 | 0 | 0 | 0% | 2 | 5 | 0 | 0 | 0% | 1 | no | **yes** | 12 |
| **0.25** | **4** | 12 | 0 | 0 | 0% | 1 | 7 | 0 | 0 | 0% | 1 | no | **yes** | **19** |
| 0.25 | 16 | 12 | 0 | 0 | 0% | 1 | 8 | 2 | 0 | 20% | 1 | no | no | 20 |
| 0.30 | 1 | 5 | 0 | 0 | 0% | 2 | 3 | 0 | 0 | 0% | 1 | no | **yes** | 8 |
| 0.30 | 4 | 10 | 0 | 0 | 0% | 1 | 4 | 0 | 0 | 0% | 1 | no | **yes** | 14 |
| 0.30 | 16 | 10 | 0 | 0 | 0% | 1 | 5 | 2 | 0 | 29% | 1 | no | no | 15 |
| 0.35 | 1 | 3 | 0 | 0 | 0% | 3 | 2 | 0 | 0 | 0% | 1 | no | **yes** | 5 |
| 0.35 | 4 | 7 | 0 | 0 | 0% | 2 | 3 | 0 | 0 | 0% | 1 | no | **yes** | 10 |
| 0.35 | 16 | 7 | 0 | 0 | 0% | 2 | 4 | 2 | 0 | 33% | 1 | no | no | 11 |
| 0.40 | 1 | 2 | 0 | 0 | 0% | 3 | 2 | 0 | 0 | 0% | 1 | no | **yes** | 4 |
| 0.40 | 4 | 5 | 0 | 0 | 0% | 2 | 3 | 0 | 0 | 0% | 1 | no | **yes** | 8 |
| 0.40 | 16 | 5 | 0 | 0 | 0% | 2 | 4 | 1 | 0 | 20% | 1 | no | no | 9 |
| 0.45 | 1 | 0 | 0 | 0 | 0% | 3 | 2 | 0 | 0 | 0% | 1 | no | **yes** | 2 |
| 0.45 | 4 | 2 | 0 | 0 | 0% | 2 | 3 | 0 | 0 | 0% | 1 | no | **yes** | 5 |
| 0.45 | 16 | 2 | 0 | 0 | 0% | 2 | 3 | 1 | 0 | 25% | 1 | no | no | 5 |
| 0.50 | 1 | 0 | 0 | 0 | 0% | 3 | 1 | 0 | 0 | 0% | 1 | no | **yes** | 1 |
| 0.50 | 4 | 0 | 0 | 0 | 0% | 2 | 1 | 0 | 0 | 0% | 1 | no | **yes** | 1 |
| 0.50 | 16 | 0 | 0 | 0 | 0% | 2 | 1 | 1 | 0 | 50% | 1 | no | no | 1 |

Twelve settings pass. By section 9.3's ordering (most right links over both corpora,
then the higher floor, then the smaller spread) the choice is **`REFERENCED_FLOOR` =
0.25, `WITNESS_SPREAD` = 4**.

At the chosen setting:

- New links in the tuning half: httpx 12, Olifant 7; all 19 judged right, none wrong,
  none unclear. No baseline link is lost and every new link is a guess.
- Guessed links over the whole history: httpx 340 at the baseline, 360 now; Olifant 60,
  71 now (as events carrying a guess: 361 and 384, 64 and 78).
- Existing facts: httpx 29 of 30 correct (27 at the baseline), Olifant 31 of 32 (30 at
  the baseline). The three that now pass are `a7092af` (`percent_encode` to `PERCENT`),
  `36af9d9` (`get_semaphore` to `create_semaphore`) and `4d4869f` (`unitHeader` to
  `ownerHeader`). The two still missed are `910aa90`, the one-line exception class that
  only the removed rule linked, and `64ddfb2` (`nameIs` to `nameMatcher`), whose score
  of 0.218 is under the floor.

What the choice gives up, on the tuning half: at a floor of 0.20 and the same spread
there would be 24 right links and none wrong, but the existing fact for `1a6e254` would
fail, so rule 1 excludes it.

