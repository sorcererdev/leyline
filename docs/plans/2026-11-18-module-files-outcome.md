# Which file a module reference means: outcome

What was built from `2026-11-18-module-files.md`, what was measured, what the build
changed in the design, and what is left. Branch `module-files`, 18 November 2026. The
design is `docs/design/2026-11-18-module-files.md`.

## The result

Both bars are met on both projects, with no disagreement and no wrong edge.

| Bar | httpx | a 582-file Django project |
|---|---|---|
| 1. Among module references the oracle decides, at most 0.1 percent disagree (or 2) | 0 of 1,945: **met** | 0 of 8,299: **met** |
| 2. Edges: httpx the same; on the Django project at most 5 percent of the edges that left or joined wrong | byte for byte the same: **met** | 25 left, none joined, 0 of 25 wrong: **met** |

- **The 25 edges that left are the 25 the design measured as wrong.** Each went from a
  definition that writes a plain `import` of a standard-library module to a project
  file of the same name inside a package. A reader given the edges and the source, and
  a script after it, found every one false as a claim.
- **Before this change**, by the count made for the design: 1 of 814 undefined module
  references disagreed with Python's rules on httpx, and 91 of 6,270 on the Django
  project.
- **httpx did not move at all**, as the design expected: the same 5,012 edges, 24,750
  names and 4,998 unresolved; part 3's facts 59 of 60, the re-export facts 57 of 59; the
  release diff 583 listed, 49 causes, 4 with no cause. The whole-branch review compared
  the engine with `main` name by name on httpx: all 24,750 classifications are the same.
- **The Django project**: 17,725 edges before, 17,700 after; its names (190,578) and
  unresolved names (51,527) are unchanged.

The oracle was written before any code of the rule, by a writer who read none of the
engine and no part of the design but its measurement section; a second reader tested
it against Python itself over five rounds before it was let judge. It decides 1,945 of
httpx's 1,975 module references and 8,299 of the Django project's 8,713, and declines
the rest. The engine was frozen at `c5d19b9` (tag `frozen-modules`), after one run from
the default store of a working tree, and compared once. Nothing in the engine changed
afterwards.

**The references the oracle did not decide** (no bar; read by a second reader given the
rows and the source):

- httpx, all 30: 15 are standard-library names the engine gives no file, right; 15 are
  `httpx.__version__`, given `httpx/__version__.py`, the file that holds the string the
  name is. None wrong.
- The Django project, 90 of 414 (every one of the 34 the engine gives a file, every one
  of the 15 one-name references it gives none, and every ninth of the 365 dotted names
  it gives none): 68 right, 21 right as to the file (a setting read after a star
  import, which the index calls its module), 1 wrong. The wrong one is a setting
  assigned inside an `if`, in a file that also imports that name from the base
  settings by name: the index calls the assignment the base module, and the engine
  follows the import.

## What the engine does now

When the index says a name is a module, the import statement that binds the name
decides which file it is (design 6.3):

- a relative import is the file the statement means, counted from the importing file's
  directory, whatever the index says of it;
- an absolute import is the file the index defines the module in, if it defines it;
  otherwise the file of that name from the importing file's base directory (the nearest
  directory that is not a package), then from the tree's root; otherwise an outside
  reference;
- a name a package re-exports by importing it is what the package's own import means;
- a name after a package is looked for in that package.

The positions now keep what the index said about a module instead of a file guessed
from its name. **Every store runs the indexer once more** for a tree it is asked about;
a store written before this change is not misread and not rewritten (tried in the
review: each version reads its own rows).

Nothing new is shown: no count, no key.

## What the build changed in the design

Six corrections, each from a run with the real indexer (design section 13). The three
that change what the owner approved:

1. **Where an absolute name is looked for.** Approved: from the tree's root only. A
   probe before the final review showed that a project living below the root
   (`backend/apps/...`, imported as `apps.y`), and a script importing its sibling,
   would lose every module reference, where the rule being replaced found them. It is
   now the importing file's base directory, then the root. Neither project has the
   layout; the measurement could not have shown it. The oracle looks in the same two
   places.
2. **A module a package re-exports.** The index writes such a module under the name the
   package's own import gave it. The approved rule gave the package's own file. The
   engine now follows the package's import statement, to a depth of eight.
3. **A relative import decides even against the index's own definition** (found by the
   check of the design before approval, kept here for the record): the index writes a
   relative import's module without its levels, and a root module of that name is
   defined under the same symbol.

The others: a last name is not taken across packages (`pkg.utils` where `pkg` holds
`from email import utils` and a `utils.py`); an alias of a dotted import, re-exported,
is the module the alias names; and a recorded limit, below, for names the interpreter
owns.

The rule this design removed (the one module of the tree whose name ends so) had been
finding re-exported modules by accident; three of the corrections restore, by the
statement, what it found by the name.

## Found and left

Each was shown with the real indexer by the whole-branch review unless marked. None
occurs on httpx; the oracle's verdict shows none on the Django project.

- **Script-style imports from a directory that is a package.** A project below the
  root whose directory also holds a stray `__init__.py`; `tests/__init__.py` with
  `import helpers` beside it; `tests/unit/` importing `tests/helpers.py` one directory
  up. Python finds these only when that directory is on its path. `main` gave them a
  file by looking in every directory above the importing file; the engine now gives an
  outside reference (on a made-up Django-like tree: 13 names, edges from 34 to 24). The
  oracle shares the convention, so the comparison cannot show this cost. See "left for
  the owner".
- **Names the interpreter owns** (`time`, `sys`, `os`): a file of that name at the root
  or in a base directory is given, where Python gives its own module. The oracle
  declines there.
