# Engine milestone 1, part 3: the dependency half

Date: 17 November 2026. Status: **approved by the owner on 17 November 2026**. The plan is
`docs/plans/2026-11-17-engine-m1-part3-dependency-half.md`. Corrected during the build,
where a review or a run on real code showed the text was wrong or silent: section 11,
items 15 to 24. The outcome is `docs/plans/2026-11-17-engine-m1-part3-outcome.md`.

This part builds section 8 of `docs/design/2026-11-14-engine-m1-lineage-and-diff.md`
(the main design). Section numbers without a file name refer to that document. Where
this document and section 8 disagree, this one wins; the differences are listed in
section 11.

Numbers marked ESTIMATE are reasoning, to be replaced by a measurement during the build.
Statements marked ASSUMPTION are checked by the spike that opens the build (section 12).

## 1. Intent

Parts 1 and 2 tell when a definition's own text changed. They cannot tell when a
definition behaves differently because something it uses changed. Part 3 adds that:

- the **reference graph** of a commit: which definition uses which;
- a third hash, **`meaning`**: the same code using the same code, all the way down;
- in `montjoie diff`, the category **changed through a dependency**, grouped by cause.

The reference graph is also the base that part 4 (what the tests reach, section 15) and
every later client reads. Part 3 is for Python only.

## 2. What was found

Nothing of the dependency half exists yet. There is no crate for it, no `doctor`
command and no table for edges, and `diff --json` prints `"dependency_half": false`.

The spike of 14 November showed that `scip-python` 0.6.8, run with no third-party
packages visible, finds every reference inside httpx that a run with the packages
installed finds, in 5 to 7 seconds, and gives the same bytes twice.

That measured one project, a typed library. A second measurement on 17 November
(`spikes/2026-11-part3-resolution/README.md`) counted, at every call site, whether the
index has anything at the called name. MEASURED, both projects indexed in isolation:

| Call sites `x.f(...)` | Count | Unresolved | Unresolved and named like a method of the repository |
|---|---|---|---|
| httpx 0.28.1, outside tests | 898 | 16.6% | 2.0% |
| httpx 0.28.1, tests | 2,005 | 14.8% | 2.1% |
| a 582-file Django project, outside tests | 10,643 | 38.9% | 8.8% |
| the same, tests | 15,557 | 67.9% | 19.8% |

The last column is an upper bound on the edges inside the repository that the index
lost. Most of it on the Django project is the framework's own `get`, `create` and
`save`, so the true loss is lower; how much lower is not known. Plain calls `f(...)`
have something at the name in every case, in both projects. Indexing the Django project
took 22 seconds.

A missed edge is silent: a change is not reported as reaching a caller. So the output
must always say how much was not resolved.

Facts about the index that the design rests on, read from the httpx index:

- A module's symbol is defined at line 0, column 0 of its file.
- An import has no role of its own: `from ._client import Client` is two ordinary
  references. A relative import names the module by a different symbol string
  (`_client/__init__:`) than the module's own definition has (`` `httpx._client`/__init__: ``).
- A parameter is a global symbol (`request().(method)`), not a local. Locals are
  `local 1`, `local 2`.
- A name imported from a package that is not installed gets a symbol in the project's
  own package with no definition anywhere in the index.

## 3. Goals

1. For a commit the user asks about, the engine stores the `references` edges between
   its Python definitions, and from them to outside symbols, in a form that can be
   walked from a definition to what it uses and back to what uses it.
2. Every Python definition at such a commit has a `meaning` hash (section 8.5).
3. `montjoie diff` lists the definitions changed through a dependency, grouped by the
   changed definitions that caused it.
4. The output names the indexer and its version, and says how many names it did not
   resolve. `montjoie show` says the same for one definition.
5. Output is deterministic for a given indexer version: byte-identical `--json` on any
   machine, at any path, with any number of threads.
6. When the indexer is missing or fails, every syntactic answer is still given, with one
   line saying why the rest is missing.
7. The core never branches on a language's name. What it needs to know about Python's
   indexer is data (section 8.1).

## 4. Non-goals

- **Lineage.** The matcher is frozen. Resolved references feed neither the history walk
  nor the diff's pairing. `EVENTS_VERSION`, `params.rs`, everything under
  `crates/montjoie-history/src/matching/` and every stored event stay as they are.
- The dependency half for Haskell.
- A prepared environment (`--env`, section 8). It is left out of this part: it cannot
  be measured without installing a project's dependencies. The cache key has a place
  for it (section 8.6).
- Running the indexer on every commit of history. It runs on the commits a command
  names.
- Versions of outside packages in `meaning`.
- Uncommitted changes in the working tree.
- Part 4: tests, reach, duplication. Part 3 stores what part 4 will read and no more.
- Saying that two definitions whose text differs have the same meaning. `meaning` is
  consulted only for a pair whose text is the same, or the same once sure renames are
  applied (section 8.7). The reason is in section 8.4, under containers.
- The housekeeping carried from part 2, except the four items this part needs (sections
  8.5 and 8.6). In particular renames are not scoped by language, since that would
  change the matcher.

## 5. Anti-goals

These would make part 3 a failure even if the commands run:

- **A rename or a move reported as a change through a dependency.** Renaming a
  definition and its references, or moving a module and updating its importers, must
  put nothing in the new category.
- **An entry with nothing behind it.** Every definition listed as changed through a
  dependency names the changed definitions that caused it, or is in a group that says
  plainly that none was found.
- **Silence about what was not resolved.** Wherever the dependency half is shown, the
  indexer, its version and the count of unresolved names are shown with it.
