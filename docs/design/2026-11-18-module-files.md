# Which file a module reference means

Design, 18 November 2026. Status: **approved** by the owner on 18 November. It changes
section 8.3 of `docs/design/2026-11-17-engine-m1-part3-dependency-half.md` (the rule
that gives a module's symbol a file) and section 13 of
`docs/design/2026-11-17-star-reexports.md` (items 1, 6 and 10).

## 1. Why

When the indexer names a module it has no definition for, the engine has to say which
file of the tree that module is, or that it is none. Today it does this from the
module's name alone: it looks for a file of that name in the directory of the file
that mentions it, then in each directory above, and failing that takes the one module
of the tree whose name ends so. It was the best rule available where it lives, in the
code that reads the index, which has positions and no syntax.

The star re-export review found two wrong answers of that rule, and the owner asked for
both to be corrected. Measuring them on the two projects found a third, the check of
this design by a second reader found a fourth, and all four are of one kind: **the name
alone does not say where to look. The import statement does.**

## 2. What was measured

MEASURED on 18 November, with `scip-python` 0.6.8 under the engine's recipe.

**What the index writes** (probe: `spikes/2026-11-module-files/`):

| Written in `proj/sub/user.py` or `proj/usekit.py` | Symbol at the name |
|---|---|
| `from ..base import alpha`, at `..base` | `base/__init__:` |
| `from .. import base`, at `base`, and at each later `base` | `base/__init__:` |
| `from . import base as sib`, at the clause, and at each later `sib` | `base/__init__:` |
| `from .kit import tool`, at `tool`, and at each later `tool` | `` `kit.tool`/__init__: `` |
| `import proj.kit.tool` | `` `proj.kit.tool`/__init__: `` (defined) |
| `import json`, and `json` in `json.dumps` | the standard library's `json/__init__:` |
| `import celery` (not installed), and `celery` in `celery.thing` | `celery/__init__:`, in the project's own package |
| `import requests` beside `requests.py`, in a directory that is not a package | a local, not a module |
| `from apps.y import z` and `import apps.y` in `backend/apps/x/views.py`, the project living in `backend/` | `` `apps.y`/__init__: ``, not the `` `backend.apps.y`/__init__: `` the module is defined under; `z` is resolved |
| `import helper` in `tools/run.py`, beside `tools/helper.py`, `tools/` not a package | `helper/__init__:`; its members are resolved |
| the definition of a `base.py` at the tree's root | `base/__init__:` |
| `from p import tool`, `from . import tool`, `from .. import tool`, where `p/__init__.py` holds `from .kit import tool`: at `tool`, and at each later `tool` | `` `kit.tool`/__init__: `` in all three files |

So for a relative import the index writes the module's name **without its levels**:
the parent's `base` and the sibling `base` are the same symbol in one file, and it is
also the symbol that a module of that name at the tree's root is *defined* under. A
module that is not installed is written like a module of the project. And on the Django
project the reverse also happens: `from .logging import x`, a relative import of the
project's own file, carries the standard library's symbol. Neither the name nor the
symbol's package can be relied on. And a module that a package re-exports by importing
it carries, wherever it is imported from that package, the name the package's own
import gave it: a path from the package's directory, not from the importing file's.

**What the engine does with it today**, every module reference of both projects
compared with Python's import rules (the tree's root as the one place absolute names
are looked for):

| Wrong answer | httpx | a 582-file Django project |
|---|---|---|
| A standard-library module given a project file of the same name | 0 | 50 references to one module, 32 of them outside import statements: **25 wrong edges** |
| `from ..x import`: the importing file's sibling `x` taken for the parent's | 0 | 38 import statements, 18 modules; no edge |
| A package that is not installed given a project file of the same name | 1 import | 3 imports of one package; no edge |
| A relative import given the module of that name at the tree's root | 0 | 0 (shown on the probe) |

Out of 814 and 6,270 module references that have no definition in the index and that
Python's rules decide. The other two rows make no edge today because names inside an
import statement only bind; they make one as soon as something reads the module there,
which the star re-export lookup now does, and so does `from .. import models` followed
by `models.X`. The 25 wrong edges were in the tree part 3 measured; its sample of 100
edges out of 17,725 did not draw one.

Where the name is bound by an import statement of the same file, the statement decides
the file with no exception found: in the part 3 spike a rule that read the statement
agreed with Python's rules on all 1,484 relative imports of the two projects.

## 3. Goals

1. A module named through a relative import is the file that import statement means,
   whatever the index says of it.
