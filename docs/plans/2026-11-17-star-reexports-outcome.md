# Names a module re-exports: outcome

What was built from `2026-11-17-star-reexports.md`, what was measured, what the review
changed in the design, and what is left. Branch `star-reexports`, 17 November 2026. The
design is `docs/design/2026-11-17-star-reexports.md`.

## The result

Both bars are met on httpx, with room.

| Bar (httpx, at the commit part 3 was measured on) | Result |
|---|---|
| 1. At least 90 percent of the blind facts found as edges | 57 of 59 (0.966): **met** |
| 2. Of 100 edges that exist only because of the lookup, at most 5 percent wrong | 0 wrong, 100 right, 0 unclear: **met** |

- **Without the lookup the same facts stand at 34 of 59 (0.576).** 23 of the 57 found
  rest on a name the engine resolved itself. Of the 30 facts of the kind "through a
  re-export or alias", 28 are found, 23 of them by the engine; the 5 found without it
  (`ASGITransport`, `get`, `SyncByteStream`, `URL`, `codes`) are names the indexer
  happens to give their own symbol, as three of part 3's were.
- **The two misses are one name, `httpx.__version__`, and a different defect.** It is
  both a sub-module of the package and a constant the package imports from that
  sub-module by name. The index says the name is the module; the engine trusts a
  module; the edge goes to `httpx/__version__.py` and not to the constant in it. The
  lookup is not asked, because the index's answer is one the engine trusts.
- **Part 3's own facts go from 54 of 60 to 59 of 60.** The one still missed is
  `Cookies.set`, the method named like a builtin, which this change does not address.
- **Bar 2 was judged by a reader given the sample and the source and nothing else**,
  and then checked by a script over every one of the 1,089 edges the lookup alone
  makes: in each, the using definition writes `httpx.Name`, `Name` is defined in exactly
  one module of the package, and that module is the edge's target. None fails.
- **What the sample cannot show.** All 1,089 edges go from a test to a public name
  written `httpx.Name`: one shape, one level or two of star imports, no two modules
  exporting the same name. httpx has no bare name resolved by the engine (the second
  use of the lookup, design 6.2), and the Django project has no name resolved by the
  engine at all. So the second use, and the cases the review found (below), are covered
  by the probe package and by tests, not by this measurement.

The facts were written from the source alone, by a writer who had seen no index, no
engine and none of part 3's facts, before any code of the lookup existed; their hash
was committed first (`50ac3d6`). The engine was frozen at `d450cc4` (tag `frozen-star`)
after one run from the default store of a working tree, and measured once. Nothing in
the engine changed afterwards.

Two things about the facts themselves:

- **There are 59, not 60.** A checker removed every new fact whose two ends were those
  of a part 3 fact, three times (20, then 5, then 1), and the writer refilled twice;
  the set was closed at 59 with every minimum of the design met. A third of
  independently written facts coincided with the earlier set: the same reader picks the
  same salient examples.
- **None is "a name the tests import from the package by name"**, a kind the design
  asked five of: httpx's tests never write `from httpx import Name`.

## What changed on httpx

At the pinned commit (1,304 definitions, 24,750 names):

| | Part 3 | Now |
|---|---|---|
| Edges | 3,923 | 5,012 |
| Names not resolved | 5,710 | 4,998 |
| of them turned away for pointing at a definition of another name | 712 | 0 |
| Names resolved by the engine | – | 712 (none of them a bare name) |
| Edges that exist only because of the lookup | – | 1,089, to 65 definitions |

The release diff `0.27.0`..`0.28.1`:

| | Part 3 | Now |
|---|---|---|
| Changed through a dependency | 616 | 583 |
| Causes | 39 | 49 |
| With no cause | 125 | 4 |

The 125 were tests whose `httpx.X` names resolved at one end and not at the other. 33
of them left the list: their names now resolve to the same definitions at both ends.
88 now stand under a cause, ten of the causes new (the functions of `_api`,
`Client.__init__` and others). No definition joined the list.