- **The syntactic answers depending on the dependency half.** With `--no-deps`, with
  the indexer missing, and with it present, the lists parts 1 and 2 produce are
  byte-identical, and so is every lineage.
- **Output that depends on the run**, as in section 4: the path the tree was exported
  to, the machine and the thread count must not reach the output.
- **The engine installing or fetching anything.** The indexer is a tool the user
  installed. The engine never calls `npm`, `npx`, `pip` or `uv`, and never uses the
  network.

## 6. Constraints

- Rust stable, the existing workspace. New libraries: `scip` (to read an index) and
  `petgraph` (strongly connected components), both from crates.io, both named in
  section 10.3.
- `scip-python` is used at 0.6.8, installed with npm inside `spikes/2026-11-engine-m1`,
  never globally. CI may install it in the corpus job.
- Nothing under `languages/*/language.toml` or `tags.scm` changes, so no existing store
  is rebuilt and no hash of parts 1 and 2 moves.
- Anything run against another repository is read-only, with the store and every
  exported tree under this repository's `target/`.
- No personal names in repository documents. The Django project is referred to as "a
  582-file Django project"; none of its paths or names is committed.

## 7. Approaches

**A. The engine runs the indexer, on the commits asked about. Chosen.** It is what the
main design approved (section 13, approach A). `diff` just works, and the engine can
promise the same output on any machine, because it controls how the indexer is run.

**B. The user supplies an index file and the engine only reads it.** Simpler, and open
to any language's indexer. But isolation becomes the user's job, `diff` no longer works
on its own, and goal 5 could not be promised.

**C. The engine's own name resolver**, and **D. the indexer at every commit**, were
ruled out in section 13. D is the only route by which this part would help lineage.

Within A the work is cut in two layers, which takes the good half of B: a core that
turns a tree and an index file into references and hashes, and a runner that produces
the index file. Nearly every test then needs no indexer.

## 8. The design

### 8.1 Two layers, and the language's data

A new crate holds the dependency half (the seam section 10.3 names). It has:

- **the core**: given the definitions of a tree and an index of that tree, it produces
  the references (8.3, 8.4) and the `meaning` hashes (8.5). It reads no git, runs no
  program and names no language;
- **the runner**: given a tree, it produces the index (8.2).

What the core and the runner need to know about a language's indexer is a data file,
`languages/<name>/deps.toml`, separate from `language.toml` so that changing it rebuilds
no definition and no lineage. A language without the file has no dependency half. For
Python it holds:

- the indexer's name, the program to look for, how to ask its version, and the
  arguments to run it with (the project name is always `repo` and the version `0`, so
  symbols do not depend on the repository's name);
- what isolates it (8.2);
- `export`: which files of the tree the indexer is shown;
- `binds`: the node kinds that bind names without using them, here
  `import_statement`, `import_from_statement` and `future_import_statement` (8.4);
- `alias`: the node kinds of an import alias, here `aliased_import` (8.3);
- `implied_members`: `__init__` and `__new__` (8.4);
- `write`: files the engine writes at the root of the export before the indexer runs
  (its configuration, `scip-pyrightconfig.json`); required, so that it is never left
  out by omission.

The exact keys are the builder's. The file's bytes are part of the cache key (8.6).

### 8.2 Running the indexer

For a commit, the runner:

1. looks the tree up in the cache (8.6) and stops if it is there;
2. finds the program: the path in an environment variable the data file names
   (`MONTJOIE_SCIP_PYTHON`), else the program name on `PATH`. If it is not found, the
   dependency half is unavailable for this run;
3. exports the files of the commit's tree that the indexer is meant to read (the data
   file's `export` globs: for the indexed language the source files and their stubs),
   with `gix`, into a directory of its own under the store's directory, never the
   working tree. Submodules are not followed;
4. writes there the files the data file's `write` lists: the engine's own configuration
   of the indexer (below);
5. runs the indexer there, isolated, and reads the index it writes;
6. deletes the exported tree.

**Isolation.** The spike's recipe was an empty virtual environment first on `PATH` plus
`--environment` pointing at a file holding `[]`. The spike made the environment with
`uv`, which the engine may not call. The engine must reach the same isolation with what
it can make itself: a directory, files and the child's environment variables. Finding
that recipe is the first task of the build (section 12). MEASURED (spike of 17 November,
`docs/spikes/2026-11-17-engine-m1-part3.md`): one exists and needs only `node` besides
the indexer. The runner makes a directory holding one symbolic link, `node`, to the node
binary (found like the indexer: a variable the data file names, else `PATH`), and a file
holding `[]`. It spawns the indexer by its absolute path in the exported tree with an
empty environment plus exactly `PATH=<that directory>`, and the arguments `index --quiet
--project-name <name> --project-version <version> --environment <that file> --output
<path outside the tree>`. The indexer's `#!/usr/bin/env node` line finds `node` there.
No `python` or `python3` may be reachable: an interpreter that can see packages changes
the references. `PATH` must not be unset (the system's default path supplies
`/usr/bin/python3`) and must not be empty or hold an empty entry (the tree's own
`./python3` would be run). On httpx's three tags this gives exactly the first spike's
references; only hover text of standard-library symbols differs. MEASURED, the same
spike: the tree cannot make the indexer run anything under this recipe. Planted
executables were named by `pythonPath`, and by `venvPath` with `venv` (with and without
`site-packages`), in `pyrightconfig.json`, `scip-pyrightconfig.json`, `[tool.pyright]`
and `[tool.scip]`, and placed as `python`/`python3` at the root, in `bin/`, `.venv/bin/`
and `venv/bin/`. None was run; positive controls with a `PATH` that reaches them were.
The indexer takes `pythonPath` only from its own command line, and looks an interpreter
up only on the child's `PATH`. A `node` found on `PATH` that is a version manager's shim
script will not run under the one-link `PATH`; the half is then unavailable with the
indexer's failure as the reason, and `MONTJOIE_NODE` can name the real binary.

**The tree's own configuration is not exported.** MEASURED (final review, 17 November):
given a `pyrightconfig.json` or a `[tool.pyright]` table, the indexer assumes the
platform it runs on and drops the references in other platforms' branches (3 of 5 in a
three-way `sys.platform` test), and an `extraPaths` entry makes it read files outside the
export. So no configuration file of the tree is in the export, and the index depends on
the exported files, the indexer and the engine's own configuration alone.

