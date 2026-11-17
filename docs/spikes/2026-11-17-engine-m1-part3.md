# Spike findings: engine M1 part 3 (2026-11-17)

Three risks from section 12 of `docs/design/2026-11-17-engine-m1-part3-dependency-half.md`,
and some small facts about the index, measured before the dependency half is built.
Scripts and re-run steps: `spikes/2026-11-part3-resolution/README.md`.

**Result: all three pass.** The engine can isolate the indexer with one environment
variable and a directory it makes itself. Under that recipe, no interpreter, config
file or `bin/` directory planted in the tree was run. Columns are UTF-16 code units,
which the index does not state. A four-step rule that needs only positions and paths
("The rule for the engine", section 4) gives every module reference outside an import
statement a file. Checked against Python's own import rules, the file is the right one
for all of them on httpx and for 1,597 of 1,602 on the Django project. In some of those
cases (15 on httpx 0.28.1, 23 on the Django project) the real target is a variable in
that file, not the module.

Host: macOS arm64, node 22.15.1, `scip-python` 0.6.8 (the copy under
`spikes/2026-11-engine-m1/node`), httpx exported at `0.23.0`, `0.25.0` and `0.28.1` as in
the first spike (`target/spike/run-<tag>/iso`). The baseline is the first spike's index
of each tag (`target/spike/run-<tag>/iso.json`, empty `uv venv` first on `PATH`,
`VIRTUAL_ENV` set, `--environment` pointing at a file holding `[]`). Re-running that recipe
today reproduces it byte for byte on all three tags.

## 1. Isolation the engine can make itself

### Method

`spikes/2026-11-part3-resolution/isolate.sh CANDIDATE` runs the indexer in
`target/spike/run-<tag>/iso` with the candidate's child environment, always with
`index --quiet --project-name httpx --project-version <tag> --environment <file holding []>
--output <file>`, and compares the result with the baseline by
`spikes/2026-11-engine-m1/scip_compare.py` (in-repository references keyed by path, range
and symbol without its version; candidate first, so "recall" is the share of the
baseline's references the candidate has and "extra" is what only the candidate has).
Every candidate's child is started with `env -i`, so it has only the variables listed;
the baseline's is not (it is the first spike's recipe).
`fulldiff.sh` compares two indexes on every field (protobuf text format via `scipdump/`).

| Candidate | Child environment | Program run |
|---|---|---|
| baseline | user's full environment, `PATH=<empty uv venv>/bin:$PATH`, `VIRTUAL_ENV` | `scip-python` |
| (a) | `PATH=<dir of node>:<dir of scip-python>` only | `scip-python` |
| (b) | `PATH=<hand-made env>/bin:<dir of node>:<dir of scip-python>`, `VIRTUAL_ENV=<hand-made env>`; the env is `pyvenv.cfg` plus an empty `bin/` | `scip-python` |
| (c) | (a) plus the directory of the user's real `python3` (pyenv 3.13.3, whose site-packages hold httpx's dependencies) | `scip-python` |
| (d) | `PATH=<an empty directory>` only | `node <realpath of scip-python>` |
| (e) | no variable at all | `node <realpath of scip-python>` |
| (f) | `PATH=<a directory holding only a symlink node -> the node binary>` only | `scip-python` |

(a) to (c) are the brief's candidates in its order. (d) to (f) were added after (a)
passed, because (a)'s `PATH` holds whatever else lives beside `node` (see below).

### Numbers

| Tag | Baseline refs | (a) recall / extra | (b) | (c) | (d) | (e) | (f) |
|---|---|---|---|---|---|---|---|
| 0.23.0 | 10,267 | 1.0000 / 0 | 1.0000 / 0 | 1.0000 / **5** | 1.0000 / 0 | 1.0000 / 0 | 1.0000 / 0 |
| 0.25.0 | 10,905 | 1.0000 / 0 | 1.0000 / 0 | **0.9994 / 5** | 1.0000 / 0 | 1.0000 / 0 | 1.0000 / 0 |
| 0.28.1 | 10,961 | 1.0000 / 0 | 1.0000 / 0 | **0.9995 / 5** | 1.0000 / 0 | 1.0000 / 0 | 1.0000 / 0 |

