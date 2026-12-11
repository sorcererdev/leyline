# Two engine limits: outcome

What was built from `2026-12-08-two-engine-limits.md`, how it was checked, what the
build changed in the plan, and what waits for the owner. Branch `two-engine-limits`,
8 and 9 December 2026; the code measured is the tag `frozen-two-engine-limits`. The
design is `docs/design/2026-12-08-two-engine-limits.md`; section numbers below are its.

## What is built

- **A definition inside an `if`, `try` or `with` statement is a definition** (part 1),
  at module level or in a class body, to any depth of such statements. Seven node kinds
  joined Python's `transparent`; no engine code changed for functions, classes and
  methods. A name written in several branches gets ordinals in source order.
- **A module-level constant inside such a statement is a definition too.** The tags
  query now captures every assignment statement, and a new key of language data,
  `top_level_only`, keeps a kind that is a definition only at the top from becoming a
  member of a container: a class attribute is still not a constant.
- **A deleted and a created definition of one name are linked as a guess** (part 2): a
  second round at the end of the matcher's last pass, run whether or not any name had a
  vote. The six rules of 9.1 are in `name_round` in
  `crates/leyline-history/src/matching/referenced.rs`. The prefixes a name may lose are
  language data (`name_prefixes`: `_` for Python, none for Haskell), read through
  `sorcerer_leyline_lang::bare_name`. `NAME_FLOOR` is 0.25, in the fingerprint; `EVENTS_VERSION`
  is 6, so every store is rebuilt on first use.

## How it was checked

Four tasks, each built by a fresh builder and reviewed by a fresh reviewer against its
brief; a whole-branch review on the most capable model; one fix wave and its re-review.
The whole suite passed on every task and on the frozen code (70 result lines, none
failed).

### Part 1, on real code (step 5 of section 10)

Every definition of one revision, before (`main`) and after (the frozen code); the same
definition is the same path, byte span and kind. Each added definition was checked with
Python's own parser to sit inside an `if`, `try` or `with`, with nothing but those and
classes above it.

| | Django 5.1 | httpx 0.28.1 |
|---|---|---|
| Definitions before → after | 40,753 → 41,006 | 1,304 → 1,310 |
| Gone | 0 | 0 |
| Added | 253: 53 classes, 55 functions, 145 constants | 6: 1 function, 5 constants |
| Added outside the statements | 0 | 0 |
| Existing definitions whose hash moved | 67: 62 modules, 5 classes, each holding an added one | 4 modules |
| Existing addresses renumbered | 0 | 0 |
| Added that carry an ordinal | 50 | 1 |

The 53 classes and 55 functions are those of the trial of 2.1. The constants are 145
where 2.1 counted 155: that count took in assignments inside `for` and `while`, which
are not opened, and every target of a chained assignment, of which the engine takes the
first.

Listing the definitions of Django 5.1 took 1.604 s before the constants and 1.611 s
after (medians of three), so looking at every assignment and discarding most costs
nothing that can be measured.

### The pairs, before part 2 was built (steps 1 to 4)

Throwaway code (`spikes/2026-12-name-evidence/`) listed every pair rules 1 to 5 give on
the engine with part 1, over 3,000 commits of Django and 1,499 of httpx, with the score
the matcher gives.

| | Django | httpx |
|---|---|---|
| Names with more than one definition on a side (rule 4) | 9 | 25 |
| Classes left out (rule 2) | 1 | 5 |
| Pairs | 24 | 45 |
| At or above 0.25 | 15 | 31 |
| Too small to score | 0 | 4 |

Two fresh model sessions, one on the more capable tier and one on the mid-priced, each
judged all 75 items (69 pairs and the 6 class pairs) from the two texts, the two
addresses and the commit message, without the scores, in orders shuffled differently,
and without each other's verdicts. They agreed on 71.

**The bar was met, narrowly: of 46 pairs at or above 0.25, 4 are wrong (8.7 percent,
against one in ten).** A fifth would have missed it. All four are in httpx:

| Pair | Score | Readers |
|---|---|---|
| `httpcore/pool.py:ConnectionPool.__aenter__` → `httpcore/datastructures.py:Client.__aenter__` | 0.500 | both: another thing |
| `httpcore/backends/sync.py:SyncClient.prepare_request` → `httpcore/client.py:AsyncClient.prepare_request` | 0.438 | both: another thing |
| `httpcore/backends/sync.py:SyncClient.__init__` → `httpcore/client.py:AsyncClient.__init__` | 0.437 | both: another thing |
| `tests/test_sync.py:test_get` → `tests/client/test_asnyc_client.py:test_get` | 0.254 | they differ |

Reported, as the design asks:

