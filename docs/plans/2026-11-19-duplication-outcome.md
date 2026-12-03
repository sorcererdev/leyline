# Copies and near copies: outcome

What was built from `2026-11-19-duplication.md`, what was measured, what the build
changed in the design, and what is left. Branch `part4-duplication`, 19 November 2026.
The design is `docs/design/2026-11-19-duplication.md`.

## The result

Three bars are met. The fourth, the one that judges the alike level on the project the
constants were not settled on, is not.

| Bar | Result |
|---|---|
| 1. The probe: every expected row holds | 44 of 44: **met** |
| 2. Exact levels against the oracle, at most 1 percent of functions put with a different set | httpx 0 of 162, the Django project 0 of 441: **met** |
| 3. Alike families outside tests on the Django project, at most 10 percent not copies | 3 of 14 (21 percent): **not met** |
| 4. `dupes` on the Django project, history indexed, at most 3 s | 0.52 to 0.54 s: **met** |

- **Bar 3.** A reader given the 14 families, the source and the design's definition,
  and nothing else, found 11 copies and 3 not copies. The three are two pairs of schema
  migration files, which a framework writes, and one pair of command-line argument
  set-ups. They are among the smaller families (6 to 18 lines a member). The design
  named this as an anti-goal and as its second risk; the measurement says it is real.
  With 14 families the bar allowed one.
- **Bar 2.** The oracle decides 862 of httpx's 910 listed functions and 3,943 of the
  Django project's 4,253, and agrees with the engine on every one that either puts in a
  family. What it declines is almost all functions holding two string literals side by
  side. Of the functions in an engine set, it declined 4 of 166 on httpx and 7 of 448
  on the Django project.
- **Nothing existing moved.** The whole-branch review compared this branch with `main`
  on httpx: `defs --json` at `0.28.1` is the same byte for byte, `diff 0.27.0 0.28.1`
  and 139 lineages are unchanged, the store's schema and content are the same and each
  binary reads the other's store. `--level identical` gives `main`'s 8 groups on httpx
  and its 56 on the Django project.

The probe, its expected rows and the oracle were written and committed before any code
(`f7af64f`); a second reader tested the oracle over two rounds on 153 cases of its own.
The four constants were settled on httpx alone. The engine was frozen at `e0429ad` (tag
`frozen-dupes`), run once on each project from a fresh store, and compared once.
Nothing in the engine changed afterwards. The oracle changed once after the freeze, in
how it finds a function and not in how it judges one (ruling 17).

## What `dupes` reports now

Families, definitions and lines repeated at each cut of `--level`, outside tests and
under Tests:

| `--level` | httpx | the Django project | Olifant |
|---|---|---|---|
| identical | 3 / 6 / 19 and 5 / 10 / 70 | 34 / 156 / 424 and 22 / 127 / 339 | 33 / 136 / 952 and 45 / 146 / 621 |
| names | 13 / 26 / 132 and 18 / 40 / 176 | 48 / 199 / 707 and 26 / 140 / 372 | 46 / 167 / 1,009 and 52 / 175 / 763 |
| values | 23 / 53 / 575 and 45 / 114 / 553 | 78 / 292 / 1,162 and 55 / 241 / 1,050 | 56 / 192 / 1,086 and 53 / 190 / 891 |
| alike (the default) | 27 / 66 / 1,528 and 68 / 169 / 1,004 | 87 / 321 / 1,720 and 81 / 318 / 1,967 | 59 / 207 / 1,263 and 54 / 195 / 905 |

Each step is worth about what the design's spike said: on the Django project the
lines repeated outside tests go from 424 for identical copies to 1,720.

On httpx the report opens with the two client classes (alike, 87 percent, 711 lines
repeated), then `post`, `put` and `patch` in each of the three places they are
written, each marked the same but for names and values.

Timings on this machine: the reports at all four cuts take 0.11 s on httpx, 0.56 s on
the Django project and 0.72 s on Olifant; a generated tree of 2,000 functions about 80
percent alike takes 1.16 s.

## The constants