- **An alias re-exported and imported absolutely.** `from mypkg import other2` where
  `mypkg/__init__.py` holds `import mypkg.core.other as other2`: the index writes the
  package's own name there, and the engine gives the package's file, as `main` did.
  Imported relatively, or written `mypkg.other2`, it is the aliased module.
- **A class body's import is taken to be visible in its methods** (rule 2), and of two
  top-level imports of one name the one before a function is taken for a use inside
  it, where Python takes the last.
- **A package and a module file of one name**: the index defines the name in both and
  the engine gives both, as `main` did.
- **A module the index defines comes before a star-imported module of the same name**
  (rule 4 before rule 5), as on `main`.
- **Stub files are never candidates in the graph**: the graph's files are the source
  files. Neither project has a stub.
- **A dotted module name used outside an import** (`apps.y` in `apps.y.z()`) is one
  occurrence over several names, on no name of a definition: no module edge, as before.
- **A setting assigned in a file that also imports it by name** is given the imported
  module (the one wrong row above): the index calls the assignment a module.
- **Member edges to a sibling of an uninstalled package** (`celery.task` to a
  `proj/celery.py`) come from the indexer's own resolution, outside this change.
- **The oracle must not be reused on a tree whose root is a package** without one more
  fix: there it answers "no file" where Python does not settle the answer.
- **What a second language would trip on** (the review's advice; no defect today): a
  level as a count of the separator in a prefix node; a relative level as directory
  arithmetic; a package as a directory holding a candidate file; the base directory;
  what an import binds; sub-module against attribute; only top-level star imports.

## Left for the owner

- **The base-directory rule replaces the approved "from the root only".** It was
  reported when it was made. **Accepted by the owner on 19 November.**
- **Script-style imports from inside a package** (first item above). The alternative is
  to look, for a name the index does not mark as standard library, in every directory
  above the importing file as before. It brings those references back and, with them,
  the uninstalled package given a sibling's file (four imports and no edge on the two
  projects). The build kept the stricter rule: a missing edge over a wrong one.
  **Decided by the owner on 18 November: it stays strict.**
- From the earlier outcomes, unchanged: whether every reference to a class is a use of
  its `__init__`; whether to honour `__all__`; a name that is both a sub-module and a
  name imported from it (`httpx.__version__`, which the engine still gives the module's
  file); the bare-name rule of the star re-exports, unmeasured on real code.
- The tags `frozen-modules`, `frozen-star` and the earlier ones are local.

## Rulings made during the build

Each was made by the builder's controller without stopping for the owner; each says
what it costs if wrong.

1. The probe repository of the real-indexer test is the probe's own files. *None.*
2. The pure resolver was built before its wiring, behind a temporary allowance for
   unused code. *None; removed with the wiring.*
3. The oracle declines wherever Python's machinery does not settle the answer: a name
   outside an import that anything else binds, any star import in the file, a row off
   token boundaries, a standard-library name with a file where it is looked for, an
   extension module beside a source, a stub over a namespace package. *More undecided
   rows, each read.*
4. A module a package re-exports is read from the package's directory (design 13 item
   1). *Superseded by ruling 11.*
5. The oracle follows a package's own import; imports in scopes that do not enclose a
   row are ignored. *An undecided row more or less.*
6. A sub-module of the same name makes a package's import undecided for the oracle; the
   innermost function's import decides. *The same.*
7. An expected probe row is held when the engine's row covers it (the index writes
   `celery.thing` where the row has `celery`). *A probe row held that should not be;
   the oracle on the engine's own listing is the second check.*
8. **An absolute name is looked for from the importing file's base directory, then the
   root, reversing the approved call.** *A module in a base directory named like an
   outside package is taken for it, as Python would when that directory is on its
   path.*
9. Two rows of the probe's expectations (a dotted name used outside an import) were
   dropped. *A module edge for `a.b.f()` is missing, as it always was.*
10. The oracle was not fixed for a tree whose root is a package (the cap of five rounds
    was reached); neither judged tree is one. *None here.*
11. Rule 1's third case and rule 3 follow the package's own import (design 13 item 4).
    *A re-exported module with no file.*
12. Rule 3's last name only where the rest of the name is where the package is (design
    13 item 5). *A sub-module after a package with no file.*
13. The script-style imports are not built; they go to the owner. *Module edges missing
    in projects that import that way.*
14. The review's minors are left and listed. *Wrong or missing module edges in those
    shapes.*
15. A re-exported alias of a dotted import is the module the alias names (design 13
    item 6). *A re-exported alias with no file.*
16. Frozen with the absolute form of a re-exported alias as a known limit. *An oracle
    disagreement for each such reference; there was none.*

## Where things are

- Design: `docs/design/2026-11-18-module-files.md` (section 13 is the corrections);
  plan: `docs/plans/2026-11-18-module-files.md`.
- The probe tree, the oracle and the probe's expected rows:
  `spikes/2026-11-module-files/` (`oracle.py`, `expected-module-refs.tsv`,
  `oracle-on-probe.txt`). The oracle as it judged has the SHA-256
  `51b7bff8cb598dd9cd4f9c3f375b298b386ab22b5bc77596fc6c181768427b6a`.
- The tests that write what the oracle reads: `list_module_references` and
  `second_project_report` in `crates/montjoie-cli/tests/deps_corpus.rs`; the probe with
  the real indexer is `the_module_probe_gives_every_row_its_file` there.
- The reader's labels for httpx's 30 undecided references:
  `docs/measurements/2026-11-18-module-files/httpx-undecided-labels.tsv`. The Django
  project's labels and listings are not in the repository.