- **Judged the same by both and left unlinked: 16.** Twelve score under the floor (from
  0.246 down to the 0.009 of Q14's sibling, which 9.6 expects) and four constants are
  too small to score.
- **Other floors**, for the record; the floor was fixed before the reading and was not
  moved:

  | Floor | Linked | Wrong | Judged the same, left unlinked |
  |---|---|---|---|
  | 0.15 | 57 | 8 | 9 |
  | 0.20 | 53 | 6 | 11 |
  | 0.25 | 46 | 4 | 16 |
  | 0.30 | 41 | 3 | 20 |
  | 0.35 | 32 | 3 | 29 |
  | 0.40 | 25 | 3 | 36 |
  | 0.45 | 19 | 1 | 40 |

- **The six class pairs rule 2 leaves out:** five judged the same by both, one on which
  they differ.

### Part 2, on frozen code (step 6)

Both histories indexed from nothing with part 1 alone and with the frozen code, and
every event compared without its lineage id.

| | Django | httpx |
|---|---|---|
| Events, part 1 alone → frozen | 55,282 → 55,283 | 15,684 → 15,685 |
| Measured pairs at or above the floor | 15 | 31 |
| Linked, each at its measured score | 15 | 31 |
| Any other event that differs | none | none |

Each link takes a `created` and a `deleted` away and gives the events of the link
(`moved` or `renamed` with `from`, and `body_changed`), all at the pair's score.

Olifant's history (Haskell, 1,038 commits) was indexed both ways as well, though no
reader judged it: 11,518 events before and after, and four links by name, all in one
commit, each a function moved from `src/Olifant/Cli.hs` to `src/Olifant/App.hs` under
its own name (scores 0.514, 0.409, 0.339, 0.250).

### The two exam questions (step 7)

- **Q18:** `changed 5.1a1 5.1 tests/model_fields` lists
  `tests/model_fields/models.py:PersonNoReadImage`, and the answer is complete. The six
  `Meta` classes are still listed as added; the key does not count a class nested in a
  class.
- **Q14:** `origin` of
  `django/template/backends/django.py:DjangoTemplates._check_for_template_tags_with_the_same_name`
  gives `django/core/checks/templates.py:check_for_template_tags_with_the_same_name`,
  created in `004b4620`: the key. The move is shown as a guess at 0.33.

### The question commands again (step 8)

`spikes/2026-12-question-lists/real.py` on stores made again with the real indexer, on
the three public keys (the third exam's project was left out). Bars 1 and 2 of the
question-commands design are met as on 5 December: no answer marked complete lacks a
true item, and the counts of key items in the answer, in the remainder and added are
the same for every key. Of 74 rows, three differ from 5 December, and each now equals
its key:

| Row | 5 December | Now | Cause |
|---|---|---|---|
| Django Q14, `origin` | the method's own address, `d658a316` | the key | part 2 |
| Django Q18, `changed` | lacked `PersonNoReadImage` | has it | part 1 |
| httpx Q17, the address at tag 0.12.0 of `httpx/_types.py:AuthTypes` | none: the history began at the move | `httpx/_auth.py:AuthTypes`, the key | part 2: the constant is linked across the move at 0.400, a pair both readers judged the same |

The answer to httpx Q17 is no longer marked complete: the two guessed steps of its
history, one of them the link by name, are its remainder.

### Time (step 9), and the corpus tests

| Indexing from nothing | `main` | Frozen |
|---|---|---|
| Django, 3,000 commits | 82 s | 86 s |
| httpx, 1,499 commits | 14.3 s | 14.4 s |

The ignored corpus tests pass on the frozen code. One expected
file moved and was updated with its cause: a formatter difference in httpx recorded
against the module `httpx/__init__.py` is now recorded against `main`, a function that
file defines inside a `try`. `list_new_links` was not run: it lists links against a
base binary and is not a check; the comparison of events above does its work here.

The model arms of bar 3 were not run again.

## What the build changed in the plan

- **The plan's Task 1 was wrong about one hash.** It said a module's `tree` stays equal
  when a function inside a top-level `if` changes. `tree` covers everything inside a
  definition, so it moves; `shape` and `skeleton` stay. The test asserts that, and the
  plan is corrected.
- **The whole-branch review asked for three fixes, all made:** `docs/store.md` still
  said the events version was 5; two halves of rule 4 (the old side alone; containers
  counted) had no test, which the reviewer showed by breaking each and seeing the suite
  pass; and `docs/json.md` left "of the same kind" out.
- The plan's eight rulings stood. Those that bear on the design are in its section 15.

One rule was broken once during the review: the reviewer ran the Python indexer that
was already installed, on a scratch repository of its own, by leaving `--no-deps` off a
`diff`. Nothing was installed or fetched.

## For the owner

The implementation follows the design in all three; none was changed.

1. **A name a language mandates is weak evidence.** `__init__`, `__repr__`, `__aenter__`
   or `setUp` can link the methods of two unrelated classes when the classes themselves
   are not linked. Of the 46 pairs, 7 have both classes unlinked: 2 are wrong (the two
   `SyncClient` → `AsyncClient` pairs above) and 5 are right, being methods of a class
   that was renamed and rewritten too far for the class to be linked. Leaving such
   pairs out would link 39 with 2 wrong. Leaving out names of the form `__x__` would
   link 37 with 2 wrong.
2. **Over a range the round sees more.** In `diff` and `changed` the round runs over the
   two trees of the range, not commit by commit, so a definition deleted in one commit
   and one created in another can be linked. The bar was measured per commit. No exam
   answer moved for this reason.
3. **Haskell events can change,** as the four Olifant links show. No reader judged them.

## Known limits

- **Sixteen true pairs stay unlinked** under the floor or too small to score, Q14's
  sibling among them, and five of six class pairs.
- **A fallback now hides an import in one lookup.** For `try: from x import f` /
  `except ImportError: def f(): ...`, the fallback is now a definition of the module
  that starts later, and the engine's own lookup of what a module exports takes the
  last binding of a name. It bears on names reached through a star import. Reasoned
  from the code by the reviewer, not run.
- **Twins trade places when branches are swapped:** ordinals follow source order, so
  swapping an `if` and its `else` crosses two lineages with no guess shown.
- **Links by name have no counter of their own** in `index`; they are counted with the
  last pass's other links.
- `for`, `while` and `match` are not opened, and a function inside a function is still
  no definition.

## What is left

- The owner's word on the three observations above.
- `bare_name` is the third place that strips an ordinal (with the matcher's state and
  the dependency half); one helper at the next thaw of the matcher.
- The measurement files are under `target/two-limits/`, which is not committed.