**The engine writes the indexer's configuration.** The indexer looks for its
configuration in the directory it runs in and then in every directory above it. The
store's default place is inside the repository's git directory (`.git/montjoie/`), and
the export is made beside the store, so the directories above the export include the
repository's working tree. MEASURED (17 November, recipe (f), httpx 0.28.1, only `*.py`
exported): with the export inside httpx's own `.git`, the indexer found the working
tree's `pyproject.toml`, took the working tree as its root, and resolved `import httpx`
in the tests to the working tree's files and not to the exported commit's: 54 references
after a dot in the tests point into the index, where 2,668 do with the same export
anywhere else (under another repository's `target/`, outside any repository, in the
`.git` of an empty repository). `montjoie diff 0.27.0 0.28.1` on httpx then listed 206
definitions from the default store and 616 from a store given with `--store`. So with the
default store the dependency half of a commit depended on what was checked out, and read
files outside the export. Every test used a store under `target/`, so none saw it.
MEASURED fix: a file `scip-pyrightconfig.json` holding `{"pythonPlatform": "All"}` at the root
of the export ends the search there. With it, the index made inside httpx's own `.git`
equals the index made outside any repository with no configuration, document for document
and occurrence for occurrence (60 documents), and a function that calls `g()` in each
branch of `if sys.platform == "linux": ... elif sys.platform == "win32": ... else: ...`
has its three references (with a file holding `{}` it has one: the indexer then assumes
the platform it runs on). The indexer looks for `scip-pyrightconfig.json` before
`pyrightconfig.json`, so the engine's file takes the first name; a tree that holds a
directory of that name cannot be exported, and its dependency half is unavailable. A
directory of the tree named `pyrightconfig.json` is then harmless: MEASURED, with one
holding a source file beside the engine's file, both files are indexed and the three
references are there. (With the engine's file named `pyrightconfig.json`, an export
holding a directory `scip-pyrightconfig.json` made the indexer index no file and exit 0
with an empty index.) After the export and before the indexer runs, the engine
writes into the export's root the files the data file's `write` lists, with exactly the
text it gives; they are data, so they are part of the cache key through the data file's
bytes. A path in `write` that is not relative and plain, or that the `export` globs could
produce, is refused when the data file is read. So the directory the indexer runs in
always holds a configuration of the engine's own, and where the store is does not matter.

**The export path must not matter.** The index records its own path, and the engine
ignores it: references are kept by path relative to the tree. A test indexes the same
tree at two paths and compares what is derived (section 10).

**Failure.** If the program is missing, exits with an error, writes no index, or runs
longer than `--indexer-budget SECONDS` (default 600), the dependency half is unavailable
for that commit. So it is when the export would pass either of two limits, 500,000 files
or 2 GiB over the files exported: the size of each file is read from its object's header
before it is written, and the file that would pass a limit is not written. The command
prints its syntactic answer and one line with the reason, and exits as it would have. A
failure is not cached.

### 8.3 From the index to references

Positions in the index are lines and columns. The core turns them into byte ranges of
the blob. MEASURED (spike of 17 November): `scip-python` counts columns in UTF-16 code
units and the index does not say so (no document sets `position_encoding`), so the unit
is fixed per indexer in the data file; a test with non-ASCII text on the line pins it.
No occurrence spans lines in any index measured, but the reader accepts four-element
ranges, which the format allows.

Each occurrence in a Python file lands on at most one identifier leaf of the syntax
tree (a leaf of a kind listed in `identifiers`). An occurrence that matches no leaf
exactly is counted and otherwise ignored.

**Who refers.** The referring definition is the innermost definition (5.1) whose nodes
contain the leaf. A decorator belongs to the definition it decorates, a class-level
statement to the class, a top-level statement to the module.

**What is referred to.** By the occurrence's symbol, in this order:

| The symbol | The name is | What it adds |
|---|---|---|
| is `local ...` | a local | nothing |
| has a definition occurrence on the own-name node of one or more definitions (5.1) | a reference to those definitions | an edge to each |
| is a module's symbol (defined at the start of a file) | a reference to that file's module definition | an edge to it |
| is defined in the repository somewhere else: a parameter, an instance attribute, a class-level attribute, a nested function | not a definition | nothing; the name stays as text (section 8, "what counts as a dependency") |
| has no definition occurrence in the index | outside | an outside reference, by the symbol's descriptors without the package's version |

A leaf with no occurrence at all is **unresolved**.

