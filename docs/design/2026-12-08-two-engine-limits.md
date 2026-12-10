# Two engine limits: definitions inside statements, and a name as evidence

Date: 8 December 2026. Status: **approved by the owner on 8 December 2026**. The plan
is `docs/plans/2026-12-08-two-engine-limits.md`. Built on 8 and 9 December; amended
after the build: section 15. The outcome is
`docs/plans/2026-12-08-two-engine-limits-outcome.md`.

This is a change to the engine described in
`docs/design/2026-11-14-engine-m1-lineage-and-diff.md` (the main design) and to the last
pass of `docs/design/2026-11-16-matcher-reference-evidence.md` (the reference-evidence
design). It has two parts that do not depend on each other and can be approved, built
and dropped apart.

## 1. Intent

Bar 3 of the question commands was run on 8 December and not met
(`docs/plans/2026-12-05-question-commands-outcome.md`). Of the five questions each
model lost on the Django exam, two were lost by the engine and by nothing else:

- **Q18** (`changed`): a class written inside a top-level `if` is no definition to the
  engine, so the answer lacks it.
- **Q14** (`origin`): a function that a commit moved to another file, renamed with an
  underscore and rewrote is reported as created there, with no link back.

The owner asked for fixes to both. They are faults whoever reads the answers: a model,
a person, or the city.

What this does not do is said here once. With both fixed, each model has at most 21 of
24 questions right where it had 19 (23 if the key is corrected on Q10 and Q11). The
token half of bar 3 is untouched.

## 2. What was found

### 2.1 Definitions inside statements