(c) fails: 10,272 / 10,904 / 10,960 references against 10,267 / 10,905 / 10,961; it
misses 0 / 6 / 6 of the baseline's (in `tests.conftest` and `httpx._urls`) and has 5 extra
on each tag; its full index has about 600 more occurrences, because the interpreter's
site-packages expose installed packages.

Wall time, seconds (one run each, the 0.23.0 rows of baseline and (d) re-run twice
more: 5.90, 5.84 and 8.93, 8.95):

| Tag | baseline | (a) | (b) | (c) | (d) | (e) | (f) |
|---|---|---|---|---|---|---|---|
| 0.23.0 | 6.54 | 12.19 | 9.72 | 7.08 | 9.75 | 6.30 | 8.97 |
| 0.25.0 | 6.30 | 9.55 | 9.60 | 7.13 | 9.51 | 6.00 | 8.85 |
| 0.28.1 | 5.19 | 5.45 | 5.31 | 6.05 | 5.22 | 5.12 | 4.85 |

Runs with no interpreter reachable ((a), (b), (d), (f)) are about 3 seconds slower on
0.23.0 and 0.25.0 and no slower on 0.28.1. The cause was not looked into.

**What differs besides the references.** (a), (b), (d) and (f) give byte-identical
indexes to one another on every tag. Against the baseline, the full field-by-field diff
has only hover text: on 0.28.1, 18 `documentation` entries lose their docstring paragraph
(17 standard-library module symbols in `external_symbols`, and the `local` for
`import json as jsonlib`); 18 on 0.23.0, 17 on 0.25.0. No occurrence, range, symbol, role
or relationship differs. The docstrings come from the interpreter's standard-library
sources, which these candidates cannot see. The engine does not read `documentation`.
Standard-library symbols read `python-stdlib 3.11` in all runs.

### How the indexer finds node and Python

- The npm-installed `scip-python` is a symlink to `@sourcegraph/scip-python/index.js`,
  whose first line is `#!/usr/bin/env node`. `/usr/bin/env` looks `node` up on the
  **child's** `PATH`. So either `node` is on the child's `PATH` ((a), (f)), or the engine
  runs `node` itself on the script ((d), (e)).
- Pyright inside it runs `python3`, then `python`, from the child's `PATH` to read
  `sys.path` and the version. If neither is found it goes on with its bundled typeshed.
  With `--environment` it does not run `pip`. It does not read `VIRTUAL_ENV` (the string
  is not in its code), which is why (b) equals (a): the hand-made environment is inert.
  It runs `git rev-parse HEAD` only when `--project-version` is missing.
- An interpreter on the child's `PATH` changes the answer when it can see packages ((c)
  fails). The baseline's venv interpreter could see none, so it matched.
- `PATH` unset ((e)): the exec search falls back to the system's default path and finds
  `/usr/bin/python3` (3.9.6 here). The references still matched, but the run depends on
  a system interpreter the engine does not control.
- `PATH` set to the empty string: the exec search treats the empty entry as the current
  directory, which is the exported tree. A tree holding an executable `python3` had it
  **run twice** during indexing (tested in `target/spike/part3/facts/planted`). With
  (a), (d), (e) and (f) the planted file was not run.
- (a)'s `PATH` includes the whole directory `node` is in. With node from Homebrew that
  is `/opt/homebrew/bin`, which holds `python3` on this machine, so (a) would become (c).

### What the tree can make the indexer run

The tree is untrusted, and the indexer reads configuration from it. `planted.sh` makes
one small tree per case. Each tree holds a Python file and one or more planted
executables that append a line to a marker file when run. Each tree is indexed under
(f) without `--quiet`, so the log shows which configuration file was read. Planted
interpreters in a `pv/` or `.venv/` directory come with a `pyvenv.cfg` and, unless the
case says otherwise, a `lib/python3.13/site-packages/`.

