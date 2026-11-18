# The dependency half: names a module re-exports

Date: 17 November 2026. Status: **approved by the owner on 17 November 2026**. The plan is
`docs/plans/2026-11-17-star-reexports.md`.

This is a change to the dependency half described in
`docs/design/2026-11-17-engine-m1-part3-dependency-half.md` (the part 3 design).
Section numbers without a file name refer to that document.

## 1. Intent

Part 3 met its bar on httpx exactly, and every miss was one thing: the indexer points a
name that a package re-exports through `from ._x import *` at the wrong definition. The
engine refuses to trust such a reference (8.3), so the name is unresolved. On httpx
that is 712 names in the tests; it is why 125 definitions of the release diff are
listed with no cause; and three of the facts counted as found were found by
coincidence.

The engine can resolve these names itself. It knows every module's definitions, and it
knows each module's import statements. This change makes it look the name up in the
module, where the index's answer is not usable.

## 2. What was found

A package built for the purpose (`spikes/2026-11-star-reexports/`), indexed with
`scip-python` 0.6.8 under the engine's recipe. `pkg/__init__.py` star-imports `_a`
(`alpha`, `beta`, `Gamma`), `_b` (`delta`, `epsilon`) and a sub-package that
star-imports `deep` (`zeta`, `eta`), and imports `explicit` from `_c` by name.
MEASURED:

| How the name is written | What the index says the name is | Right |
|---|---|---|
| `pkg.alpha`, `pkg.delta`, `pkg.zeta` (the first definition of its module) | itself | yes, by coincidence |
| `pkg.beta`, `pkg.Gamma` | `pkg._a`'s `alpha` | no |
| `pkg.epsilon` | `pkg._b`'s `delta` | no |
| `pkg.eta` (through the sub-package) | `pkg.sub.deep`'s `zeta` | no |
| `pkg.explicit` (imported by name in `pkg`) | `explicit` | yes |
| `from pkg import beta, Gamma, epsilon, eta`, in the import and at every use | each itself | yes |
| `beta()` after `from pkg import *` | the module `pkg` | no |
| `beta()` after `from pkg._a import *` | the module `pkg._a` | no |
| `beta()` and `epsilon()` after `from pkg._a import *` and `from pkg._b import *` | the module `pkg._a`, the module `pkg._b` | no |
| `g = pkg.Gamma()` then `g.run()` | `Gamma.run` | yes |
| the `pkg` in `pkg.beta` | the module `pkg` | yes |
| `shown()` after `from ._c import explicit as shown` | `explicit` | yes |

So the indexer's types are right (it knows `g` is a `Gamma`); what is wrong is the
symbol it writes at a name reached through a star import: the first definition of some
module for an attribute of the package, and the module itself for a bare name. On httpx
the "some module" is not always the right one: `httpx.MockTransport` is given the first
definition of `asgi.py`, the first module that `_transports/__init__.py` star-imports,
not of `mock.py`. What can be relied on is the name in front of the dot: the module.

Two more facts about what the index writes inside import statements, which the lookup
reads. For `from ._c import explicit as shown` there is one occurrence, covering the
whole clause `explicit as shown`, and none on `shown` alone. And for a name both
imported and defined as a fallback (`try: from pkg._c import explicit` /
`except ImportError: def explicit(): ...`), the index gives the fallback's own name the
imported definition's symbol, and resolves every use to the imported one.

One miss of part 3's measurement is something else and is not addressed here:
`more_cookies.set(...)`, a method named like a builtin, is given the builtin's symbol.

## 3. Goals

1. A name that follows a module, and that the index does not resolve to a definition
   the engine can trust, is resolved by looking it up in that module (section 6).
2. A bare name that the index says is a module, and that the module exports as a
   definition, is that definition.
3. Every name resolved this way is counted and shown as resolved by the engine, apart
   from what the indexer resolved.
4. Nothing the index resolves to a definition that the engine trusts today changes.
   The one answer of the index that does change is "this bare name is a module", in the
   case of goal 2.