`ALIKE_THRESHOLD` is 0.8. A reader given httpx's alike families outside tests at four
thresholds, without the thresholds, found:

| Threshold | Families | Not copies | Lines repeated outside tests |
|---|---|---|---|
| 0.5 | 23 | 2 | 1,733 |
| 0.6 | 19 | 2 | 1,686 |
| 0.7 | 14 | 1 | 1,525 |
| 0.8 | 12 | 0 | 1,528 |

The plan's rule takes the setting with the most lines among those with at most 5
percent not copies; only 0.8 qualifies. The family that fails up to 0.7 is five module
functions that share one long signature and do two different things. `ALIKE_RUN` (5),
`ALIKE_MIN_SIZE` (50) and `VALUES_SHARE` (one half) are the values the design started
from: on httpx the threshold moves the result most, and only it was put to the reader.

## Read without a bar

By the same readers, with a fourth verdict, boilerplate, for declarative code written
by rote:

| What was read | Copies | Boilerplate | Not copies | Unclear |
|---|---|---|---|---|
| httpx, names and values families outside tests (12) | 12 | 0 | 0 | 0 |
| httpx, alike families outside tests (12), read while settling the threshold | 12 | – | 0 | 0 |
| httpx, alike families under Tests (27) | 27 | – | 0 | 0 |
| The Django project, names and values families outside tests (46) | 23 | 21 | – | 2 |
| The Django project, alike families under Tests (30 of 37) | 27 | – | 3 | 0 |
| Olifant, families outside tests at any level (30 of 59) | 21 | 8 | 0 | 1 |

- **Half the exact families of the Django project outside tests are boilerplate**: 21
  of 46. Four are migration files, four are model declarations, and the rest are
  other declarations written by rote. They are the same but for names and
  values, as the report says, and they say nothing about duplicated logic. Design call
  14 expected some; this is how many.
- **Olifant.** Eight of the thirty are record type declarations and tables that map
  constructors to text. One family differs in a function called, which that language's
  data treats as a name.

## What the build changed in the design

Six corrections, design section 13. The one that reverses what the owner approved:

- **Families inside families** (6.5). The approved rule hid a family whenever all its
  members lay inside members of some other family. It hid true copies: on httpx the
  client's `post`, `put` and `patch`, one function three times in one class, vanished
  from the default report because the two client classes are alike, and the default
  report listed less than `--level values`. Now a family around others vouches for
  one copy in each of its members and no more. With the levels cut at identical the
  report is today's on both projects; in a corner it lists a group today's rule hides.

The others: an f-string is one value whatever its pieces of text; a definition is
never alike to a definition inside it (a thin class scored 94 percent with its own
inner class); a set of equal definitions is taken whole, so no definition stands in
two families; a score of 1 prints `alike, 100%`; the parsing lives in the new crate.

## Found and left

- **Framework set-up reads as alike**, and as exact where two declarations have one
  shape. This is the bar that was missed. `--level` cuts the alike level away; nothing
  cuts boilerplate from the exact levels.
- **In a listed family inside an alike family, every member is shown though only one
  container's count.** httpx's client methods print "10 copies" for five methods
  written in two classes; the lines repeated are right.
- **Thousands of mutually alike definitions that are not equal** (generated code) cost
  time and memory by the square: 6,000 took 18.8 s and 2.3 GB in the review. Equal
  ones cost nothing.
- **A format specification in an f-string is code**, so `f"{a:>10}"` and `f"{a:>12}"`
  are not the values level. `1j` is an integer to the grammar, so it shares a mark
  with `1`. `f"{x=}"` is kept verbatim, so a renamed copy that holds one is not the
  names level.
- **In Haskell an operator is a name**, as `skeleton` already has it, so a copy with
  an operator or a called function swapped is the same but for names.
- **A threshold above 1 panics** in the pair finder; the command cannot pass one.
- **`dupes` still indexes the history first**, as before: about a minute on a store
  that has never seen the repository.
- **Minor, from the reviews, not fixed:** one sink does not pass on every hook; a
  walk function has eight arguments; the frame and the blank text are two walks; a
  file's path is read from its module's address; three test files carry their own
  copy of a small generator; a helper is public only for a test.