| Case | Planted | Config read (log) | Marker under (f) |
|---|---|---|---|
| `pyrightconfig.json` `{"pythonPath": "planted/py"}` | `planted/py` | yes | not run |
| the same, absolute path | `planted/py` | yes | not run |
| `pyrightconfig.json` `{"venvPath": ".", "venv": "pv"}` | `pv/bin/python`, `python3` | yes | not run |
| the same, `pv/` without `site-packages` | `pv/bin/python`, `python3` | yes | not run |
| `scip-pyrightconfig.json` with `pythonPath`; with `venvPath` + `venv` | as above | yes | not run, not run |
| `pyproject.toml` `[tool.pyright]` `pythonPath`; `venvPath` + `venv` | as above | yes | not run, not run |
| `pyproject.toml` `[tool.scip]` `pythonPath`; `venvPath` + `venv` | as above | yes | not run, not run |
| `python3` and `python` at the tree's root (the earlier test, now under (f)) | both | none | not run |
| `bin/python3`, `bin/python` | both | none | not run |
| `.venv/bin/python{,3}`; the same without `site-packages`; `venv/bin/python{,3}` | both | none | not run |
| all of the above at once, one `pyrightconfig.json` naming `pythonPath`, `venvPath`, `venv` | all | yes | not run |
| control: root `python3` with `PATH=""` (node run directly) | both | none | **run 2 times** |
| control: `bin/python3` with `PATH=<tree>/bin:<node dir>` | both | none | **run 2 times** |
| control: `venvPath` without `site-packages`, `PATH=<tree>/pv/bin:<node dir>` | `pv/bin/python3` | yes | **run 3 times** |

Under (f), no case ran anything planted. The controls show that the marker does record
a run, and that pyright's interpreter calls are the `-c` scripts that read `sys.path`
and the version. The reason, from the code: scip-python sets `pythonPath` only from its
own command-line options (it passes none), never from a configuration file. A `venvPath`
whose `site-packages` is missing makes pyright fall back to an interpreter, but it looks
the interpreter up as `python3`/`python` on the child's `PATH`, which under (f) holds
only `node`. The configuration files can change what is indexed and resolved (for
example, a `venvPath` into the tree adds the tree's own `site-packages` to the search
paths). That depends only on the tree, so the result is still a function of the commit.

### The recipe

**First candidate in the brief's order that passes: (a).** Exactly: working directory
the exported tree's root; environment exactly `PATH=<directory of node>:<directory of
scip-python>` and nothing else; arguments `index --quiet --project-name <name>
--project-version <version> --environment <file holding []> --output <absolute path>`.

**The recipe for the engine: (f)**, which gives byte-identical indexes to (a) without
(a)'s exposure to what sits beside `node`:

1. Find the indexer (section 8.2: `MONTJOIE_SCIP_PYTHON`, else `scip-python` on the
   user's `PATH`) and find `node` (on the user's `PATH`; the data file can name a
   variable for it as for the indexer). Either missing: the dependency half is
   unavailable.
2. Create, under the store's directory, a directory holding exactly one entry: a
   symbolic link named `node` to the absolute path of the node binary. Create a file
   holding `[]`.
3. Spawn the indexer by its absolute path, working directory the exported tree's root,
   with an **empty environment plus exactly one variable**: `PATH=<the directory of
   step 2>`. No `HOME`, `VIRTUAL_ENV`, `PYTHONPATH`, `PYTHONHOME`, `NODE_OPTIONS` or
   anything inherited.
4. Arguments: `index --quiet --project-name <name> --project-version <version>
   --environment <the file of step 2> --output <absolute path outside the tree>`.

The child's `PATH` must not contain any directory with `python` or `python3`, must not
be unset, and must not be empty or contain an empty entry. `node` must be reachable on
it (for the indexer's `#!` line), and nothing else need be.

Equivalent and also measured, (d): run `<node> <realpath of the indexer>` with
`PATH=<an empty directory>`; byte-identical to (f). It needs the indexer to be a node
script, which (f) does not assume.

Two isolated runs of the same tree at the same path are byte-identical ((a), (d) and
(f) were three separate runs per tag and gave the same bytes).

## 2. Two paths

httpx `0.28.1` exported twice, at `target/spike/part3/paths/p1/t` and
`target/spike/part3/paths/second/much/deeper/tree`, and indexed with (d)
(`index.sh`; (d) and (f) give the same bytes). The
full field-by-field dumps differ in one line only, `metadata.project_root`. With that
line set aside they are identical (same SHA-1 of the dump), and identical to the (a)
run of the same tag at `run-0.28.1/iso`: 60 documents, the same relative paths, 25,701
occurrences with the same ranges, symbols and roles, and the same symbol information.
No other field holds the absolute path.