## 4. Non-goals

- `__all__`. The lookup takes every definition of a star-imported module as exported.
  Python would not export a name `__all__` leaves out; code that uses such a name
  through the package does not run. (Corrected in review, section 13 item 5: it can
  also cost a wrong definition in code that runs.)
- Names bound at run time: a module's `__getattr__`, `globals()`, an import inside a
  function that a caller relies on.
- Methods on a value whose type the indexer got wrong, and the builtin-named method
  above.
- Replacing the indexer's answer where the engine trusts it.
- Lineage, the matcher, any existing hash, the `meaning` rules: untouched. Only which
  definitions a name refers to changes, in the cases of section 6.

## 5. Anti-goals

- **A module rewritten into a definition.** `import a` followed by `a.f()` must keep
  `a` as the module even if `a.py` defines something named `a`.
- **A wrong edge where there was none.** An edge made by the lookup that a reader of
  the source would call wrong is worse than the unresolved name it replaced. The
  measurement's second bar is on exactly these edges.
- **Silence about who resolved it.** The count of names the engine resolved itself is
  shown wherever the dependency half is shown.

## 6. The design

### 6.1 What a module exports

`exports(M, T)`: the definitions that the name `T` means in module `M`, found from
`M`'s own top-level code, the last binding first:

1. Walk the things that bind names at the top level of `M` (its shell, 5.2 of the main
   design), from the last in source order to the first:
   - a definition of `M`'s file that is a direct member of the module and whose own
     name, without ordinal, is `T`: the answer is every such definition of the file (a
     name defined twice is all of them, as in 8.3);
   - an import statement that is not a star import (a `binds` node with no `star`
     node in it) holding a name written `T`: the walk ends here. The answer is what the
     index says at that name, or at the alias clause that holds it, if those are
     definitions the engine trusts by 8.3's rule (same name, an alias, or a module);
     otherwise the answer is empty. The walk never goes past a statement that binds
     the name to look for an earlier binding;
   - a star import (a `binds` node holding a `star` node) whose module, `N`, the index
     names inside the statement, or, where the index names no module there, the module
     the statement spells (section 13 item 1): if `exports(N, T)` is not empty, that is
     the answer.
2. The first that answers wins. If none does, the answer is empty.

A module being looked up is not looked up again inside its own lookup (a cycle of star
imports ends). The bindings are those of the module's top level: the import statements
of its shell, which includes what is inside a top-level `try` or `if`, and the
definitions that are direct members of the module. (Corrected in review, section 13
item 2: a definition inside a top-level `if` or `try` is not extracted, so it is not
seen.) A function nested in a function is not a definition
(main design 5.1) and is not found.

The last binding wins because that is the language's rule for statements that all run.
For two bindings of which only one runs (an import in a `try` and a fallback definition
in its `except`), the lookup gives the later one, the fallback. It cannot tell the two
cases apart without knowing the statements' meaning. This is seldom reached: the index
resolves a name imported by name correctly, so the engine trusts it and does not look
it up.

`star` is language data, like `binds` and `alias`: for the indexed language the node
kind `wildcard_import`.

### 6.2 Where the lookup is used

When the graph classifies a name (8.3), in source order within a definition:

**A name that follows a module.** The name is directly preceded, across the module
separator (the data file's, `.`), by a name that refers to exactly one module `M`, and
either the index has nothing at the name, or every definition the index gave was
turned away by the name rule. If `exports(M, T)` is not empty, the name refers to those
definitions (a container brings its implied members as usual).

**A bare name said to be a module.** The index says the name is a module (and nothing
else), the name does not follow a separator, its text is not the text of a name inside
any import statement of its own file other than a star import, and its file has no
definition of that name at its top level. The name is then looked up in the star
imports of its own file, the last first: the first module `N` among them for which
`exports(N, T)` holds a definition that is not a module gives the answer, and the name
refers to those definitions and not to the module (narrowed in review, section 13
items 2 to 4). The module the index named is only
what sets this off; it is not where the engine looks, since the index's choice of
module is not always the right one (section 2). The guard is what keeps `import a` then
`a.f()` as it is: there the text `a` is bound by an import of the file.

In every other case nothing changes: a name the index resolves to a trusted definition
keeps it; a name that follows a module and that the module does not export stays
unresolved, and stays counted as turned away if it was.

### 6.3 What is counted and shown

A name resolved by the lookup is not unresolved and not turned away. It is counted in a
new count, per definition and in total, `recovered`. A bare name the lookup rewrites
was counted as resolved before (to a module), so `recovered` is not simply what leaves
`unresolved`: the measurement reports the two uses apart. The line becomes, when it is
not zero:

```
Dependencies: python by scip-python 0.6.8, isolated; 4,998 of 24,750 names not resolved; 712 resolved by the engine where the index was wrong.
```

(numbers invented), and `"recovered": n` joins `names`, `unresolved` and `distrusted` in
the JSON of `diff`, `index --deps` and `show`. `docs/json.md` gains it.

### 6.4 What this touches

- The language crate: what the graph needs to know about a file's import statements
  (for each `binds` node of the file: its byte range, whether it holds a `star` node,
  and its names), given the two lists of kinds. No existing hash moves.
- The data file: `star = ["wildcard_import"]`, required like `binds`.
- The graph (`graph.rs`): the lookup and the two uses. What the index says by position
  is unchanged, so nothing stored changes; the data file's bytes are in the cache key,
  so stores index once again.
- The counts and their display.

`meaning`, the cause walk and the diff need no change: they read the graph.

## 7. Approaches

**A. The lookup in the graph step, used only where the index's answer is not usable.
Chosen.** It touches nothing the index gets right.

**B. The engine resolves every `module.name` itself.** Broader than the defect, and it
would replace right answers by rules that ignore `__all__`.

**C. Repair the index before the engine reads it.** That layer has positions and no
definitions, so it cannot look anything up.

**D. Change or patch the indexer.** No setting affects what it writes here, 0.6.8 is
the latest version, and the engine never installs or changes a tool.

## 8. The measurement

Part 3's 60 httpx facts have been read and are in the repository, so they cannot judge
a rule built after reading their misses. This change is judged on new ones, on httpx at
the same commit, as the owner chose.

**Facts, written blind.** Before any code of section 6 exists, a writer who has seen
neither the engine, nor an index, nor part 3's facts reads httpx's source and writes 60
facts in part 3's form and under its rules (section 9 there), with these kinds:

- at least 30 of the kind `through a re-export or alias`, of which at least ten are an
  attribute of the package (`httpx.X`), at least five a name the tests import from the
  package by name, at least five a name re-exported through a sub-package
  (`httpx/_transports`), and at least five that are not classes (a function, a
  constant, an exception used in `pytest.raises`);
- at least five of each of part 3's other five kinds.

A checker then removes mechanically any fact whose `from` and `to` are both those of a
part 3 fact, telling the writer only how many to replace; the writer replaces them
without being told which. Addresses are checked as before. The file is hashed and the
hash committed before the code; the file stays out of the builders' reach until the
freeze.

**Freeze, then one measurement.**

1. **Found**: the share of the 60 facts the engine has as edges. **Bar: at least 90
   percent.** Reported beside it: how many of the found facts rest on a name the engine
   resolved itself, and what the engine frozen for part 3 finds on the same facts.
2. **Wrong**: of all edges at the commit that exist only because of the lookup (no name
   the indexer resolved gives the same edge), the 100 chosen by part 3's rule with a
   new seed are judged by a reader given the edge and the source. **Bar: at most 5
   percent wrong** among those judged right or wrong.
3. Reported, no bar: the counts for httpx and the Django project (names, unresolved,
   turned away, recovered); for the Django project the same sample of up to 100
   lookup-only edges, judged; the httpx release diff (`0.27.0`..`0.28.1`), whose group
   with no cause was 125.

Before the freeze, not after it: the engine is run once from the default store on a
working tree, since that is how part 3's last defect was found.

Nothing in the engine or its data changes because of what the measurement shows.

**MEASURED (17 November).** The engine was frozen at `d450cc4` (tag `frozen-star`),
after one run from the default store of a working tree, and measured once. There are 59
facts, not 60, and none of the kind "imported from the package by name", which httpx's
tests never write. Found: 57 of 59 (0.966), **met**; 23 of them rest on a name the
engine resolved itself, and without the lookup the same facts stand at 34 of 59
(0.576). The two misses are `httpx.__version__`, a name that is both a sub-module and a
constant imported from it, which the index says is the module. Wrong: of the 1,089
edges the lookup alone makes, the 100 sampled were all judged right, **met**; a script
then checked all 1,089 against the source and none fails. The sample is of one shape
(a test writing `httpx.Name`); httpx has no bare name resolved by the engine, and the
Django project has no name resolved by the engine at all. The release diff's group with
no cause went from 125 to 4. The whole is in
`docs/plans/2026-11-17-star-reexports-outcome.md`.

## 9. Tests

- **The lookup**, with hand-made indexes: a definition of the module; a name imported
  by name; an alias; a star import; a chain of two star imports; two star imports that
  both define the name (the later wins); a definition after a star import (the
  definition wins) and before it (the star import wins if it exports the name); a
  cycle of star imports; a name the module does not export; a name defined twice; a
  class (its implied members follow); a module exported by name (`from . import sub`).
- **The two uses**: each row of section 2's table as the index gives it, with the
  result the engine must give; a name the index resolves and the engine trusts is
  untouched; `import a` then `a.f()` where `a.py` defines `a`; a bare name said to be a
  module whose text is bound by an import of the file; a name after a module that the
  index leaves empty.
- **Counts**: `recovered`, `unresolved` and `distrusted` in the graph, the JSON and the
  human lines.
- **The real indexer**, in the corpus job: the probe package gives, for every row of
  the table, the right definition; the httpx release diff is pinned again, and its
  counts before and after are in the outcome.
- **Unchanged**: every existing test of part 3 passes untouched except those that pin
  counts or the release diff.

## 10. Calls the designer made

1. **The lookup is used only where the index's answer is not usable** (section 7).
2. **It is also used where the index has nothing at a name that follows a module**, not
   only where it pointed at another name.
3. **`__all__` is ignored** (section 4).
4. **Among bindings the last wins**, as in the language, and a name defined twice in
   the module is all of its definitions, as elsewhere in the engine.
5. **A bare name is rewritten only if no import of its file binds its text and its
   file does not define it**, and it is looked up in its file's own star imports, not
   in the module the index names (section 6.2).
8. **The walk stops at an import that binds the name** (6.1): if the index's answer
   there cannot be trusted the name stays unresolved. Going past it to an earlier
   binding would make an edge the language does not.
9. **Of two bindings of which one runs, the later is taken** (6.1).
6. **The second bar is on edges the lookup alone makes**, since the others were judged
   in part 3.
7. **The facts are on httpx again**, the owner's choice; the writer is kept from part
   3's facts and duplicates are removed without telling which.

## 11. Risks

| Risk | What happens if it bites | Answer |
|---|---|---|
| The index does not name the star-imported module inside the import statement in some form | The chain stops there and the name stays unresolved | The probe and httpx show the module is named for `from .x import *` and `from pkg.x import *`; a test with the real indexer covers both. This answer was wrong: section 13 item 1 |
| A module binds the name in a way the lookup does not see (conditional, dynamic) | The name stays unresolved, or resolves to an earlier binding | Counted; the first is today's behaviour, the second is what the wrong-edge bar measures |
| The lookup resolves a name Python would not export | An edge for code that does not run | Section 4 |
| The gain is small outside httpx | Little changes on the Django project | Reported; it has 2 names turned away today |
| A fallback definition is taken where the import is what runs | An edge to the fallback, not to the imported definition | Seldom reached (6.1); such an edge is among those the second bar judges |

## 12. Left to the builder

- The shape of what the language crate returns for a file's import statements.
- Whether `exports` is memoised per module and name.
- The exact wording of the human line, within 6.3.
- The seed of the new sample.

## 13. Corrections found in the whole-branch review

The review before the freeze ran the engine with the real indexer on packages made to
break it. Items 1 to 4 change the rules above and were built before the freeze; items 5
to 10 are limits found and left. None changes a number on httpx.

1. **The star-imported module, when the index does not name it.** MEASURED: what the
   index writes at the module name of a star import depends on the order in which the
   indexer visits files. If a file visited earlier (a root-level file, or a directory
   that sorts before the package) reaches a name through that star import, the index
   writes that name's definition at the module name, not the module: `from ._a import *`
   carries `beta`'s symbol, and `from .sub import *` carries the symbol of a definition
   in a module `sub` itself star-imports. The lookup then found no module and dropped
   the star import. Rule: if the names inside the statement refer to exactly one
   module, that is the module, as before. If they refer to no module, it is the module
   the statement spells: the statement's name leaves, which must follow one another
   across exactly the separator, joined by the separator, and given to the first half
   of the main design's module-file rule (the candidate files of that name in the
   importing file's directory, then in each directory above it; the first that is a
   file of the tree). No leaves, or no such file: no module, as before. So the lookup
   no longer depends on the indexer's visiting order.
   Replaced by `docs/design/2026-11-18-module-files.md`, 6.4, which also removes items 6 and 10.