Timings on this machine: the warm diff takes 1.13 s (1.17 s before); deriving the graph
for both ends takes 0.18 s (0.16 s).

The 582-file Django project is as it was: 7,974 definitions, 17,725 edges, 190,578
names, 51,527 not resolved, 2 turned away, none resolved by the engine. It does not
re-export through star imports in a way the lookup reaches.

The line the user sees:

```
Dependencies: python by scip-python 0.6.8, isolated; 4,998 of 24,750 names not resolved; 712 resolved by the engine where the index was wrong.
```

and `"recovered"` in the JSON of `diff`, `index --deps` and `show` (`docs/json.md`).

## What the review changed

The whole-branch review ran the engine with the real indexer on packages made to break
it. Four of its findings changed the rules before the freeze (design section 13, items
1 to 4); none changes a number on httpx.

1. **The lookup no longer depends on the order in which the indexer visits files.** If
   a file visited before the package (a root-level file, a directory that sorts before
   it) reaches a name through a star import, the index writes that name's definition
   at the star import's module name, not the module, and the lookup dropped the star
   import. On httpx the tests sort after the package, so it did not show; a project
   with an `examples/` directory in front of its package would have lost the feature
   for the star imports those examples go through. Where the index names no module
   there, the engine now takes the module the statement spells.
2. **A bare name is not rewritten if the file's own top level also writes it.** The
   engine cannot see an assignment, a `for`, a `with`, or a definition inside an `if`
   or `try`, and each of those gave a wrong edge after a star import.
3. **A bare name stops at the first star import that exports it**, and is left alone if
   what that one exports is a module.
4. **"Does not follow a separator" is tested on the source.**

Also from the review: a module the walk has finished is not entered again within one
lookup. Before, a dense ring of star imports cost every path through the ring (a ring
of 12 did not finish in 90 seconds); now it costs one visit a module, and a test
compares the lookup with a reference written from the design on a few hundred generated
trees.

One correction was made after the fix wave's own re-review, before the freeze: the
spelled module was also taken where the index had named a module the engine cannot use
(an outside one), which could bind `from json import *` to a local `json.py`.

## Found and left

Each was shown with the real indexer by the review unless marked; none occurs on httpx.
The first five are design section 13, items 5 to 9.

- **`__all__` is ignored.** Two star-imported modules that both define a name, the later
  leaving it out of `__all__`: the lookup takes the later, Python the earlier. A private
  name of a star-imported module is found, where Python skips it. The design said this
  only cost edges in code that does not run; that was wrong.
- **`from ..base import *` is resolved to a sibling `base.py`** when there is one. The
  index does not say how many levels up, and part 3's rule for a module's file looks in
  the importing file's own directory first. The correction belongs to that rule.
- **Every name of an import statement counts as bound.** `from .deep.config import load`
  hides a `config` that an earlier star import exports.
- **A wrong module in front of the dot is trusted.** After `import pkg.sub` the index
  says the bare `pkg` is `pkg.sub`.
- **A name bound through `global` inside a function** is not seen by correction 2.
- **An outside module with the name of a local file.** Part 3's rule gives an outside
  module's symbol the same-named file of the tree, before the graph sees it; a
  standard-library star import beside such a file is bound to the local one.
- **A name that is a sub-module and a constant** (`httpx.__version__`): the two misses
  above.
- **`import pkg as p` then `p.beta`** is not recovered: the index calls `p` a local. A
  miss only.
- **A star import in a `try` and another in its `except`:** the lookup takes the later,
  while the index's own answers take the first (reasoned, design call 9).
- **The memo keeps an entry for every module and name visited**, empty answers
  included: about a million entries for a package that star-imports 200 modules and is
  asked 5,000 names.