2. A module named through an absolute import is the file the index defines it in, if
   it defines it; otherwise the file of that name from the importing file's base
   directory or from the tree's root (6.3), or an outside
   reference. It is never given a project file because one deeper in the tree has its
   name.
3. Nothing changes for a module the index defines that no relative import of the file
   binds, nor for any name that is not a module.
4. The star re-export lookup finds a star-imported module by the same rule.

## 4. Non-goals

- Places Python looks that the tree does not show: `sys.path` changes, `.pth` files,
  pytest's handling of `conftest`. An absolute name is looked for from the importing
  file's base directory and from the tree's root (6.3). A project laid out under `src/` is found by its base directory (section 13 item 3), and is not hurt where the
  indexer resolves its imports itself (those modules are defined in the index).
- Namespace packages (a directory with no `__init__.py`): a module with no file has no
  definition in the engine to refer to.
- A name that is both a sub-module and a name imported from it (`httpx.__version__`),
  `__all__`, a wrong module in front of the dot after `import pkg.sub`: the other items
  left by the star re-export outcome.
- Any change to what is shown: no new count, no new key.

## 5. Anti-goals

- **A right answer lost.** A relative import of a project file named like a
  standard-library module stays that file.
- **Python's rules as code about Python.** What a level is and how an import statement
  is laid out comes from the language's data file; the language-neutral check passes.
- **A stored answer.** What the engine derives from syntax is derived on every call,
  like the graph; the store keeps only what the index said.

## 6. The design

### 6.1 What the positions keep

Today the code that reads the index turns a module's symbol into a file at once (the
file of its definition, else a file found by its name) and stores the file. It will
store what the index said instead: **a module, named so, defined in this file or not
defined** (with what is needed to report it as an outside reference, as today).

This changes the stored form: the positions' version goes from 1 to 2, so each store
runs the indexer once more for a tree it is asked about. Nothing else stored changes.

### 6.2 What the language crate tells about an import statement

For each import statement of a file, besides what it gives today: its **level** (how
many levels up the statement's module starts: 0 for an absolute one), the names of its
**module** (`kit.tool` in `from .kit.tool import run`; none in `from . import x` and in
`import a.b`), and its **imported names**, each with the names of its path and its
alias if it has one. For `import a.b as c` the imported name is `a.b` with the alias
`c`.

Which nodes these are is language data, beside `binds`, `alias` and `star`: for Python,
the kind `import_prefix` (one level for each separator in it), the field `module_name`
and the field `name`.

### 6.3 The file of a module

`file(L, path)`: for a level `L` of 1 or more, the directory of the importing file, gone
up `L − 1` times, then the candidate files of the data file for `path`, in the data
file's order (below), the first that is a file of the tree. For level 0, the same from
the importing file's base directory, then from the tree's root; the base directory is
the nearest directory at or above the importing file's that is not a package (holds no
candidate package file), which is where the file's own top-level package or module is
importable from (section 13 item 3). An empty path at level 1 or more is the package itself
(`from . import x`: the `__init__` file of that directory). No such file: none.

A name at which the index says "a module named `N`" is resolved by the first of these
that applies. "The statement's module path" is the names of its module joined by the
separator, levels left out, as the index writes it.

1. **The name is inside an import statement** of level `L`.
   - It is the statement's module (or covers it): at level 1 or more, `file(L, module)`;
     at level 0, the file the index defines `N` in, else `file(0, module)`.
   - It is an imported name `a` (or its clause with an alias) of a statement that has a
     module or a level. If `N` is the module path followed by `a`, it is the
     sub-module; if `N` is the module path, it is the module (the index writes the
     module's symbol at a variable imported from it). If `N` is neither, the module the
     statement names bound it by an import of its own and the index repeats that
     import's name (section 13 items 1 and 4): the answer is what that import means,
     found by applying this rule to the last top-level import statement that binds `a`
     in the file the statement's module is, and so on to a depth of eight; where that
     file has no such statement, the candidate files for `N`, as a path, in its
     directory; none, no file. Each as above: by `file` at level 1 or more, and at
     level 0 the index's definition first.
   - It is in a statement with neither (`import a.b.c`): the file the index defines `N`
     in, else `file(0, the first names of the path, as many as N has)`. An alias of such
     a name (`import a.b.c as d`), reached by following a package's own import, is
     `file(0, a.b.c)` whatever `N` is (section 13 item 6).
2. **The name is outside import statements, does not directly follow the separator, and
   its text is bound by an import statement of the file** (an imported name without an
   alias, or an alias; for `import a.b`, `a`): as rule 1 for that imported name. If
   several statements bind the text: the last one before the name whose owner is the
   name's definition or one that contains it; failing that, the first in the file.
3. **The name directly follows, across the separator, a name that refers to exactly one
   module whose file is a package's** (`kit.tool` after `from . import kit`;
   `httpx.__version__`; `p.tool` where `p` re-exports `kit.tool`). The file is the
   first of: what the package's own last top-level import of that name means, by rule
   1 from the package's file (section 13 item 4); the candidate for `N`, as a path, in
   the package's directory; the candidate there for `N`'s last name, but only when the
   rest of `N` is the end of the package's directory's path or `N` is one name
   (section 13 item 5). None of them: the next rule. It comes before the index's
   definition for the reason rule 1 does: the index writes such a name without its
   package.