2. **A bare name the file's own top level also writes is not rewritten.** The engine
   does not see every way a file binds a name at its top level (an assignment, `for`,
   `with`, a definition inside `if` or `try`), and the index says "module" at every
   occurrence of a star-imported name the file rebinds. A bare name is rewritten only
   if, besides the guards of 6.2, no name of the file's own top-level code (the
   module's names, those inside its definitions left out) has the same text without
   directly following the separator. This loses right answers for names a file both
   star-imports and uses at its top level; they stay as they were before this change.
3. **A bare name stops at the first star import that exports it.** Of the file's star
   imports, the last first, the first whose module exports the name at all decides: its
   definitions that are not modules are the answer; if it exports only a module, the
   name is not rewritten. Before, the search went on to an earlier star import.
4. **"Does not follow a separator"** is tested on the source: the bytes just before
   the name are not the separator.
5. **`__all__` (left).** Two star-imported modules that both define a name, of which
   the later leaves it out of `__all__`: the lookup takes the later, Python the
   earlier. A wrong definition in code that runs. A private name (`_x`) of a
   star-imported module is also found, where Python skips it. On httpx every target of
   a lookup-only edge is in the `__all__` of the module Python takes it from (checked
   statically in the review).
6. **A star import from a parent package (left).** For `from ..base import *` the index
   writes the module's last name without the levels, and the main design's module-file
   rule looks in the importing file's own directory first: a sibling `base.py` is taken
   for the parent's. The correction belongs to that rule.
7. **A name of an import statement that Python does not bind (left).** Every name leaf
   of a non-star import counts as bound (6.1), so `from .deep.config import load` binds
   `config` for the lookup and hides a `config` an earlier star import exports.
8. **A wrong module in front of the separator (left).** After `import pkg.sub` the
   index says the bare `pkg` is the module `pkg.sub`; a name looked up after it is
   looked up there.
9. **A name bound through `global` inside a function (left)** is not seen by item 2.
10. **An outside module with the name of a local file (left).** The main design's
    module-file rule gives an outside module's symbol the same-named file of the tree
    before the graph sees it, so a standard-library star import beside such a file is
    bound to the local one. The spelled module of item 1 is not taken where the index
    named a module the engine cannot use; this case never reaches that test.

The lookup's walk also marks each module it has finished within one lookup and does
not enter it again: answers are the same (a module finished without an answer has none
to give later in the same lookup), and a dense ring of star imports costs one visit a
module, not every path through the ring.