- **What a second language would trip on** (the review's advice; no defect today): the
  nodes that bind are taken to be import statements whose every identifier is a bound
  name; a star import is a node kind inside the statement; the separator of module
  names is also the member-access token; "the last binding wins" and "every top-level
  member is exported" are code, not data.
- **In the harness:** the second project's optional fact file is found by three lines
  that repeat the shared helper's.

## Left for the owner

- **The second use of the lookup is unmeasured on real code.** A bare name after
  `from pkg import *` is resolved in the probe and in tests; neither corpus has one.
  Correction 2 made it conservative. A project in the settings-file style
  (`from .base import *`) would be the place to measure it.
- **Whether to honour `__all__`.** It needs the engine to read a list of strings out of
  a module, which is language knowledge the core does not have today.
- **Part 3's rule for a module's file** has two wrong answers above (a parent-relative
  import, an outside module with a local namesake). It is the positions' rule and is
  stored by tree, so changing it means a new positions version.
- **A name that is both a sub-module and a name imported from it.**
- **Every reference to a class counts as a use of its `__init__`** (from part 3): of
  the 52 sampled edges to an `__init__`, 45 are calls and 7 only mentions (a
  `pytest.raises`, an annotation, an `isinstance`).
- The tags `base-star` and `frozen-star` are local, like part 3's.

## Rulings made during the build

Each was made by the builder's controller without stopping for the owner; each says
what it costs if wrong.

1. The sub-quota "five names the tests import from the package by name" became "as many
   as exist": httpx has none. *No cost; the count is reported.*
2. The fact set stands at 59. *None: the bar is a share.*
3. Two of part 3's tests wrote a name after a module that defines it and had the index
   point it elsewhere, which this design now resolves. They keep their assertions and
   got fixtures the lookup cannot answer. *A reviewer finds a fixture that no longer
   shows its point; both were reviewed.*
4. Every identifier of a top-level import that is not a star import counts as a binding
   (design 6.1). The reason given at the time, that no right answer is lost, was false:
   see "found and left". *A name hidden behind a module-path part.*
5. No bound on the lookup's work inside a ring of star imports. *Replaced by ruling 10.*
6. In `show`, the engine's count follows the parenthesis about unresolved names instead
   of sitting in it. *A line's wording.*
7. Where the index names no module at a star import, the module is the one the
   statement spells. *A star import bound to a file where the index, unpoisoned, would
   have said another: possible only where part 3's rule used its second half.*
8. A bare name the file's top level also writes is not rewritten. *Names a file
   star-imports and uses at its own top level stay "the module", as before this change.*
9. A bare name stops at the first star import that exports it; "bare" is tested on the
   source. *A few bare names stay as before this change.*
10. A finished module is not re-entered within one lookup. *A wrong or missing answer
    in a cycle; a test against a reference written from the design guards it.*
11. `__all__`, parent-relative star imports, import leaves Python does not bind, a
    wrong module in front of the dot, `global`, and the memo's size are left and
    recorded. *Wrong edges in those shapes.*
12. The defect the fix wave's re-review found was corrected before the freeze, although
    the process allows one fix wave. *One more builder round; the correction only
    removes cases where the fallback applied.*

## Where things are

- Design: `docs/design/2026-11-17-star-reexports.md` (section 13 is the review's
  corrections); plan: `docs/plans/2026-11-17-star-reexports.md`.
- The probe package: `spikes/2026-11-star-reexports/`.
- The facts and their hash: `crates/montjoie-cli/tests/corpus-expected/httpx-reexport-facts.toml`,
  `reexport-facts.sha256`; the test that reproduces bar 1 is `reexport_facts_hold` in
  `crates/montjoie-cli/tests/deps_corpus.rs`.
- The judged sample: `docs/measurements/2026-11-17-star-reexports/httpx-lookup-edge-labels.tsv`
  (the edge, the verdict, the line that shows it, and for an `__init__` whether the
  class is called or only mentioned).