4. **The index defines `N`:** that file, as today.
5. **The file has a top-level star import whose module path is `N`** (a bare name the
   index gives the star-imported module's symbol): that statement's module by rule 1;
   of several, the last.
6. Otherwise it has no file: an outside reference.

A file found is used as a module is used today: the name refers to that file's module.
None found: the name is an outside reference under the symbol's own name, as a
standard-library name is today.

Two things the rules deliberately do not ask. The symbol's package (the project's, the
standard library's, another's): rule 1 keeps `from .logging import x` in the project
although the index says "standard library", and gives `import logging` no file of a
package deeper in the tree although one has that name. And, for a relative import,
whether the index defines `N`: it writes the name without its levels, so its
definition may be another module's.

For an absolute import the index's definition comes first because the indexer knows
places the tree's root does not show (a `src` directory, for one); the root is only
asked when the index has none.

**The candidate files** change order, to the language's: `a/__init__.py`, `a.py`,
`a/__init__.pyi`, `a.pyi` (today a module file is tried before the package of the same
name; Python takes the package). A change of the data file, so of the cache key, which
the new stored form changes anyway.

Today's last resort, the one module of the tree whose name ends so, goes: rule 3 covers
the one case of the two projects where it found the right module, and its other
matches were wrong or unprovable (part 3 spike).

### 6.4 The star-imported module

The star re-export lookup asks which module a star import names. It becomes rule 1
for the statement's module: `file(L, module)` at level 1 or more; at level 0 the module
the index defines there if it names one, else `file(0, module)`. The lookup's own
reading of the statement's names, added in that design's review (section 13 item 1),
is replaced by this, and with it go two of the limits recorded there: a star import
from a parent package (item 6) and an outside module with the name of a local file
(item 10).

### 6.5 What this touches

- The positions (`positions.rs`): the stored form, the version, and the removal of the
  directory walk and the suffix match from there.
- The language crate: the three facts of 6.2 about an import statement. No existing
  hash moves.
- The data file: the node kind of a level, the two fields, and the order of the
  candidate files.
- The graph (`graph.rs`, `exports.rs`): rules 1 to 6 where a name is classified, and
  6.4.

`meaning`, the cause walk, the diff and every output read the graph and need no change.
A definition whose name changes from a module to an outside reference, or to another
module, has another `meaning`; nothing stores it, and both ends of a diff are derived
by the same code.

## 7. Approaches

**A. The statement decides, in the graph step. Chosen.** The positions keep what the
index said; the graph, which has the syntax, applies the language's import rule. The
rule can change later without running the indexer again.

**B. Give the code that reads the index the syntax.** It would parse each file and
store the corrected file. The graph stays as it is, but an answer derived from syntax
is then stored by tree, and each later correction of the rule is a new stored version.

**C. Correct the two cases where the rule lives.** Take the symbol's package into
account, and count the dots in the text the symbol covers (`..base`). It mends
`from ..base import x` and the 25 edges, and cannot mend `from .. import base`, any
later use of the name, or a package that is not installed; and the package is wrong in
the other direction for `from .logging import x`.

## 8. The measurement

The two projects hold almost no instance of what this corrects on httpx (one import),
so blind facts on httpx cannot judge it. It is judged by an exact comparison instead,
the designer's proposal.

**The oracle, written first.** A script, standard library only, that for each file of a
tree finds its import statements with Python's own parser and resolves each one with
Python's own import machinery (the level arithmetic of `importlib`, its file finder
given one directory at a time; for an absolute name from the importing file's base
directory and then the tree's root, as 6.3), without importing or running
anything of the tree. For a module reference at a position it answers: this file, no
file, or "not decided here". It is committed, with its output on the probe, before any
code of section 6. Where Python's machinery alone does not settle the answer the
oracle does not copy the engine's rule; it declines:

- **A sub-module or an attribute** (`from pkg import a`): the sub-module if that file
  exists and `pkg`'s own top level binds no `a` (read with the parser, not run); the
  module `pkg` if only the binding exists; not decided if both do.