**A reference by another name is not trusted.** MEASURED (17 November, the first run on
httpx): the indexer gives every name that a module re-exports through a star import the
symbol of one definition of the module it comes from, so `httpx.Response` is said to be
the class `Request` (712 of 2,668 references after a dot in httpx's tests at 0.28.1;
none in the library's own code; 2 of 17,021 on the Django project). So a place is kept
only when the definition is a module, or its own name (without ordinal) is the leaf's
text, or the two names are the two sides of one import alias of the same file
(`from a import f as g`). A leaf all of whose definitions were turned away is
unresolved, and is counted (`distrusted`).

A name turned away, or left empty, that follows a module is then looked up in that module by the engine: `docs/design/2026-11-17-star-reexports.md`. The same design changes one answer of the index that this section's rules took as it came: a bare name the index says is a module, in a file that star-imports and does not otherwise bind that name, is looked up in the file's star imports.

A module is found by its file, not by its symbol string, since the index writes a
module's symbol two ways (section 2). How a reference to a module is matched to its
file is the builder's, checked by the spike. MEASURED (spike of 17 November,
"The rule for the engine"): the reference is matched by position and path alone, for an
occurrence whose symbol's descriptor ends in `/__init__:`:

1. if the symbol has a definition occurrence in the index, the file holding it;
2. otherwise take the name (the descriptor without `/__init__:` and without backticks)
   with dots replaced by `/`, and look for `<name>.py`, `<name>.pyi`,
   `<name>/__init__.py`, `<name>/__init__.pyi`, in that order, among the index's
   documents: first in the referring file's directory, then one directory up at a time
   up to and including the tree's root. The first found is the file;
3. otherwise, if exactly one module defined in the index has a name equal to this name
   or ending with `.` + this name, that module's file;
4. otherwise unmatched: an outside reference.

This rule is replaced: a module is given the file the import statement that binds its name means, `docs/design/2026-11-18-module-files.md`.

Outside imports, it gives the same file as Python's own import rules for every
reference on httpx 0.23.0, 0.25.0 and 0.28.1, and for 1,597 of 1,602 on the Django
project. The 5 are names re-assigned after `from .x import *`, which the index labels
with `x`'s module. The right file is not always the right target. The index gives some
variables their module's symbol (`httpx.__version__`, 15 per tag, matched by step 3;
names imported from another module, 23 on the Django project), so those edges go to the
module, not the variable. Step 3 found a module only once, and in imports it matched
third-party packages to project files of the same name. Module occurrences inside
imports often cover a dotted or relative name (`.._models`) rather than one identifier.
Imports add no edge (8.4), so those fall into the count of occurrences that match no
leaf.

A symbol defined at several definitions (a name assigned twice at module level, an
`@overload` group, a property and its setter) refers to all of them.

### 8.4 What counts as a dependency

Section 8's rule stands: only a reference whose target is a definition. Three rules are
added or made exact here.

**An import binds a name; it is not a use.** An identifier inside a node of a kind in
`binds` adds no edge. *Reason:* otherwise a module's shell would depend on everything it
imports, and every definition that mentions the module (`httpx.get(...)` in a test)
would change whenever anything the module imports changed. The uses of an imported name
are resolved where they occur, to the definition itself, so nothing is lost: when
`from ._api import get` starts to bind a different `get`, every use of `get` resolves to
the new one. The import statement itself is left out of `meaning` (8.5).

**Containers.** As in section 8, a reference to a class is an edge to the class, whose
`meaning` covers its shell (5.2), not its methods. A module is different: it is a
namespace. A reference to a module is an edge, and writes no `meaning` (8.5): its
members are resolved where they are used, and its top-level code is reported for the
module itself. A reference to a container also adds an edge to each of its direct members whose name is
in `implied_members`, when it has them. (Section 8 said "a reference that calls a
class"; telling a call from another use is language-specific, so every reference to the
class implies them.)

This rule has a known cost, which is why `meaning` is never used to call two different
texts the same (section 4): two classes with equal shells and different methods are
indistinguishable to a definition that only mentions them. Within the diff it does no
harm. `meaning` is compared only between the two ends of one pair whose text is equal
up to sure renames, so the names in it are the same names.

**Several definitions of one name** are all depended on (8.3).

### 8.5 `meaning`

A definition's `meaning` is a BLAKE3 hash over a header (`montjoie`, the language, the
normalisation version, `meaning`, and a meaning version, starting at 1) and the
definition's `shape` text (5.3, 5.4) in which each identifier leaf other than its own
name is written by what it is:

| The leaf | Written as |
|---|---|
| inside a `binds` node | nothing: the node is not written |
| a local | the index of the local's first occurrence in the definition |
| a reference to definitions | the `meaning` of each target, in the order of their own bytes, so no address decides |
| a reference to a container | the same: the container's `meaning` and each implied member's are targets like any others |
| a reference to a module | one fixed string, the same for every module |
| outside | the outside symbol's descriptors, without a version |
| not a definition, or unresolved | its text, as in `shape` |

**Members.** The text leaves out the holes of the definition's members (5.2), so a
container's `meaning` covers its shell alone: adding, removing or reordering members
changes no `meaning`. Without this, one new method on a class would change the
`meaning` of everything that mentions the class.

**Imports.** The text leaves out every `binds` node, so adding, removing or rewriting an
import changes no `meaning` by itself: only what the uses of the imported names resolve
to does. Without this, a module whose import lines were rewritten changed the `meaning`
of every definition that mentions the module (leaving out the imports alone did not
remove that group on httpx, whose module also changed otherwise; see the rule for
modules in 8.4).

Every form is written so that no text in the source can imitate another form (the rule
`shape` already follows for its placeholders).

**Names the normaliser hides.** A `source` rule writes a node as its exact text (in
Python, `f'{x=}'`), so the identifiers inside it are never leaves. Their edges are kept.
For the hash, each such occurrence is appended after the text, in source order, written
as above. A change in what they refer to therefore still changes `meaning`. (Carried
from part 1.)