## 3. The column unit

Steps 3 and 5 index small trees with `index.sh`, which is candidate (d).

`target/spike/part3/cols/tree/cols.py`, line 5 (0-based line 4): `é = f("😀"); g()`.

| Name | Bytes (UTF-8) | Code points | UTF-16 units | Index says |
|---|---|---|---|---|
| `é` | 0 | 0 | 0 | 0 to 1 |
| `f` | 5 | 4 | 4 | 4 to 5 |
| `g` | 16 | 12 | 13 | **13 to 14** |

**Columns are UTF-16 code units.** The index does not say so: no document sets
`position_encoding` (all read `UnspecifiedPositionEncoding`, 0, in this index and in all
60 documents of httpx 0.28.1). `metadata.text_document_encoding` is `UTF8`; that is the
encoding of the text, not of the columns. The unit has to be fixed per indexer in the
data file (`utf-16` for `scip-python`).

## 4. Module references

`spikes/2026-11-part3-resolution/modrefs.py` takes every occurrence whose symbol ends in
`/__init__:` in the project's own package (not `python-stdlib`), puts it in a definition,
an import statement (by the statement's full line span from Python's `ast`) or
elsewhere, and matches it to a file by this syntax-aware rule (`match` in the script),
in order. "The file of a path `P`" means the first of `P.py`, `P.pyi`, `P/__init__.py`,
`P/__init__.pyi` that is a document of the index. "The name" is the descriptor without
`/__init__:` and without backticks (`` `a.b`/__init__: `` gives `a.b`). Its path is the
name with dots replaced by `/`.

1. **defined**: the symbol has a definition occurrence (always at line 0, column 0 of a
   file, checked for all): that file.
2. **relative**: the occurrence lies in the line span of a `from ... import` statement
   whose level (number of leading dots) is above 0. Let `B` be the referring file's
   directory, gone up (level − 1) times. The match is the file of `B/<the name's path>`.
   Failing that, if the statement names a module (`from .pkg import sub`: `pkg`), it is
   the file of `B/<that module, dots as />/<the name's path>`. This applies to every
   occurrence in the statement, the module part and the imported names alike.