- **Several statements binding one name:** decided only if all of them mean the same
  file.
- **A name that follows the separator, and a name no import statement binds** (rules
  3 to 5): not decided.
- **A stub with no source file:** Python's finder knows no `.pyi`; where it finds
  nothing the oracle tries the two stub candidates.

**Freeze, then one comparison.** The engine lists every name at which the index has a
module, with the file it gives or none.

1. **Agreement.** Among the references the oracle decides, on each project: **at most
   0.1 percent disagree, or 2 references if that is more.** Every disagreement is
   listed. Today, among modules the index does not define, 1 of 814 disagrees on httpx
   and 91 of 6,270 on the Django project; among those it defines, none of 1,145 and
   2,435.
2. **Edges.** The edge lists of the engine frozen for the star re-exports and of this
   one are compared. **On httpx they are the same**, and so are the two fact results
   (59 of 60, 57 of 59) and the release diff (583, 49, 4). On the Django project every
   edge that left or joined is read against the source: **at most 5 percent wrong.**
   25 are expected to leave.
3. Reported, no bar: the references the oracle does not decide, each listed for httpx
   and counted for the Django project, and read (today 16 and 8); the counts of names
   and unresolved names for both.

The probe tree gives, with the real indexer, the right file for every row of section
2, including the three `base` modules told apart in one file.

Before the freeze the engine is run once from the default store on a working tree.
Nothing in the engine changes because of what the comparison shows.

**MEASURED (18 November).** The engine was frozen at `c5d19b9` (tag `frozen-modules`),
after one run from the default store of a working tree, and compared once. Agreement:
httpx, 0 of 1,945 decided references disagree (30 undecided), **met**; the Django
project, 0 of 8,299 (414 undecided), **met**. Edges: httpx byte for byte the same, with
both fact results and the release diff as they were, **met**; the Django project, 25
edges left and none joined, all 25 read and found right to remove, **met**. Of the
undecided references read (all 30 of httpx, 90 of the Django project's 414) one is
wrong: a setting assigned in a file that also imports it by name. The oracle was
corrected in five rounds against Python itself before it judged, and the design in six
places during the build (section 13). The whole is in
`docs/plans/2026-11-18-module-files-outcome.md`.

## 9. Tests

- **The language crate**: level, module and imported names for each shape of import
  statement (absolute, one level, several, with and without a module, an alias, a
  dotted import with and without an alias, a star import, a statement over several
  lines in parentheses).
- **The file of a module**: each level; an empty path; a path of several names; each
  candidate in order; above the root; no such file.
- **The six rules**, with hand-made indexes: each row of section 2 as the index gives
  it; a relative import whose name is also a module the index defines at the root; an
  absolute import the index defines outside the root's reach (it is kept); a local file
  named like a standard-library module, imported absolutely (outside) and relatively
  (the file); a variable imported from a module of its own name (`from .version import
  version`); the same name bound by two statements in two functions; a name after a
  module that is a package, bound by `from . import kit`, with and without a module of
  that last name defined at the root; a bare name with the star-imported module's
  symbol; a name nothing binds; a package and a module file of one name.
- **The star lookup**: a star import from a parent package with a sibling of the same
  name; the index naming a definition there; every test of that design unchanged.
- **Stored form**: positions of version 1 are not read as version 2; a module the index
  defines is stored as before.
- **The real indexer**: the probe tree, row by row.
- **Unchanged**: every existing test passes untouched except those that pin the stored
  form or relied on the directory walk.

## 10. Calls the designer made

1. **The statement decides, not the symbol's package** (6.3), because the package is
   wrong in both directions. **For a relative import it also decides against the
   index's own definition**, which may be another module's of the same name; for an
   absolute import the index's definition is kept.
2. **An absolute name is looked for from the importing file's base directory, then from
   the tree's root** (corrected during the build, section 13 item 3; as approved it was
   the root only). Never from a directory that is a package: inside a package Python
   does not look beside the importing file.
3. **The suffix match goes** (6.3), and **a package is tried before a module file of
   the same name**, as Python does.
4. **Of several statements binding a name, the nearest enclosing earlier one** (rule 2).
5. **A name nothing binds, that the index does not define and that follows no module is
   outside**, where today it was given a file by the walk. On the Django project these
   are 5 names assigned in a settings file after a star import, which the index wrongly
   calls the star-imported module; rule 5 keeps them as they are today.
6. **The positions keep what the index said** (6.1), at the cost of one more indexer
   run per tree.