**Cycles.** As in section 8: the strongly connected components of the graph of edges are
found; each member is hashed with references to fellow members written as a
placeholder; members are ordered by that hash; a member's `meaning` is the hash of the
component's ordered hashes and the member's position. Members whose own hashes are
equal share a position, so no address decides between them. Edges to modules take no
part in this: a reference to a module writes no `meaning` (8.4), so a module is never in
a cycle with what mentions it.

**What it gives.** Renaming a definition changes no `meaning`, its own included: its own
name is a placeholder and its users write its hash. Moving it changes none either.
Renaming a local changes `shape` and not `meaning`. Editing a definition changes its
`meaning` and that of everything that reaches it through edges other than references
to a module.

The lang crate gains what this needs and nothing that changes an existing hash: the
`shape` walk with a caller-supplied writer for identifier leaves, the byte range of
each leaf and of each definition's own name, and which `binds` node a leaf is in.

### 8.6 What is stored, and the cache

Logically, per indexed tree and language:

- what the index says, by position: for each file, each name's byte range and what it
  is (8.3), a target being recorded as a file and the byte range of an own name, not as
  a definition's index. This depends on the tree and the indexer alone;
- what is derived from that against the definitions the engine has: the edges
  (definition to definition, findable from either end), the outside references, the
  unresolved counts and the `meaning` of each definition;
- the indexer's name, version and mode.

The split matters because the set of definitions is not a function of the tree alone:
the ignore set and the file-size limit decide which files have definitions. A file the
engine does not read has none, so a reference into it is "not a definition". Whatever
derived data is stored carries a fingerprint of what decides the set of definitions (the
ignore set, the size limit, the language's data files and normalisation version) and is
derived again when that differs. The positions never go stale.

**The key** of what the index says is the commit's root tree id, the language, the
indexer's name and version, the mode (`isolated`; a place for an environment's
fingerprint later), and the fingerprint of `deps.toml` hashed with the version of what
the engine computes from an index (`POSITIONS_VERSION`). Two commits with the same tree
share a result.

**What costs an indexer run.** Only a change to that key. In particular (carried from
parts 1 and 2):

- a change of lineage parameters, which clears every commit and event, costs none; if
  it changed the ignore set or the size limit, the derived data is derived again;
- a new normalisation version or meaning version recomputes `meaning` from the stored
  positions;
- a new store schema must not cost an indexer run either.

Today a new schema or normalisation version deletes the whole store file, so the
references cannot live in that file's tables as they stand. Where they live (a second
file beside the store, or tables the rebuild spares) is the builder's, behind a storage
trait as in section 10.2. The raw index is not kept: only what the core derives from
it. `docs/store.md` gains the account.

### 8.7 The diff

**Pairs.** Today only the files that differ between `A` and `B` take part. A definition
changed through a dependency is usually in a file that did not change. So for this
category the pairs are: every pair the syntactic diff makes, and, for a file with the
same blob at the same path at both ends, its definitions index for index.

**The test.** A pair is **changed through a dependency** when its language has the
dependency half at both ends, it is not in `changed` (its own content differs, and it is
listed for that), and its `meaning` differs. That is the rule of section 7: shape equal,
or references updated, and `meaning` different.

**Names left as text, under renames.** A name the indexer did not resolve is written as
text. If such a name was renamed between `A` and `B`, the two texts differ though
nothing changed. So when the diff's rename map is not empty, the `meaning` hashes of
both ends are computed a second time, and the comparison uses those at both ends: each
such name is written as the smallest name of its class, the classes being those that
the renames link (a chain `f`→`f2`→`f3` or a swap is one class), at both ends. Both,
because a file that did not change can hold an unresolved name spelled like a renamed
definition's old name (a call `x.get()` on an unknown receiver, when some function `get`
became `fetch`): rewritten at `A` alone it would read `fetch` there and `get` at `B`,
and be listed though nothing about it changed. This is hashing only; the indexer does not run again. As in section
7, a guessed link supplies no rename.

**Causes.** For a pair changed through a dependency, its causes are found at `B` by
following its edges breadth first: a target that is in `changed` or `added` is a cause,
and the walk stops there; a target that is itself changed through a dependency is
walked through; any other target ends the path. A definition with no cause found (the
definition it used was removed, or a name in it now resolves differently) goes in the
**unattributed** group. A module is never a cause and is not walked through: a
reference to it writes no `meaning` (8.4).

**A name that resolves differently.** Most of that group, on real code, are definitions
a name of which the index resolved at one end and not at the other (8.3). So each
unattributed entry says whether the kinds of its names differ between the two ends:
the sequence of what each name is (a reference, a local, outside, text, unresolved,
inside an import), ignoring what it points at, at `A` against `B`. The two definitions
of a pair have the same text up to renames, so their names line up; sequences of
different lengths differ. In the JSON each unattributed entry has the key
`resolves_differently`; the human line becomes `no changed definition found: 125 (122 of
them have a name resolved differently at the two ends)` when some are, and under
`--all` each such entry is followed by `(a name resolved differently)`.

**The category is an overlay.** It is one more list beside the others, and no entry of
the other lists moves or changes because of it. A definition can be in `moved`,
`reordered` or `references_updated` and also changed through a dependency: those are
separate facts (section 7). This keeps the anti-goal of section 5 testable: the
syntactic lists are the same bytes whether the dependency half ran or not.

**Human output.**

```
$ montjoie diff 0.27.0 0.28.1
Changed in meaning (41)
  ...
Changed through a dependency (212)
  because httpx/_models.py:Response.read changed: 57 definitions, 9 of them direct
  because httpx/_urlparse.py:urlparse changed: 31 definitions, 4 of them direct
  ...
  no changed definition found: 3
Moved or renamed, content identical (6)
  ...
Dependencies: python by scip-python 0.6.8, isolated; 1,204 of 14,870 names not resolved, 31 of them because the index pointed at a definition of another name.
              haskell: no indexer.
```