Which nodes a definition may sit under is language data: `transparent` in
`languages/python/language.toml`. It lists `module`, `block`, `decorated_definition`
and `expression_statement`. An `if`, a `try` or a `with` is not listed, so a function
or class written inside one is not addressable: its code is part of the module's own
top-level code (or of the class's, when the statement is in a class body).

Counted on Django 5.1 by reading the syntax trees: 73 functions, classes and methods
sit inside such a statement at module level or in a class body, and 155 module-level
constants do. Eight names are written more than once, one in each branch
(`django/core/files/locks.py` defines `lock` three times).

**Tried, with throwaway code** (a copy of `main` with seven node kinds added to
`transparent`, nothing else changed; removed afterwards):

| | Django 5.1 | httpx 0.28.1 |
|---|---|---|
| Definitions before → after | 40,753 → 40,861 | 1,304 → 1,305 |
| Added | 108 (53 classes, 55 functions; members of the newly seen classes included) | 1 function |
| Gone | 0 | 0 |
| Existing definitions whose hash moved | 26: 21 modules and 5 classes, in 21 files | 1 module |
| Names written more than once | 12 new `#2` or `#3` addresses | 0 |

The class Q18 lacks, `tests/model_fields/models.py:PersonNoReadImage`, is listed after
the change. The hashes that moved are those of the containers that held the code
before and no longer do. Constants did not change: their pattern in `tags.scm` asks for
an assignment directly under the module.

### 2.2 The move the matcher does not follow

Commit `d658a316` of Django removes
`django/core/checks/templates.py:check_for_template_tags_with_the_same_name` and adds
`django/template/backends/django.py:DjangoTemplates._check_for_template_tags_with_the_same_name`:
another file, an underscore, a function made a method, and the body rewritten. The
matcher was run on that commit alone, by its own public functions, to see which rule
stops the pair:

- A function becoming a method stops nothing. Both are kind `function`, and any pass
  that crosses files also crosses parents.
- The similarity pass scores the pair **0.331**; it links at 0.55
  (`SIMILARITY_THRESHOLD`).
- The last pass links at 0.25 (`REFERENCED_FLOOR`), which this pair passes. But it
  offers only pairs that the users of a name voted for, and here the tests that used
  the old name moved to a new helper, not to the new method. The pair is never a
  candidate.

The second function the same commit moved, `check_string_if_invalid_is_string`, was
rewritten nearly whole: its pair scores 0.009.

**How many such pairs there are.** In the stored history of Django (3,000 commits),
118 commits both create and delete a definition. In 15 of them some deleted and some
created definition have the same own name, leading underscores aside, each the only
one of that name on its side: **25 pairs**, before any score is asked of them (24
functions or methods and one class). Nine
are in the same file under another parent (a test method moved to another class),
fourteen in another file under the same name, two in another file with an underscore
added or dropped. Of the events now stored for that history, 452 are guesses.

## 3. Goals

1. A function, class or method written inside an `if`, `try` or `with` statement, at
   module level or in a class body, is a definition, and so is a module-level constant
   written there.
2. A definition deleted in a commit and one created in it, of the same name apart from
   what the language's data says to ignore, are linked as a guess when their code is
   alike enough and no other pass linked either.
3. Both are measured on real histories before they are kept, and what they changed is
   listed.

## 4. Non-goals

- The second function of 2.2. A pair that shares one percent of its code is not linked
  by its name alone.
- Definitions inside `for`, `while` or `match`. Django has none.
- A function nested in a function. It stays part of the enclosing body (main design
  5.1).
- Lowering `SIMILARITY_THRESHOLD` or `REFERENCED_FLOOR`, or changing any other pass.
- The token half of bar 3, the key's Q10 and Q11, and listing the places of
  `elsewhere`.
- Haskell's rules. No Haskell file changes.

## 5. Anti-goals

- A hash that moves for a definition that neither is nor holds a definition this
  change makes visible.
- A link made by name that takes a definition another pass would have linked.
- A link made by name with nothing in the code to support it.
- A language name in a file under `crates/*/src` other than the registry.

## 6. Constraints

- **The freeze is lifted for these parts only**, by the owner's approval of this
  document: `languages/python/language.toml` and `languages/python/tags.scm` (part 1,
  and the new key of 9.4); `crates/montjoie-history/src/matching/referenced.rs`,
  `crates/montjoie-history/src/params.rs`, and
  `crates/montjoie-history/src/matching/state.rs` only as far as the second round
  needs it to read the language's data (part 2). Everything else that was frozen
  stays frozen: what the other passes do, `State::link`, the other constants,
  `likeness.toml`, `tests.toml`, `deps.toml`, `POSITIONS_VERSION`, Haskell's files.
  The language crate's own code (its configuration and extraction) was never frozen
  and changes where 8.3 and 9.4 need it.
- A store built before either part is rebuilt, not read wrongly. A language's data
  files are already part of what a store is keyed by; part 2 raises `EVENTS_VERSION`
  to 6.
- The engine installs and fetches nothing. No test runs an indexer.

## 7. Approaches

### Part 1

| | What it does | Why not, or why |
|---|---|---|
| **A. Add the statements to `transparent`** | Definitions inside them become members of the module or class. A name written in two branches is `name` and `name#2`, by the rule that already numbers a property and its setter. | **Chosen by the owner.** One line of data for functions and classes; every command gains by it; what moves is small and was counted (2.1). |
| B. Say what is *not* transparent (function bodies) instead of what is | Covers `for`, `while`, `match` as well. | Changes the meaning of a key both languages use, for cases the corpora do not have. |
| C. Leave extraction, and have `changed` look inside the module's code | No hash moves. | Mends one command. `users`, `origin`, `changes` and `copies` still do not see these definitions. |

### Part 2

| | What it does | Why not, or why |
|---|---|---|
| **A. The name as evidence in the last pass** | Section 9. | **Chosen by the owner.** It adds one kind of evidence, above the floor the last pass already has, to pairs nothing else linked. The reference-evidence design rejected names "as the main signal" (its section 7, C); here the code must still be alike. |
| B. Votes carried through newly created definitions | The tests' new helper calls the new method, so their vote would pass on to it. | A new wrapper would pass votes to everything it calls. Hard to bound. |
| C. A lower similarity threshold | The pair links at 0.33. | More guesses in every commit on no new evidence. Rejected once already at 0.50. |
| D. Nothing, and Q14 recorded as a judgement call | | The exam keeps counting it; and fourteen of the 25 pairs of 2.2 are plain moves under the same name. |

## 8. Part 1: definitions inside statements

**8.1 The statements.** `transparent` for Python gains `if_statement`, `elif_clause`,
`else_clause`, `try_statement`, `except_clause`, `finally_clause` and
`with_statement`. (The grammar in use has no separate node for `except*`.)

**8.2 Functions, classes and methods.** Nothing else is needed: the extraction's rule
is already "every ancestor up to the root is transparent or a container". A method
inside an `if` in a class body becomes a member of the class.

**8.3 Constants.** A module-level constant written inside one of these statements, at
any depth, is a definition. An assignment in a class body is not, inside a statement
or outside one: class attributes stay part of the class. How the pattern or the
extraction says "under the module through transparent nodes only, with no container
between" is left to the builder (section 14); if it needs a new key of language data,
the key is named for what it means, and Haskell's file does not gain it.

**8.4 A name written more than once.** `if`/`else` twins get ordinals in source order:
`lock`, `lock#2`, `lock#3`. Nothing new is decided for them:

- `diff`, `lineage`, `changed`, `changes`, `origin` and `copies` treat each as its own
  definition, as they do a property and its setter.
- `users`, `uses` and `reach` already take every definition of one address, whatever
  its ordinal, as one target (`docs/json.md`).

**8.5 What moves.** The hash of a module or class that holds such a definition. No
event records it: a store whose key differs is rebuilt, and every lineage is derived
again from the first commit. Section 12 has the test.

**8.6 The documents.** `docs/json.md` and the main design's section 5.1 say what a
definition may sit inside; both are brought up to date.

## 9. Part 2: a name as evidence

A second round in the last pass (`referenced`), run after its links by votes are made,
and run also when no name has a vote.

**9.1 Which pairs.** An old definition and a new definition of the commit, where:

1. neither has a link from any pass, the vote round included;
2. neither is a file (a module), and neither is a container (a class): a link carries
   every member of the same name with it, whatever its code (`State::link`), and a
   name is too little to carry them on;
3. their names are the same. A definition's name, here, is the last segment of its
   qualified name, without its ordinal and without the prefixes the language's data
   says to ignore. Python's data gives `_`, repeated: `check`, `_check` and `__check`
   are one name. Haskell's gives nothing;
4. each is alone: among the old definitions that satisfy 1, whatever their kind and
   containers included, the old one is the only one of that name, and the same holds
   for the new one among the new. This is counted once, before the round links
   anything. A commit that deletes both `check` and `_check` links neither;
5. they are of the same kind, by the test the other passes use;
6. the pair has a score, and the score is at least `NAME_FLOOR`;
7. (added 9 December 2026, `docs/design/2026-12-09-name-round-containers.md`) when each
   sits directly in a container and neither container has a link from any pass, the
   two containers have the same name, read as rule 3 reads a name.

A pair too small to score is never linked (reference-evidence design, section 14).
Where the two are is not asked: the same file or another. What holds them is asked
only by rule 7.

**9.2 Linking.** Each pair is linked as a guess at its score. By rule 4 no definition
is in two pairs, and by rule 2 no link carries a member, so the order decides nothing
and every link the round makes is one of its pairs.

**9.3 The constant.** `NAME_FLOOR = 0.25`, the value `REFERENCED_FLOOR` has, as a
constant of its own in `params.rs` and in the fingerprint. It is set before the
measurement and is not tuned on it (section 10).

**9.4 The data.** The prefixes are a new key in `language.toml`; the engine's code
names no language and no underscore.

**9.5 What the user sees.** `lineage` and `origin` show the link as they show any
guess: a move, a rename or both, with `(guess 0.33)`. `diff` and `changed` list one
definition moved and changed where they listed one removed and one added.

**9.6 What it does not do.** It does not link the pair of 2.2 that scores 0.009. So
after that commit one of the two methods has its history and the other is created.
That is what the code supports, and the guess value says how much.

## 10. The measurement

**Part 1 is built first.** Every count of part 2, before its build and after, is
taken on the engine with part 1 in it, since part 1 changes which definitions there
are. (If the owner drops part 1, on `main` as it is.)

**Before the build of part 2**, with throwaway code under `spikes/`:

1. Every pair that rules 1 to 5 of 9.1 give is listed, over the stored histories of
   Django (3,000 commits) and httpx (the history its clone holds), each with its
   score.
2. A reader who is not shown the scores judges each pair from the two texts and the
   commit's message: the same definition carried on, or another thing under the same
   name. A second reader judges them again; where the two differ the pair is counted
   as wrong.
3. **Bar: of the pairs at or above 0.25, at most one in ten is judged wrong, and each
   wrong one is listed.** Reported under no bar: the pairs judged the same that fall
   below 0.25, what other floors would have linked, and the pairs of classes that
   rule 2 leaves out.
4. The floor is not moved to pass. If the bar is missed the design comes back to the
   owner. It also comes back, whatever the verdicts, if fewer than ten pairs are at or
   above the floor: that is too few to stand as a rate, and the owner decides on the
   list itself.

**After the build, once, on frozen code**, on Django and httpx:

5. Part 1: no definition is gone; every definition added is inside one of the
   statements of 8.1; every hash that moved belongs to a module or class that holds
   one. Each count is reported beside those of 2.1. An existing definition whose
   address gains or changes an ordinal, because a definition of its name inside a
   statement now stands before it, is not gone: it is listed as renumbered, with its
   hash unchanged.
6. Part 2: every event of the history with part 1 alone is in the history with both,
   except the `created` and `deleted` events of the pairs linked, which are replaced
   by the link's events, and what follows from a lineage now carrying on where it
   ended. The pairs linked are those of step 1 at or above the floor, and no other.
7. `changed` for Q18 lists `PersonNoReadImage`, and `origin` for Q14 gives the key's
   address and commit.
8. The measurement of the question commands (`spikes/2026-12-question-lists/real.py`)
   is run again: bars 1 and 2 are still met on the public keys, and each answer
   that differs from 5 December is listed with its cause.
9. The time to index Django's 3,000 commits from nothing is reported. It has not been
   timed whole.

The model arms are not run again unless the owner asks for it.

## 11. Calls the designer made

Each is the owner's to reverse.

1. **`with` is included**, with `if` and `try`. Django's tests define three classes
   inside one.
2. **Constants are included** (8.3), as their own task, so that they can be dropped
   without the rest. They are most of the names written twice (`HAS_X = True` in a
   `try`, `HAS_X = False` in its `except`).
3. **What a name may lose is language data** (9.4), not a rule in the engine's code.
4. **The name rule asks for one definition of the name on each side** (9.1, rule 4).
   Eight names in Django's history fail it and stay unlinked.
5. **A class is not linked by its name** (9.1, rule 2), because a link carries its
   members with no look at their code. Of the 25 pairs of 2.2 one is a class, moved to
   another file under its own name; it stays unlinked, and is reported.
6. **The name round runs last**, so it never takes a pair that votes wanted.
7. **`NAME_FLOOR` is fixed at 0.25 before the pairs are judged** and is not tuned.
   With some twenty pairs, a floor chosen after reading them would prove nothing.
8. **Both readers of step 2 are fresh model sessions** that see neither the scores
   nor each other's verdicts.
9. **Part 1 is built before part 2**, and part 2 is measured on top of it
   (section 10).
10. **An existing address may gain an ordinal** (step 5 of section 10). It is reported,
   and does not stop the build.
11. **The pinned answers that move are updated in the build**, each with its cause in
   the commit: the twelve httpx answers and any other test that holds a hash or a
   definition count of a file with a definition inside a statement. A pin that moves
   for any other reason stops the build.

## 12. Tests

- Part 1, in the language crate's rule tests: a class and a function inside `if`,
  `elif`, `else`, `try`, `except`, `finally` and `with`, each addressable; twins get
  ordinals in source order; a method inside an `if` in a class body is the class's
  member; a function inside an `if` inside a function is not a definition; a constant
  inside a module-level `try` is a definition and an assignment inside an `if` in a
  class body is not; the hash of a definition that neither is nor holds one of these
  is what it was.
- Part 2, in the matcher's tests: the pair of 2.2, reduced, links with its score; a
  pair below the floor does not; two created definitions of the name link nothing; a
  pair that votes link is not touched; a pair too small to score does not link; a
  class is not linked by its name, and nor are its members by it; a
  language with no prefixes links `f` to `f` and not `f` to `_f`; a commit with no
  votes still runs the round.
- A store built under `EVENTS_VERSION` 5, or under the old language data, is rebuilt.

## 13. Risks

| Risk | What is done about it |
|---|---|
| The name rule links a removed `foo` to an unrelated new `_foo` | The code must be a quarter alike; both names must be alone on their side; every pair on two histories is judged before the build, against a bar |
| Twenty-five pairs is too few to trust a rate | Said with the result. The rule is narrow by construction, and every pair it makes, not a sample, is read |
| More names written twice make addresses harder to use | Twelve on Django. The dependency commands already take all writings of a name as one target |
| A statement at module level holds a definition and other code, and the module's own code is cut oddly | The extraction already cuts members out of blocks and decorated definitions; the rule tests of section 12 pin the cases |
| Every stored history must be indexed again, and Django's takes long | Timed and reported (step 9). A store is rebuilt on its own when its key differs |
| A pinned answer moves for a reason nobody looked at | Call 11: every moved pin is explained or the build stops |

## 14. Left to the builder

- How a constant inside a statement is captured and a class attribute is not (8.3).
- The name of the new keys of language data.
- Where in `referenced.rs` the second round sits, and how it shares the first round's
  work.
- The form of the throwaway code that lists and scores the pairs.

## 15. After the build

The plan's rulings, which stood, and two corrections. None was the owner's decision;
each is the owner's to reverse.

1. **Constants are captured by one general pattern and a new key of language data,
   `top_level_only`** (8.3): every assignment statement is a candidate, and a kind
   listed there is dropped when it is not at the top of its file. Listing Django 5.1
   took 1.604 s before and 1.611 s after.
2. **The key of 9.4 is `name_prefixes`, and a name is never stripped to nothing**: `_`
   and `__` are compared whole.
3. **Links by name are counted with the last pass's other links.** A counter of their
   own needs a file that stayed frozen.
4. **Rule 4 counts every unlinked definition of a side, of any kind.** A deleted
   function and a deleted class of one name block each other.
5. **`NAME_FLOOR` has no tuning variable.**
6. **A definition in a file with no language takes no part in the name round.**
7. **Corrected: 2.1 counted 155 module-level constants inside statements; the engine
   adds 145.** The count took in assignments inside `for` and `while`, which are not
   opened, and every target of a chained assignment.
8. **Corrected, in the plan: a module's `tree` hash moves when a definition inside
   one of its statements changes**; its `shape` and `skeleton` do not. This design
   does not say otherwise; the plan's test did and was changed.

Three things the measurement and the review showed, which this design does not settle,
are in the outcome under "For the owner": a name a language mandates as evidence, the
round over a range of commits, and the round on Haskell.
