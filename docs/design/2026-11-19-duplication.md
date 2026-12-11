# Engine milestone 1, part 4a: copies and near copies

Status: approved by the owner, 19 November 2026. The plan is `docs/plans/2026-11-19-duplication.md`.

This is the duplication half of part 4 (section 15.2 of
`docs/design/2026-11-14-engine-m1-lineage-and-diff.md`). The test half (what each test
reaches, section 15.1) is a separate design, after this one.

## 1. Why

`leyline dupes` lists exact copies. Real projects repeat themselves less exactly: a
function carried into eleven modules with one string changed, a client written once for
blocking calls and once for `async`, a seeding script cloned for each new source and
edited by a few lines. The owner wants the report section 15.2 describes: copies grouped
into families, weighed by the lines they account for, so that it reads "these fourteen
modules share this helper" and not a list of pairs.

It is also the shortest way from the engine as it stands to a new result on a real
project that can be shown to someone.

## 2. What was measured

Two throwaway scripts (`spikes/2026-11-duplication/`), which use Python's own parser
and tokenizer and nothing of the engine, were run on httpx at `0.28.1` and on a
582-file Django project. They count functions outside tests, of about five lines or
more. They are an estimate of what each way of defining a copy would find, not a
measurement of the engine.

Lines of repeated code (every member of a family but its longest), cumulative:

| Copies that are | httpx | the Django project |
|---|---|---|
| identical | 4 | 92 |
| or differ only in names | 81 | 322 |
| or also in a literal value | 489 | 530 |
| or share at least 80 percent of their statements | about 690 | about 1,340 |
| or instead: share at least 60 percent of their runs of five tokens, names and values blanked | about 1,460 | about 1,960 |

- **Renamed copies, the level section 15.2 put first, are the smallest step.** The
  stored `skeleton`, at today's floor, adds 10 families to those `dupes` lists outside
  tests on httpx and 17 on the Django project.
- **A changed literal is a large step.** httpx's `post`, `put` and `patch` are one
  function with a different method string, three times over (the module functions, the
  client, the async client). The Django project has one small function in eleven
  modules.
- **A few changed statements is the largest.** `Client.__init__` and
  `AsyncClient.__init__` are 78 lines each. The Django project has a seeding function of
  some 55 to 70 lines in at least six files.
- **Runs of blanked tokens find about twice what whole statements do on httpx**, where
  a twin differs by an `await` inside many statements, and the families read at the 60
  percent threshold were the sync and async twins one would name by hand. On the Django
  project the families at that threshold are mostly right by their names and include a
  few that look like shared boilerplate (argument set-up for command-line tools).
- **The numbers move with the threshold.** On the Django project, runs of five tokens
  give about 870 lines beyond the exact levels at 80 percent, 1,250 at 70 and 1,870 at
  60. A threshold is a judgement, so what it finds needs a precision bar (section 8).
- **Parsing is cheap.** A cold parse of the Django project's 582 files takes 0.48 s. A
  fingerprint computed when asked costs no more than that.
- **With today's floor of 20 items**, `dupes` lists 56 groups on the Django project and
  8 on httpx. The figure in section 15.2 (309 exact copies among functions outside
  tests) had no floor: most of those are getters of two lines.

The spike read the families of both projects by name. Section 8 says what that costs.

## 3. Goals

1. `dupes` reports families of copies at four levels: identical; the same but for
   names; the same but for names and values; alike.
2. The first three are facts: two members of such a family are equal under a stated
   rewriting, with no threshold.
3. The fourth is a judgement with a number: every two members of an alike family are
   at least the threshold alike, and the family says how alike its least alike pair is.
4. A family lists all its members once, with its size and the lines it repeats, and
   families are ordered by lines repeated.
5. Test code is reported apart from other code.
6. Language-neutral: what a literal is and where test code lives are data.
7. No existing hash moves, the store's schema does not change, and nothing in the
   matcher changes.

## 4. Non-goals

- The test half of part 4: reach, overlap, affected tests.
- Copies of a part of a definition (a block repeated inside two otherwise different
  functions). The unit is the definition.
- Copies across repositories, and when or from where something was copied.
- Advice. The report says what is alike, not what should be merged: a sync and async
  twin is listed like any other family.