(The numbers are invented.) The end of the `Dependencies:` line from `, 31 of them`
is there only when the count `distrusted` (8.3) is not 0. Causes are ordered by definitions affected, most first, then
by address. A definition with two causes is counted under each; the heading counts it
once. `--all` lists the definitions under each cause. Any entry that rests on a guessed
pairing carries its score.

**JSON.** `dependency_half`, today `false`, becomes an object with one entry per
language of the repository, in name order: `status` (`ok`, `skipped` for `--no-deps`,
`unavailable`, or `none` for a language without an indexer), `reason` when not `ok`, and
when `ok` the indexer's `name`, `version` and `mode`, and the counts `names`,
`unresolved` and `distrusted` (of the unresolved, those the index resolved to a
definition of another name, 8.3) over the definitions of `B`. A new key `through_dependency` is `null`
unless some language is `ok`; otherwise it holds `total`, `causes` (each with `cause`,
`affected`, `direct` and its `definitions`: `address`, `from` when the address differs,
`direct`, `guess`) and `unattributed` (the same, with `resolves_differently`). `docs/json.md` gains the exact shapes.

### 8.8 Commands

| Command | Change |
|---|---|
| `montjoie diff A [B]` | Runs the dependency half for both ends unless `--no-deps`. `--indexer-budget SECONDS` |
| `montjoie index [REV...] --deps` | Also runs the dependency half for the named revisions (the revisions themselves, not their history) |
| `montjoie show ADDRESS [--at REV]` | When the commit has the dependency half stored: `meaning`, what the definition uses (definitions and outside symbols), what uses it, and its count of names, unresolved names and distrusted names. `--deps` runs the dependency half first. Without stored data it says how to get it |
| `montjoie doctor` | New (section 10.1): the repository, the store's state and schema version, and for each language whether it has an indexer, where it was found and its version |

`show` does not run the indexer unless asked, so that it stays fast.

### 8.9 What is reported about resolution

A **name** is an identifier leaf of a definition other than its own name and outside its
import statements. It is
**unresolved** when the index has nothing at it, or when everything it points at is a
definition of another name (8.3); those are also counted apart, as **distrusted**. The
diff reports the three totals for `B`; `show` reports them for one definition. The measurement of section 2 counted call
sites; the engine counts names, because what a call is differs by language. Most
unresolved names are the method name of a call on a value whose type the indexer could
not tell.

## 9. The measurement

The engine's own work (mapping, hashing, the diff) is checked exactly by the tests of
section 10. Whether the edges are true on real code is the indexer's work as much as the
engine's, and is measured by reading, once. Part 3 has no threshold to tune, so there is
no tuning half and no grid.

**Two projects.** httpx at the corpus commit `26d48e0` (tag 0.28.1), with a bar. The
582-file Django project at one commit, with the same counts reported and no bar. That
project is a local clone on the owner's machine. Its path and commit are given to the
build by whoever runs it, through an environment variable, and are written nowhere in
the repository. Everything that touches it runs on that machine only, never in CI, reads
it through `git` alone, and writes only under this repository's `target/`.

**Who does what.** The plan dispatches the fact writer and the address checker as agents
of their own, before the first task that touches sections 8.3 to 8.5. The fact files are
kept outside the repository, in a directory the one who runs the plan holds and no
builder or reviewer is given. The harness reads them from a directory named by an
environment variable, set only for the measurement.

**Facts, written blind.** Before any code of sections 8.3 to 8.5 exists, a writer who
has not seen an index and does not run Montjoie or any indexer reads the source at the
pinned commit and writes 60 facts for each project:

```toml
[[fact]]
from = "httpx/_client.py:Client.send"
to = "httpx/_client.py:Client._send_handling_auth"
cite = "httpx/_client.py:914"
kind = "method through self"
```

`from` is the innermost definition containing the use and `to` a definition in the sense
of 5.1. Each fact is one a careful reader can prove from the cited line and the
definitions it leads to, whether or not a tool could. At least six of each kind: a
function called across modules; a method through `self`; a method through a value whose
type is declared; a class instantiated or subclassed; a module-level constant read; a
name reached through a re-export or an alias. The rest are free. The facts come from at
least twenty files, at least ten of them tests.

A second agent checks only that every address exists (`montjoie defs`), and the writer
corrects those that do not. The files are then hashed with SHA-256 and the hashes
committed. The fact files stay out of the repository and out of every builder's reach
until the engine is frozen; httpx's are committed then, the Django project's never.

**Freeze, then one measurement.** When the build is finished and reviewed, the engine is
tagged. Then, once:

1. **Found.** The share of the 60 facts for which the engine has the edge `from` to
   `to`. **Bar for httpx: at least 90 percent.**
2. **Wrong.** All edges at the commit are listed. The 100 whose BLAKE3 hash of a fixed
   seed, `from` and `to` is smallest are judged by a reader who is given the edge and
   the source and nothing else: right, wrong or unclear, with the line that shows it.
   **Bar for httpx: at most 5 percent wrong among those judged right or wrong.**
   Unclear ones are counted and reported.
3. The totals of names and unresolved names, for both projects.

Nothing in the engine or its data files changes because of what the measurement shows.
If a bar is missed, that is reported as it is, with every miss listed, and the owner
decides what follows.