3. **same file**: the occurrence is not in an import statement, and the same symbol had
   an occurrence in an import statement of the same file that step 2 matched: that
   file. (The script handles a file's import occurrences before its other ones.)
4. **suffix**: among the modules defined in the index (by their definition occurrence),
   exactly one has a name that equals this name or ends with `.` + this name: that
   module's file. Several: ambiguous.

Otherwise it is unmatched.

### Numbers, httpx 0.28.1

1,319 module-symbol occurrences in the project's package: 60 definitions, 134 in import
statements, **1,125 elsewhere**. (Standard-library module symbols, not counted: 167 in
imports, 549 elsewhere.)

| Where | defined | relative | same file | suffix | unmatched |
|---|---|---|---|---|---|
| elsewhere (1,125) | 1,109 | — | 0 | 15 | **1** |
| import statements (134) | 36 | 89 | — | 1 | 8 |

Every occurrence elsewhere is one identifier: 1,109 are `httpx` (`httpx.get(...)` in
tests, 2 outside tests), 15 are `__version__` in `httpx.__version__`, 1 is `decoder` in
`json.decoder.JSONDecodeError`. **The one unmatched is not a repository module**: the
index gives the standard library's `json.decoder` the symbol `decoder/__init__:` in the
project's package, with no definition. The 8 unmatched in imports are not repository
modules either: `_typeshed` (1) and `_typeshed.wsgi` (2), imported under
`TYPE_CHECKING`, and the uninstalled `cryptography` (2), `uvicorn` (2) and `click` (1).

Of the 134 import occurrences, 98 cover a dotted or relative name (`.._models`,
`httpx._utils`, `_transports.base`), not one identifier; outside imports all 1,125 are
one identifier. Imports add no edge (8.4), so this matters only to the count of
occurrences that "match no leaf exactly" (8.3): those 98 will land there.

Other tags: 0.23.0, elsewhere 886 = 870 defined + 16 suffix, 0 unmatched, imports 6
unmatched (all third-party); 0.25.0, elsewhere 1,055 = 1,040 defined + 15 suffix, 0
unmatched, imports 8 unmatched (all third-party or `_typeshed`).

The 582-file Django project (its baseline index, counts only): elsewhere 1,602 = 1,021
defined + 580 same file + **1 unmatched** (a third-party class given a module symbol);
imports 1,414 defined, 1,214 relative, 3 suffix, 977 unmatched. All 978 unmatched name
no module of the project: 970 have a first component that is no name in the tree, 8 a
third-party package whose name equals a file name in the project. Without step 3 the
suffix step left 181 occurrences elsewhere ambiguous there; step 3 is why it exists.

### Checked against Python's own import rules

For every reference that the rule matched, `modrefs.py --check` resolves the name a
second time, independently, by Python's import rules. The tree root is the only import
root. In an import statement, the module part resolves by package structure: absolute,
or relative by level. An imported name resolves to the submodule if that is a file,
else to the name in the from-module. Outside imports, the name (or the first name of an
`a.b.c` chain) resolves through the import statement of the same file that binds it.
Then each attribute resolves through what the module binds at its top level (imports,
assignments, `def`, `class`; the last binding wins), else to a submodule file. It
reports the file and whether the target is a module or a name in that file.

| Project | Where | Step | Matched | Same file as Python | Of those, Python's target is a name, not the module |
|---|---|---|---|---|---|
| httpx 0.28.1 | outside imports | defined | 1,109 | 1,109 | 0 |
| | | suffix | 15 | 15 | **15** (`httpx.__version__`, a string) |
| | imports | defined | 36 | 36 | 0 |
| | | relative | 89 | 89 | 1 |
| | | suffix | 1 | 0 (Python finds no file) | — |
| httpx 0.25.0 | outside imports | defined / suffix | 1,040 / 15 | 1,040 / 15 | 5 / 15 |
| | imports | defined / relative / suffix | 37 / 92 / 1 | 37 / 92 / 0 | 1 / 1 / — |
| httpx 0.23.0 | outside imports | defined / suffix | 870 / 16 | 870 / 16 | 10 / 15 |
| | imports | defined / relative | 49 / 89 | 49 / 89 | 3 / 1 |
| Django project | outside imports | defined | 1,021 | 1,021 | 0 |
| | | same file | 580 | **575** | 23 |
| | imports | defined / relative | 1,414 / 1,214 | 1,414 / 1,214 | 0 / 0 |
| | | suffix | 3 | **0** | — |

So: **step 1 is right every time** (on 0.23.0 and 0.25.0, the 10 and 5 "names" are
`brotli`, see the quirks). **Step 2 is right in all 1,484 cases.** **Step 3 is right in
575 of 580**. In 23 of those 575 the name is a variable imported from the other module,
not the module. The 5 wrong ones are names assigned in a module after `from .x import *`:
the index gives the assignment `x`'s module symbol, and Python sees a new binding, not a
reference. **Step 4 finds the module once on these projects**:
`httpx._exceptions` in `vars(httpx._exceptions)`, on 0.23.0. Outside imports, its other
matches (15 per tag) are `httpx.__version__`. The file is right, but the target is the
string variable, not the module, so by construction the edge goes to the wrong
definition. In imports its 5 matches are wrong or unprovable. httpx's `from conftest import ...` relies on pytest's
path handling, which Python's rules here do not model. On the Django project, 3 times a
third-party package (not installed) was matched to a project file of the same name.
Imports add no edges, so those 4 do not reach the graph, but they show the risk of
matching by name.

The httpx disagreements in full: `tests/test_exceptions.py` line 10 (0.28.1; line 8 on
0.25.0), `from conftest import TestServer`, matched by suffix to `tests/conftest.py`;
Python, from the root, finds no file.

### The rule for the engine

The engine's `positions` code has the index and the file paths, and no syntax tree: it
cannot tell that an occurrence lies in a relative import or count its dots. Identifiers
in import statements never become edges (8.4), so only references outside imports
matter. For those, this **position-only rule** was measured:

For an occurrence whose symbol's descriptor ends in `/__init__:` (a module's symbol):