7. **Nothing new is shown.**
8. **It is judged by an oracle built on Python's own import machinery, not by blind
   facts** (section 8), and where that machinery does not settle an answer the oracle
   declines instead of copying the engine's rule.

## 11. Risks

| Risk | What happens if it bites | Answer |
|---|---|---|
| The index writes a module symbol in a shape the six rules do not expect | The name becomes an outside reference where it had a file | Bar 2: on httpx no edge may move; on the Django project every edge that leaves is read |
| A project relies on a place the tree does not show (`sys.path`, a `src` layout the indexer did not resolve) | Its modules are outside references | Reported in the counts; where the indexer resolves them they are defined and untouched |
| The binding statement is the wrong one of several | A module's file from another scope's import | Rule 2's order; a test; rare |
| The oracle and the engine share a misreading of Python | Agreement that proves nothing | The oracle uses `importlib` for the file and the levels, and Python's parser for the statements |
| Every store indexes again | The first call after the change is slow | Once per tree; stated in the outcome |

## 12. Left to the builder

- The stored form of "a module, named so, not defined".
- The shape of what the language crate returns for an import statement, and the names
  of the new data keys.
- Where in the graph step the six rules sit, and what is computed once per file.
- How the engine lists its module references for the comparison.

## 13. Corrections made during the build

1. **A module re-exported by a package** (18 November, from the second review of the
   oracle and a probe). MEASURED: where `p/__init__.py` holds `from .kit import tool`,
   the index writes `kit.tool` at `tool` in `from p import tool`, in `from . import
   tool` inside `p`, and in `from .. import tool` below it: the name the package's own
   import gave the module, a path from the package's directory. Rule 1 as approved
   gave such a name the package itself, and rule 3 looked only for the last name
   beside the package. Rule 1's third case and rule 3 now read the name as a path from
   the package's directory. The rule this design removes (the one module of the tree
   whose name ends so) happened to find these.
2. **Where the root is not what Python asks** (from the first review of the oracle). An
   absolute name that the interpreter owns (`time`, `sys`, `os`) is never the file of
   that name at the tree's root; rule 1 gives it that file. The oracle declines there.
   Left: the engine has no list of such names.
3. **Where an absolute name is looked for** (18 November, from a probe before the final
   review). MEASURED: for a project that lives in a directory below the tree's root
   (`backend/apps/...`, imported as `apps.y`), and for a script importing its sibling
   in a directory that is not a package, the indexer resolves the import (the names
   reached through it carry their definitions) and writes the module under the name as
   written, which is not the name the module is defined under. Looked for from the
   root only, as approved, such a module has no file: every module reference of a
   project not at the root would become an outside reference, where the rule this
   design replaces found the file. That is the anti-goal "a right answer lost". An
   absolute name is now looked for from the importing file's base directory first: the
   nearest directory that is not a package, which is the directory that must be on
   Python's path for the file's own package to have its name. It is the convention of
   Python's type checkers and test runners for finding a file's module name. The
   rule this design replaces looked in every directory from the importing file's up,
   packages included, which is what gave an uninstalled package the file of a sibling
   module. The oracle looks in the same two places.
4. **A package's own import is followed** (18 November, from the whole-branch review).
   MEASURED with the real indexer: item 1's reading (the name as a path from the
   package's directory) fits only a package that imports the module as `from .x import
   y`. A package that writes `from one import utils` (its own full name), `from q
   import kit`, or `from ..util import helper_mod` gives a name that is no path from
   its directory, and at a level the index's definition is not asked: the module had
   no file, where the rule this design replaces found it. Rule 1's third case and rule
   3 now follow the package's own import statement, which is what "the statement
   decides" means one step on; item 1's path is kept for a package that binds the name
   without an import statement.
5. **Rule 3's last name is not taken across packages** (from the whole-branch review).
   MEASURED: with `pkg/__init__.py` holding `from email import utils` and a
   `pkg/utils.py` beside it, `pkg.utils` carries the standard library's `email.utils`,
   and its last name found `pkg/utils.py`: the kind of answer this design exists to
   remove. The last name is now taken only where the rest of the name is where the
   package is.
6. **An alias of a dotted import, re-exported** (from the fix wave's own run). MEASURED:
   with `import proj.kit.tool as other2` in `proj/reexp.py` and `from .reexp import
   other2` elsewhere, the index writes at `other2` the symbol of `proj/reexp.py`
   itself, not of the module the alias names. Following the package's import then
   reached the dotted case with a name that says nothing about it, and gave
   `proj/reexp.py`, as the engine before this design did; Python's `other2` is
   `proj/kit/tool.py`. An alias names the whole dotted path, so that is what it is
   given.