**MEASURED (17 November).** The engine was frozen at `50fbadf` (tag `frozen-deps`) and
measured once. httpx: 54 of the 60 facts found (0.900), **met** with nothing to spare;
of the 100 sampled edges 100 right, none wrong, none unclear, **met**. The Django
project: 60 of 60 found; 100 right. The six facts missed on httpx are all names the
project re-exports through a star import (8.3); three of the 54 found
(`httpx.get`, `httpx.create_ssl_context`, `httpx.BasicAuth`) are found because the
symbol the indexer gives to every name of their module happens to be theirs. Names
unresolved: 5,710 of 24,750 on httpx (712 of them turned away by 8.3's rule) and 51,527
of 190,578 on the Django project (2 turned away). After the freeze a critical defect
was found and fixed (8.2, "The engine writes the indexer's configuration"); the engine's
full list of edges for both projects, both samples and every fact's verdict were
compared before and after and are byte-identical, so the measurement stands for the
engine as merged. The whole account is
`docs/plans/2026-11-17-engine-m1-part3-outcome.md`.

## 10. Tests

**The core, with hand-made indexes.** The testkit gains a way to write a small index by
naming, for a piece of source text, what each name refers to. Each row of the tables in
8.3 and 8.5 and each rule of 8.4 has a test, including: a decorator, a class-level
statement, a name assigned twice, an overload group, a parameter passed by keyword, an
instance attribute, a nested function, a `source` node, a mutual recursion of two and of
three, two members of a cycle with equal hashes, non-ASCII text before a name on its
line, and an occurrence that lands on no leaf.

**Scripted histories**, with golden diff output: a definition edited and its callers
listed with the cause; a cause two steps away; two causes; a used definition removed
(unattributed); a caller in a file that did not change.

**Properties**, on scripted repositories with hand-made indexes, and on httpx with the
real indexer in the corpus job:

- Rename: renaming a definition and its references changes no `meaning` and puts
  nothing in the category. The same with one reference left unresolved, and for a
  module moved with its importers updated.
- Edit: changing a literal in one definition changes the `meaning` of exactly that
  definition and the definitions that reach it, computed by a second, simple
  implementation of reachability in the test.
- Formatting: reformatting a file changes no `meaning`.
- Determinism: twice, with one thread and many, and from two export paths, the JSON is
  byte-identical.
- The overlay: with `--no-deps`, with no indexer, and with it, every syntactic list of
  `diff --json` is byte-identical; `lineage --json` on the corpora does not change.

**The runner**, with the real indexer, in the corpus job: an index is produced and read
for httpx; a missing program, a program that fails, and one that exceeds the budget each
give the syntactic answer and the reason.

**The demonstration** (section 11, criterion 4): `montjoie diff 0.27.0 0.28.1` on a bare
clone of httpx shows the category grouped by cause; its counts are pinned.

**Speed.** The estimates were: on httpx, the engine's own time on top of the two indexer
runs under 3 seconds, and a diff whose two ends are cached under 2 seconds. MEASURED
(17 November, release build, the laptop of the main design's section 11, `scip-python`
0.6.8, `diff 0.27.0 0.28.1`): the two indexer runs take 9.4 s and 5.3 s; the first diff
31.3 s, of which 16.2 s is the history that `--no-deps` also pays, so the engine adds
about 1.1 s; a repeat diff 1.17 s (`meaning` 0.35 s, the graph 0.16 s, parsing 0.10 s,
the cause walk 1 ms). Both estimates are met. On the Django project, a diff of its last
ten commits takes 52.3 s the first time (two indexer runs of about 23 s) and 3.56 s
after.

## 11. Calls the designer made

Each differs from section 8 or adds to it, and each is the owner's to overturn.

1. **Two layers and a data file** (8.1), so the core is tested without an indexer.
2. **An import is not a use** (8.4). Section 8 did not say; without it module shells
   would carry noise through every definition that mentions a module.
3. **Every reference to a class implies `__init__` and `__new__`**, not only a call
   (8.4).
4. **The category is an overlay** (8.7). Section 7 and `docs/json.md` say each
   definition is in at most one list. That stays true of the syntactic lists; the new
   list is beside them.
5. **`meaning` at `A` is hashed again under the rename map** (8.7), so a rename of a
   name the indexer left as text is not reported.
6. **An unattributed group** (8.7), so every entry has a cause or says it has none.
7. **Names are counted, not calls** (8.9).
8. **`--env` is left out** (section 4).
9. **`show` does not run the indexer unless asked** (8.8); `diff` does unless told not
   to, as section 10.1 has it. The first diff on a project the size of the Django one
   costs about 45 seconds.
10. **`dependency_half` changes from a boolean to an object** in the JSON (8.7).
11. **A failure of the indexer is not cached**, and its budget is a wall-clock limit
    (8.2). When it is exceeded the dependency half is absent with the reason; the
    syntactic output is unaffected.
12. **The facts of the Django project are never committed**, only their hash and the
    counts.
13. **No `partial` flag from the dependency half.** Section 8 flagged a definition with
    an unresolved reference as `partial`. That flag means "did not parse" in parts 1 and
    2 and is printed by `defs`, `show` and `diff`; setting it here would make the
    syntactic answers depend on the indexer. The unresolved counts take its place.
14. **The spike's findings need the owner only if a pass condition fails or a rule of
    section 8 here has to change.** Otherwise they are written in and the build goes on.
15. **A name's several targets are written in the order of their hashes, not of their
    addresses** (8.5), found in review: address order would let a rename or a move of
    one target change its users' `meaning`.
16. **A container's `meaning` leaves out its members' holes** (8.5), found while
    building the diff: `shape` counts them, and a count that changes would spread
    through every user.
17. **Under renames, both ends are hashed again** (8.7), found in review: hashing only
    the first end lists an unchanged file that holds an unresolved name spelled like a
    renamed definition's old name.
18. **Import statements are left out of `meaning`** (8.5), found by the first run on
    real code: with the names in them replaced by placeholders the statements still
    counted, and one rewritten import list listed every user of the module.
19. **A reference by another name is not trusted** (8.3), found by the first run on real
    code: the indexer resolves names re-exported through a star import to the wrong
    definition. A wrong edge is worse than a missing one. An alias is two names in one
    alias node: two names merely imported side by side would let the same error through.
20. **A reference to a module writes no `meaning`** (8.4, 8.5), found by the same run: a
    module whose top-level code changed was a cause for every definition that mentions
    the module (502 of 631); for the same reason a module is never a cause in the walk
    of 8.7.
21. **Under renames a name is written as the representative of its class** (8.7), found
    by the final review: applying the map once listed a caller when two renames formed a
    chain or a swap.
22. **Only source files are exported** (8.2), found by the final review: the tree's own
    indexer configuration made the index depend on the machine and could point the
    indexer outside the export. A project that relies on its configuration to resolve
    its own imports will have more unresolved names.
23. **The group without a cause says when a name is resolved differently at the two
    ends** (8.7), found by the first run on real code and the final review: most of that
    group on httpx are tests whose names the index resolved at one release and not at
    the other.
24. **The engine writes the indexer's configuration at the root of the export** (8.2),
    as `scip-pyrightconfig.json`, the name the indexer looks for first,
    found at the freeze by running from the default store: without it the indexer
    searched the directories above the export, found the working tree's configuration
    and resolved imports against the working tree.

## 12. Risks, and the spike that comes first

| Risk | What happens if it bites | Answer |
|---|---|---|
| No isolation recipe the engine can make itself (8.2) | The engine would need `python3` or `uv` to build an empty environment | Spike first: try a hand-made environment directory and a stripped child environment. It passes if, on the three httpx tags of the first spike, the references inside the repository are the same set as that spike's recipe gave. If it needs an interpreter on `PATH`, `doctor` reports it and the design says so. If nothing passes, stop and bring it to the owner. **Spike result (2026-11-17): passed, recall 1.0000 and 0 extra on all three tags with a child environment of only `PATH=<a directory holding a symlink to node>` plus `--environment` (8.2); no interpreter needed. With the user's `python3` on `PATH` it fails (recall 0.9994 to 1.0000, 5 extra on each tag)** |
| The index's column unit cannot be told (8.3) | Names after non-ASCII text map to the wrong leaf | Spike: index a file with such a line and read the columns. **Spike result (2026-11-17): passed, columns are UTF-16 code units (`g` after `é = f("😀"); ` is at column 13: 16 bytes, 12 code points); the index does not state it, so the data file fixes it per indexer** |
| Module references cannot be matched to files (8.3) | No edges to modules | Spike: on httpx, every reference to a module of the repository outside a `binds` node is matched to a file, or the unmatched are counted and explained. **Spike result (2026-11-17): passed, with the position-only rule of 8.3. Outside imports it gives a file to 1,124 of 1,125 module references on httpx 0.28.1 and 1,601 of 1,602 on the Django project; the one left in each is not a repository module. Checked against Python's import rules, the file is right for all on httpx and 1,597 of 1,602 on the Django project. The target is not always right: the 15 httpx matches by suffix (`httpx.__version__`) are a string variable, so their edge goes to the module by design, and so do 23 imported variables on the Django project. Steps 2 and 3 are checked only on these two projects, and step 3 found a real module once** |
| The Django project resolves poorly | Many silent misses there | Not a bar. The counts are reported, and the output always carries them |
| Module shells still carry noise after the import rule | The category is too large to read | The demonstration's counts are looked at before the freeze; a rule change after that needs the owner. **Result (17 November, httpx `0.27.0`..`0.28.1`):** 616 definitions changed through a dependency, 491 under 39 causes (the module `httpx/__init__.py` none, the largest `Request.__init__` with 286) and 125 unattributed; the largest remaining group is definitions whose names resolve differently between the two releases because of the indexer's handling of star re-exports (8.3), 122 tests whose `httpx.X` names resolved at `0.27.0` and are distrusted at `0.28.1` |
| A class with a large shell changes often | Many entries under one cause | They are grouped under that cause, with the count |
| Where the store is changes the index | The dependency half of a commit depends on the working tree | Found at the freeze; **fixed (17 November): the engine's own configuration file, `scip-pyrightconfig.json`, the name the indexer looks for first, ends the indexer's search; a test compares the default store with another, and dirties the working tree** |

The spike's findings are written into this document before the rest is built.

## 13. Left to the builder

- The crate's name and its internal split; the keys of `deps.toml`.
- The physical store for references and hashes, within 8.6.
- Whether `meaning` hashes are stored or computed when asked, within the speed targets.
- The exact written forms in the `meaning` text, within 8.5.
- How `--indexer-budget` is enforced.
- Whether `normalize.rs` (over 1,800 lines) is split while the new walk is added. No
  existing hash may change.
- The JSON shapes in detail, documented in `docs/json.md`.

## 14. After this part

Not commitments. A prepared environment (`--env`), measured on a project with heavy
dependencies. Saying "same meaning" of two different texts, which needs a container's
identity to cover its members. Conditional definitions (`if TYPE_CHECKING:` and
`try`/`except` at module level), which are part of the module's shell today. A
dependency half for Haskell. Part 4. Sort keys in the `meaning` walk follow the text with
members and imports left out; a language with a `sort_children` rule and an indexer
needs them to follow the written forms. The dependency file only grows, and lock files
accumulate; `doctor` could report and prune.