1. If the symbol has a definition occurrence in the index, the file holding it.
2. Otherwise, take the name (the descriptor without `/__init__:` and without backticks)
   with its dots replaced by `/`. Look for `<name>.py`, `<name>.pyi`,
   `<name>/__init__.py`, `<name>/__init__.pyi`, in that order, among the index's
   documents. Start in the referring file's directory, then go up one directory at a
   time up to and including the tree's root. The first one found is the file.
3. Otherwise, if exactly one module defined in the index (by its definition occurrence)
   has a name that equals this name or ends with `.` + this name, that module's file.
4. Otherwise unmatched: the name is an outside reference.

| Outside imports | Total | Matched (1 / 2 / 3) | Unmatched | Same file as the syntax-aware rule | Same file as Python's rules |
|---|---|---|---|---|---|
| httpx 0.28.1 | 1,125 | 1,124 (1,109 / 0 / 15) | 1 | 1,125 of 1,125 | 1,125 of 1,125 |
| httpx 0.25.0 | 1,055 | 1,055 (1,040 / 0 / 15) | 0 | all | all |
| httpx 0.23.0 | 886 | 886 (870 / 0 / 16) | 0 | all | all |
| Django project | 1,602 | 1,601 (1,021 / 580 / 0) | 1 | 1,602 of 1,602 | **1,597 of 1,602** |

(The unmatched agree too: the syntax-aware rule leaves them unmatched, and Python's rules
find no project file.) The position-only rule never disagrees with the syntax-aware rule
outside imports. On httpx it never disagrees with Python's rules, so no httpx
disagreement is listed. On the Django project the 5 disagreements are all of one kind:
the `import *` re-assignments above, where both rules give the star-imported module's
file and Python sees no reference. Step 2 does all the work of the syntax-aware rule's
steps 2 and 3 there. No better position-only rule is evident from these disagreements:
the remaining errors come from symbols the indexer gives wrongly (a variable or a new
binding labelled as a module), and positions alone cannot tell them apart. Known risk,
not seen outside imports here: steps 2 and 3 match by name, so a third-party module that
shares its name with a project file, and is not installed, is matched to that file.

### Every form of symbol string for one module

No module of httpx shows all four forms at once; two together do:

| Form | `httpx/_utils.py` | `httpx/__version__.py` |
|---|---|---|
| definition | `` `httpx._utils`/__init__: `` | `` `httpx.__version__`/__init__: `` |
| absolute import (`from httpx._utils import ...`, tests) | `` `httpx._utils`/__init__: `` | none in 0.28.1 |
| relative import (`from ._utils import ...`) | `_utils/__init__:` | `__version__/__init__:` |
| attribute use | `` `httpx._utils`/__init__: `` (`_utils.get_logger`, 0.23.0, after `from httpx import _utils`) | `__version__/__init__:` (`httpx.__version__`) |

A package's own `__init__.py` is one string everywhere: `httpx/__init__:` for the
definition, `import httpx` and `httpx.X`. A relative import of a submodule path writes
the path relative to the importing package: `` `_transports.base`/__init__: `` in
`httpx/__init__.py`. An attribute use carries whichever form bound the name (the
relative `_exceptions/__init__:` in `vars(httpx._exceptions)`, 0.23.0).

### Indexer quirks the rule passes through

- `httpx.__version__` and the name `__version__` in `from .__version__ import
  __version__` are the string variable, but get the submodule's symbol. The rule sends
  them to `httpx/__version__.py`'s module, not to the variable.
- In 0.23.0 and 0.25.0, `brotli` (a module-level variable of `httpx._compat`, bound by a
  guarded import of an uninstalled package) gets the symbol
  `` `httpx._compat`/__init__: `` at its uses (10 and 5 occurrences); rule 1 sends them
  to `httpx/_compat.py`'s module.
- A standard-library submodule reached by attribute (`json.decoder`) gets a symbol in
  the project's package with no definition, so 8.3 would read it as an outside reference
  named `decoder`.
- On the Django project, names imported from another project module (module-level
  variables, `from .x import NAME`) get `x`'s module symbol at their uses (23). The file
  is right; the target is the variable.
- On the Django project, a module-level name assigned after `from .x import *` gets `x`'s
  module symbol at the assignment (5). Python sees a new binding there, not a reference.