- A stored fingerprint. Section 15.2 left open whether a fourth hash is stored; it is
  not (section 10, call 1).
- Honouring a "do not report this family" list.

## 5. Anti-goals

These would make it a failure even if it runs:

- A family that chains unlike things: A like B, B like C, so A and C are listed
  together though they are not alike.
- A report whose top is data or boilerplate: tables of one shape, argument set-up
  that two tools share only because the framework asks for it.
- An alike family shown as if it were a fact, or an exact family shown with a score.
- A language's name in the engine's source, or an existing hash that moves.

## 6. The design

### 6.1 Two new texts of a definition

The normaliser writes a definition's text in two ways today: with identifiers as they
are (`shape`) and numbered by first occurrence (`skeleton`). It gains two more. Both
are computed when `dupes` runs, from a parse of the files at the revision; neither is
stored, and neither is shown.

- **The frame.** The `skeleton` text with every literal written as a mark that names
  its kind and nothing else. Its hash says "the same but for names and values".
- **The blank text.** The frame's text with every identifier written as one and the
  same mark. Two definitions that differ by an inserted line keep most of this text in
  common, which they do not under numbering (every later number shifts). A
  definition's **runs** are the hashes of every `ALIKE_RUN` consecutive items of its
  blank text, with repeats; one hash of all its items when it has fewer.

What a literal is comes from a new data file per language,
`languages/<name>/likeness.toml`: a list of node kinds, each with the kinds of its
children that are still written. A node of a listed kind is written as a mark naming
the kind, followed by those children as the `shape` text writes them; the rest of it is
not written. The frame changes nothing else. For Python this must give:

- two strings that differ only in their text are equal, the empty string included
  (the grammar gives an empty string no text node, so the mark is the string's, not
  its text's);
- a string's prefix letters stay, as the `shape` text has them: a bytes literal is not
  a text literal;
- an expression interpolated in a string stays code; the text around the expressions
  is part of the string's one value, so how many pieces of text there are, and where,
  does not matter (`f"{x}"` and `f"x={x}"` are the same but for values);
- two strings written side by side are two values, not the one string they make;
- `True`, `False` and `None` stay as they are (call 2);
- an integer and a float are different marks (call 3).

`language.toml` is not touched. The existing `shingles` walk (runs of three items of
the `shape` text, which the matcher reads) is not touched.

### 6.2 A definition with everything inside it

`tree` already hashes a definition's `shape` with the `tree` of each definition
directly inside it, in source order. The same combination over `skeleton` and over the
frame gives, for each definition, three whole hashes: identical, names, values. They
are values of one run and are not stored.

Numbering starts again in each definition, as in `skeleton` today, and a definition's
own name is the same mark in every definition. So the names level holds two classes
equal when each member of one is a renaming of the member in its place in the other,
even if the two members were renamed differently (call 13).

A definition's whole size is its own items and those of everything inside it, as in
`dupes` today. Its whole runs are its own runs together with the runs of every
definition inside it (a union with repeats; no run straddles two definitions). Its
lines are `end_line - start_line + 1`.

A definition is **mostly values** when, of the identifiers and literal marks in it and
in everything inside it, at least `VALUES_SHARE` are literal marks: it holds more
values than names. It is data, a table or a list of constants. Data of one shape is
not a copy, so a definition that is mostly values takes part at the identical and
names levels only. (Punctuation does not count: a string is three items of which one
is the mark, so a share of all items would never call a table of strings data.)

### 6.3 Exact families

The definitions, with their addresses, kinds, `tree`, `skeleton`, sizes and lines, are
those the store gives for the revision, as `dupes` reads them today. The parse adds to
each its frame, its runs and its counts of identifiers and literal marks, matched by
file and by position in the file. A file the index left out is not parsed.

Among the definitions that are not modules and have a whole size of at least
`DUPES_MIN_SIZE` (20 items, as today):

1. Definitions of one kind are put together when their whole values hash is equal; for
   those that are mostly values, when their whole names hash is equal. (Whether a
   definition is mostly values follows from its frame, so the two never mix.)
2. A set of two or more is a family. Its level is the tightest that holds for all its
   members: **identical** when their `tree` is one, **names** when their whole names
   hash is one, otherwise **values**.

With the levels cut at identical, the families are exactly today's groups.

These sets are the **exact sets**. They are kept whatever 6.4 does with their members.

### 6.4 Alike families

A definition takes part when it is not a module, is not mostly values, and has a whole
size of at least `ALIKE_MIN_SIZE`.

1. **Units.** The definitions that take part, with those of equal whole values hash
   taken as one unit (they have the same runs).
2. **Scores.** The likeness of two units of one kind is the multiset Jaccard of their
   whole runs (`sorcerer_leyline_lang::similarity`). Every pair that scores at least
   `ALIKE_THRESHOLD` is found, and no pair is dropped for speed: the result is that of
   scoring every pair.
3. **Joining.** The pairs at or above the threshold are taken in descending score, ties
   by the first address of each unit. Two groups are joined when every unit of one
   scores at least the threshold with every unit of the other. This is the rule that
   prevents chains: every two members of a family are at least the threshold alike.
4. **Families.** A group holding more than one unit is an **alike** family of all the
   definitions of its units; its likeness is the lowest score between two of its units.
   A group of one unit is the exact family of 6.3, if it is one. Inside an alike
   family, the members of one exact set stay marked as such (6.7): that they are equal
   is still a fact.

A definition that is alike to some members of a family and not to all is left out of
it. It may head another family or be listed in none (section 11).

The four constants start from the spike (`ALIKE_RUN = 5`, `ALIKE_THRESHOLD = 0.6`,
`ALIKE_MIN_SIZE = 50`, `VALUES_SHARE` one half) and are settled on httpx during the
build, before the freeze (section 8). They live with the new code, not in the matcher's
parameters.

### 6.5 Families inside families

As today: a family whose every member lies inside a member of some other family, at any
depth, is not listed (an identical class is one family, not one for each method). A family
with a member outside lists them all.

A family's **lines repeated** is the lines of its members less its longest member,
where the members that lie inside a member of another family count as one member (the
longest of them): the family around them already counts those lines.

### 6.6 Test code apart

`languages/<name>/tests.toml` holds path patterns, in gitignore syntax, for the files
that are test code (for Python: a `tests` or `test` directory at any depth, `test_*.py`,
`*_test.py`, `tests.py`, `conftest.py`). A definition is test code when its file
matches. The test half of part 4 will add what a single test is; this file is where it
goes.

Families are formed over all code together. A family is reported under **Tests** when
every member is test code, and under the main heading otherwise, so a helper copied
from the source into the tests is not lost.

### 6.7 The report

`leyline dupes [PATH] [--at REV] [--level LEVEL] [--json]`. `--level` is the loosest
level reported: `identical`, `names`, `values` or `alike`, the default. It cuts the
levels before families are formed: with `--level names`, a family is two or more
definitions equal at the names level.

```console
$ leyline dupes
Outside tests: 3 families, 13 definitions, 251 lines repeated
alike, 65% or more: 4 copies, 46 to 70 lines, 174 repeated
  importers/east.py:load_east
  importers/north.py:load_north
  importers/south.py:load_south
  importers/west.py:load_west
same but for names and values: 7 copies, 9 lines, 54 repeated
  sources/a.py:closes_at
  ...
identical: 2 copies, 23 lines, 23 repeated
  src/east.py:merge_rows
  src/far.py:merge_rows
Tests: 1 family, 2 definitions, 12 lines repeated
same but for names: 2 copies, 12 lines, 12 repeated
  tests/test_east.py:test_merge
  tests/test_far.py:test_merge
```

Under each heading, families come by lines repeated, largest first, then by first
address; members in address order. In an alike family, the members of an exact set of
two or more are listed together, one step further in, under a line that gives their
level:

```console
alike, 83% or more: 6 copies, 36 lines, 180 repeated
  same but for names and values:
    httpx/_client.py:AsyncClient.patch
    httpx/_client.py:AsyncClient.post
    httpx/_client.py:AsyncClient.put
  same but for names and values:
    httpx/_client.py:Client.patch
    httpx/_client.py:Client.post
    httpx/_client.py:Client.put
```
 Both headings are always printed. `PATH` keeps the
families with a member under it, as today.

`--json` changes shape (call 9): `groups` and `items_duplicated` give way to

```json
{
  "commit": "<full commit id>",
  "code":  { "families": [], "definitions": 0, "lines_repeated": 0 },
  "tests": { "families": [], "definitions": 0, "lines_repeated": 0 }
}
```

with each family as

```json
{
  "level": "alike",
  "likeness": 0.65,
  "lines_repeated": 174,
  "definitions": [ { "address": "importers/east.py:load_east", "lines": 70, "size": 512 } ]
}
```

`likeness` is present for `alike` only. `size` is the whole size in items. In an alike
family, a definition that is in an exact set with others of the family also has
`"exact": { "set": 1, "level": "values" }`, the number being the same for the members
of one set.
`docs/json.md` and the README are rewritten for it.

### 6.8 What this touches

- `sorcerer-leyline-lang`: the two texts, the runs, the reading of `likeness.toml` and
  `tests.toml`. No change to `shape`, `skeleton`, `tree`, `meaning`, `shingles`, or to
  any file the matcher reads.
- A new crate for the families (pure: definitions with their hashes, runs, sizes and
  lines in; families out).
- `sorcerer-leyline`: `dupes` indexes and reads the store as today, then parses the files
  of the revision under the same ignore file and file budget, and prints the report.
- Two new data files for each language. Nothing in the store.

## 7. Approaches

How far "near" goes, put to the owner on 19 November with the table of section 2:

1. **Equal fingerprints only** (levels one to three). Every family a fact. It misses
   the largest families of both projects.
2. **Both tiers**, the exact levels and an alike level kept apart in the report.
   **Chosen by the owner.**
3. **Likeness only**, an exact copy being one that scores 1. Simpler to explain, and it
   gives up the exact claim.

Within the alike level, the designer's choices:

- **What is compared.** Whole statements need each language to say what a statement
  is, and found about half as much on httpx. Runs of blanked items need only the list
  of literal kinds and reuse the engine's multiset Jaccard. Runs were taken.
- **How families are joined.** Joining whenever one pair is alike (connected
  components) gave a family of 17 on the Django project at 60 percent of statements.
  Joining only when every pair is alike was taken: a smaller family that is true of
  all its members.
- **Stored or computed.** A fourth stored hash means a new schema and a re-index of
  every store for half a second saved. Computed was taken.

## 8. The measurement

Projects: httpx at `0.28.1` and the 582-file Django project at one recorded commit,
both read-only, with stores under `target/`; and Olifant's Haskell sources, reported
only.

Written before any code of this design, and committed first:

- **A probe tree** (`spikes/2026-11-duplication/probe/`) of planted copies and decoys,
  with the expected rows: which definitions are one family and at which level, and
  which must not be together. It covers at least: a verbatim copy; a copy with every
  name changed; with a string and a number changed; a class copied with its methods
  renamed (one family, its methods not listed); the same class with its methods in
  another order (alike, not exact); one statement in ten added; one removed and one
  changed; a sync and async twin; half the statements different (not together); two
  functions that share only set-up boilerplate with different arguments (not
  together); two data tables of one shape with different values (not together) and two
  equal ones (identical); two equal functions under the floor (not listed); a chain in
  which the first and the last are plainly unlike (not one family); a copy in the
  source and one in a test file (main heading) and two in test files (Tests); a
  `True` against a `False`, a bytes literal against text, a different interpolated
  expression (none of them the values level); an empty string against a full one (the
  values level); a function that calls itself, copied under another name (names); a
  table of strings and a table of numbers, each against one of the same shape with
  other values (not together); and the names and values levels in Haskell. Rows that depend on the threshold are written with wide margins.
- **An oracle for the exact levels** (`oracle.py`, standard library only, never
  executes the tree), by a writer who has read none of the engine and nothing of this
  design but this section and 6.1. Given the engine's listing of the functions it
  compared (path, first and last line), it says which are the same but for names and
  values, by Python's own `ast`: decorators included, docstrings and other bare string
  statements left out, every name numbered by first occurrence (variables, attributes,
  parameters, keyword names, imported names; the function's own name in its `def` line
  is one fixed mark, and a call to itself is a name like any other), every number
  written as its type, every string as its prefix letters in lower case in the order
  written (read from the tokens) and nothing else, an f-string as its prefix letters
  and its expressions as code, its pieces of text left out, `True`, `False` and `None` kept. A function in
  which two string literals stand side by side is declined. The listing marks the functions the
  engine holds to be mostly values; for those the oracle keeps every constant as it is
  written (a number as its token, a string as its prefix letters and the text between
  its quotes).
  It declines where this section does not settle the answer. A second reader tests it
  before it judges. It judges functions only; classes are the probe's. What it is
  compared with is the exact sets of 6.3, written out by a test, not the report.

Then the build, in which the four constants are settled on httpx alone and recorded
with the reason; then the engine is frozen (a local tag), run once on each project from
a fresh store, and compared once. Nothing in the engine changes afterwards.

| Bar | |
|---|---|
| 1. The probe | every expected row holds |
| 2. Exact levels against the oracle, each project | of the functions that the engine or the oracle puts in a family, at most 1 percent (or 2 functions) are put with a different set by the two; every disagreement read |
| 3. Alike families outside tests, the Django project | a reader given each family's source and the definition below, and nothing else, finds at most 10 percent not copies (every family if 100 or fewer, otherwise every n-th in report order to make 100) |
| 4. Speed | `dupes` on the Django project with its history indexed takes at most 3 s on this machine (0.09 s today) |

The reader's definition: a family is **copies** when its members are one piece of code
written more than once, the same steps in the same order, differing in names, in
values, in a few steps added, removed or changed, or in being the `async` form. It is
**not copies** when one member is not that to the others, or when they share only an
idiom or a framework's set-up. Otherwise **unclear**, counted and listed.

Reported without a bar: every family at the names and values levels outside tests on
each project, read by the same reader for boilerplate (call 14); the same reading of
alike families on httpx (where the constants were set, so it
is not independent); 30 alike families under Tests on each project; Olifant's families
counted and 30 read; for each project the families, definitions and lines repeated at
each level; a tree of 2,000 mutually alike generated definitions, timed.

**What weakens bar 3.** The designer's spike read the Django project's families by
name at several thresholds, with Python tokens, before this was written, and the
starting constants come from it. The project is not a blind hold-out. A third project
would be one, and cloning one is not approved; the owner can add it.

## 9. Tests

- The two texts: rows for Python and Haskell that must be equal and rows that must
  differ (a renamed copy, a changed number, a changed string, a string prefix, an
  interpolation, a boolean), in the manner of `rules_python.rs`.
- No existing hash moves (`pinned_hashes.rs`); the matcher's `shingles` are unchanged.
- Families: every two members of an alike family score at least the threshold; the
  result does not depend on the order of the input; the pairs found equal those of
  scoring every pair, on a few hundred generated trees; the lines repeated of nested
  families; `--level identical` equals today's groups on the existing fixtures.
- Mostly values: at the share, just under it, and an empty definition.
- Test code apart: a mixed family, an all-test family, a language with no `tests.toml`.
- The CLI: the report and its JSON on a fixture repository; `PATH`; `--level`.
- The probe with the real parser, and `scripts/check-language-neutral.sh`.

## 10. Calls the designer made

Each says what it costs if wrong.

1. **Nothing is stored.** *Every `dupes` parses the tree (half a second for 582
   files); comparing repositories by the frame would later need it stored.*
2. **`True`, `False` and `None` are not values.** They choose a path more than they
   carry data. *Copies that differ by a flag are alike, not exact.*
3. **A literal's mark names its kind.** *A copy that turns `1` into `1.0` is alike, not
   exact.*
4. **Runs of blanked items, not statements.** *More families from shared idiom; bar 3
   measures it.*
5. **Every pair of a family must be alike.** *A definition between two families is in
   one or neither, and a long gradual chain is cut where the order of scores cuts it.*
6. **Mostly values is data**, told by values outnumbering names. *A function that is
   mostly literal arguments (a long call with constants) is not compared at the values
   and alike levels; a list of declarations that names a type for each value is not
   data by this rule, and is compared.*
7. **Families are formed over all code; Tests holds the families that are all test
   code.** *A family of one source helper and nine test copies sits under the main
   heading.*
8. **Lines, not items, are what is shown and what orders the report.** *Blank lines
   and comments weigh; `size` in the JSON still gives items.*
9. **`dupes --json` changes shape**, and the default report now includes the looser
   levels. Nothing reads the JSON yet. *A script written against today's keys breaks;
   `--level identical` gives today's families in the new shape.*
10. **Test code is told by path alone.** *A test helper outside the test directories
    is reported as code.*
11. **Sync and async twins are families like any other.** *The top of httpx's report
    is its two clients, which its authors chose to write twice.*
12. **A class is compared whole**, by its own runs and its members'. *Two classes that
    share most methods and differ in their shells are one family, and their methods
    are not listed.*

13. **Names are numbered in each definition apart.** It is what `skeleton` does, and a
    numbering that ran across a class's members would be a second normaliser. *Two
    classes whose members were renamed inconsistently (a field called one thing in one
    method and another in the next) are equal at the names level.*
14. **The exact levels have no bar for boilerplate.** Two classes that declare the
    same fields in the same order are the same but for names and values, and are
    listed. They are read and counted (section 8), not held to a number. *Declarative
    code written by rote sits among the exact families.*
15. **The store's definitions and a parse are joined by position.** The index and the
    parse are the same code on the same bytes. *If they ever differ for a file, `dupes`
    fails on it and says so, and does not guess.*

## 11. Risks

- **The threshold is settled on one project and judged on a second that the designer
  has seen.** A project with another style may read worse.
- **Boilerplate.** Framework code written by rote (command set-up, serializers, view
  classes) is alike by construction. "Mostly values" removes the declarative kind; bar
  3 says how much of the rest remains.
- **A definition alike to part of a family is not shown with it.** The report can
  under-state a family.
- **Many alike definitions** (generated code) make pairs by the square. Equal frames
  collapse into one unit first; the timed tree says what is left.
- **`dupes` still indexes the history first**, as today: half a minute to a minute on
  a store that has never seen the repository, for a report that needs one revision.
  Not changed here.

## 12. Left to the builder

- How the whole hashes are combined, and the names of the new things in code.
- The exact node kinds of each language's literals and the test patterns for Haskell.
- How pairs at or above the threshold are found without scoring every pair, provided
  the result is the same.
- The final values of `ALIKE_RUN`, `ALIKE_THRESHOLD`, `ALIKE_MIN_SIZE` and
  `VALUES_SHARE`, settled on httpx before the freeze and recorded with the reason.

## 13. Corrections made during the build

Each is a change to a section above, made by the builder's controller. Where a section
above and this one disagree, this one holds.

1. **An f-string is one value whatever its pieces of text** (6.1, section 8). The first
   wording did not say whether the number of pieces mattered. Found by the oracle's
   second reader, before any code.
2. **Where the parsing lives** (6.8). In the new crate, not in the command, so that the
   corpus tests and the command share it.
3. **Families inside families** (6.5), from the whole-branch review. The approved rule
   hid a family whenever every member lay inside a member of some other family. That
   is right when the other family says so: two classes that are copies say that the
   method in one is a copy of the method in the other. It is wrong otherwise, and it hid
   true copies: on httpx, the client's `post`, `put` and `patch`, which are one function
   three times inside one class, vanished from the default report because the two
   client classes are alike. The rule is now:

   - A member's **cover** is the nearest definition around it that is a member of
     another family. A member with no such definition has none.
   - The members of a family that **count** are those with no cover and, for each
     other family that covers some of them, the members under the one cover that holds
     the most (on a tie, the cover whose address comes first).
   - A family is listed when at least two of its members count. Listed, it shows all
     its members.
   - Its lines repeated are the lines of the members that count, less the longest of
     them.

   A family around others says that its members are copies, and so that the things
   inside them, one in each, are copies. It says nothing of two things inside one
   member, nor of things inside members of different families.

   With the levels cut at identical this lists today's groups and, besides, the few
   that today's rule hides though no group around them says so (6.3).
4. **A definition is never alike to a definition inside it** (6.4), from the same
   review. A class's runs hold those of a class nested in it, so a thin outer class
   scored 94 percent with its own inner class. Such a pair is not a pair.
5. **A set of equal definitions is taken whole** (6.3, 6.4), from the same review.
   Definitions with one frame can differ by an item (an empty string has one fewer
   than a full one), so a floor could fall between them, and one definition could
   stand in two families. A set meets a floor when its largest member does. A
   definition is in one family at most.
6. **A score of 1 is printed `alike, 100%`**, without "or more" (6.7).

