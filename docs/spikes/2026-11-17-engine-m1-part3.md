# Spike findings: engine M1 part 3 (2026-11-17)

Three risks from section 12 of `docs/design/2026-11-17-engine-m1-part3-dependency-half.md`,
and some small facts about the index, measured before the dependency half is built.
Scripts and re-run steps: `spikes/2026-11-part3-resolution/README.md`.

**Result: all three pass.** The engine can isolate the indexer with one environment
variable and a directory it makes itself; columns are UTF-16 code units, which the
index does not state; every reference to a repository module outside an import
statement is matched to its file by a four-step rule.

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
Every child is started with `env -i`, so it has only the variables listed.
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
elsewhere, and matches it to a file by this rule, in order:

1. **defined**: the symbol has a definition occurrence (always at line 0, column 0 of a
   file, checked for all): that file.
2. **relative**: the occurrence is in a relative import (`from .x import y`, level = the
   number of dots): from the referring file's directory go up (level − 1) directories,
   and take the descriptor's dotted name as a path from there (`x.py`, `x.pyi`,
   `x/__init__.py`), else `<from-module>/<name>` from there.
3. **same file**: the same symbol occurs in an import statement of the same file that
   step 2 matched: that file.
4. **suffix**: exactly one module defined in the index has a dotted name that equals the
   descriptor's name or ends with `.` plus it: that module's file.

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