## Left for the owner

- **Whether to merge with bar 3 missed.** The exact levels and the machinery are
  sound; the alike level is 79 percent right on the one project it was judged on
  blind, and the misses are of one kind. **Decided by the owner on 3 December: merged
  as built.**
- **What to do about rote code.** Three ways, none built: leave it and say so; let a
  project exclude generated files (it can today with `.montjoie/ignore`, which takes
  them out of everything, not only `dupes`); or weigh a run by how rare it is in the
  tree, so that what every migration shares counts for little. The third is a design
  of its own and wants a project the designer has not seen.
- **The nesting rule replaces the approved one.** Reported with the result; merged
  with it.
- **The Django project was not a blind hold-out for the exact levels' spike**, as the
  design said. Bar 3's reader was blind; the designer was not.
- From the earlier outcomes, unchanged: whether every reference to a class is a use of
  its `__init__`; `__all__`; a name that is both a sub-module and an imported name; the
  bare-name rule of the star re-exports.
- The tag `frozen-dupes` is local, like the earlier ones.

## Rulings made during the build

Each was made by the builder's controller without stopping for the owner; each says
what it costs if wrong.

1. Task 3's generated inputs come from a small generator in the test file. *A weaker
   generator than a property library's.*
2. Task 5's test of 2,000 definitions asserts a result besides printing a time. *None.*
3. An f-string is one value whatever its pieces of text. *An engine that wrote each
   piece would have been as defensible.*
4. For functions that are mostly values the oracle keeps a number as its token and a
   string as its prefix and the text between its quotes. *None seen.*
5. The oracle was left with two edges of its second review (it declines a quote at the
   end of a triple-quoted f-string piece; it does not catch two spellings of one
   path). *An undecided function more.*
6. `1j` shares the integer mark. *A copy that turns a real number imaginary is the
   values level.*
7. Haskell's operators stay names. *Exact families there can hold functions that
   differ in an operator.*
8. The pair finder was rewritten in Task 3's review (4 to 10 s on 3,500 units; now
   0.12 s), exactly: its result is that of scoring every pair, fuzzed on 54,000
   inputs. *None found.*
9. The joining was fixed when Task 5 showed it cubic near the threshold (185 s to
   0.6 s), checked against the rule as written on 400 inputs. *None found.*
10. **The nesting rule of 6.5 is replaced** (above). *More nested families are listed;
    a reader may count the members of both containers.*
11. A definition is never alike to one inside it. *None.*
12. A set of equal definitions is taken whole for the floors. *A set straddling a
    floor is listed where its smaller member alone would not be.*
13. Left and recorded: the cost of many unequal alike definitions; declarative code;
    format specifications. *Reports on generated or declarative code.*
14. Only the threshold was put to the reader. *A better run length or floor is not
    found.*
15. The threshold is 0.8 by the plan's rule, though 0.6 found 10 percent more lines on
    httpx. *Copies that share between 60 and 80 percent are not listed.*
16. Tasks ran one builder at a time, with the next builder started beside the
    previous task's read-only reviewer. *None seen.*
17. **The oracle was changed once after the freeze**: a listed last line may run over
    blank and comment lines, which the engine counts as the function's. Without it no
    listing of real code is read. The second reader's cases and the probe give the
    same answers; both hashes are in the spike's README. *The judge is not byte for
    byte the one committed before the code.*

## Where things are

- Design: `docs/design/2026-11-19-duplication.md` (section 13 is the corrections);
  plan: `docs/plans/2026-11-19-duplication.md`.
- The probe, its expected rows, the oracle and the spike scripts:
  `spikes/2026-11-duplication/`.
- The crate: `crates/montjoie-dupes`. The tests that write what the oracle and the
  readers read: `crates/montjoie-cli/tests/dupes_corpus.rs`.
- The reader's verdicts on httpx at four thresholds:
  `docs/measurements/2026-11-19-duplication/`. The Django project's listings and
  verdicts are not in the repository.