## 5. Small facts

- **`scip-python --version`** prints `0.6.8` and a newline on stdout and exits 0
  (`scip-python index --version` the same). The index's `tool_info` reads `scip-python`,
  `0.6.8`.
- **Empty tree** (an empty directory, and a directory holding only `README.md`): exit 0,
  nothing printed with `--quiet`, an index is written (119 and 120 bytes) with metadata
  and no documents.
- **Syntax error** (`bad.py`: `def broken(:` then `x = ok(`, beside a valid `good.py`):
  exit 0, nothing printed, an index is written. Both files are documents; `bad.py` has
  its module and `broken()` definitions and nothing for the `x = ok(` line. A parse
  error is not a failure of the run.
- **Multi-line occurrences**: none. Every occurrence range has three elements (one line)
  in the three httpx indexes (24,979, 26,298 and 25,701 occurrences) and the Django
  index (185,746), and in a test file with a triple-quoted string argument spanning
  lines. `enclosing_range` does span lines (four elements), but that is a different
  field. The SCIP format allows four-element ranges, so the reader should accept them.
- **Keyword argument at a call site**: `f(1, b=2, c=3)` gives `b` the parameter's
  symbol `kw/f().(b)` with role 8 (read), not a definition; `K(z=5)` gives `z` the
  symbol `kw/K#__init__().(z)`. So by 8.3's table a keyword name refers to a parameter:
  no edge, and not unresolved.

## 6. Added at the freeze: the indexer searches upward for its configuration

### Method

Recipe (f) of section 1, scip-python 0.6.8, httpx 0.28.1 with only its `*.py` files
exported. The same export was indexed in four places: inside httpx's own `.git` (where
the store's default place, `.git/montjoie/`, puts it), under another repository's
`target/` (where every test's store is), outside any repository, and in the `.git` of
an empty repository. In each index the references after a dot in the tests (`httpx.X`)
were counted that point into the index, at a symbol the index defines.

### Numbers

- Inside httpx's own `.git`: 54. Under another repository's `target/`, outside any
  repository and in the `.git` of an empty repository: 2,668 each.
- The cause: the indexer looks for its configuration in the directory it runs in and
  then in every directory above it. From inside `.git` it found the working tree's
  `pyproject.toml`, took the working tree as its root, and resolved `import httpx` in the
  tests to the working tree's files, not to the exported commit's.
- `montjoie diff 0.27.0 0.28.1` on httpx: 206 definitions changed through a dependency
  from the default store, 616 from a store given with `--store`.
- The fix: a configuration file at the root of the export ends the search. Holding
  `{"pythonPlatform": "All"}`, the index made inside httpx's own `.git` equals the index
  made outside any repository with no configuration, document for document and
  occurrence for occurrence (60 documents).
- The platform: a function that calls `g()` in each branch of `if sys.platform ==
  "linux": ... elif sys.platform == "win32": ... else: ...` has 3 references without a
  configuration file, 1 with a file holding `{}` (the indexer then assumes the platform it
  runs on) and 3 with `{"pythonPlatform": "All"}`.

- The name: the indexer looks for `scip-pyrightconfig.json` before `pyrightconfig.json`.
  With the engine's file named `pyrightconfig.json`, an export holding a directory named
  `scip-pyrightconfig.json` (a tree can hold one, with a source file in it) made the
  indexer log "Total Project Files 0" and write an empty index (110 bytes) with exit
  status 0: the engine's configuration was defeated in silence. With the engine's file
  named `scip-pyrightconfig.json` (export inside httpx's own `.git`): 2,668 references
  after a dot in the tests point into the index (712 of them by another name, as
  everywhere else); the index equals the one made outside any repository with no
  configuration, document for document and occurrence for occurrence (60 documents); the
  three-branch `sys.platform` function has its 3 references; and with a directory named
  `pyrightconfig.json` holding a source file beside it, both files are indexed and the 3
  references are still there.

So the engine writes `scip-pyrightconfig.json` holding `{"pythonPlatform": "All"}` at
the root of every export, from the language's data file (design 8.2). A tree that holds
a directory of that name cannot be exported, and its dependency half is unavailable.
