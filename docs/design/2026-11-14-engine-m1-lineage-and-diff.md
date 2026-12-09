# Engine milestone 1: lineage and semantic diff

Design, 14 November 2026. Status: approved; amended while part 1 was built, and extended
with part 4 (section 15) afterwards.

This is the first milestone of the Montjoie engine. It follows `docs/decisions.md`, which
overrides `docs/PLAN.md` where they disagree. For the engine, this document replaces plan
sections 5.3 (`bodyHash`), 5.4 (identity) and 7 (the graph store).

Numbers marked ESTIMATE are reasoning, to be replaced by a measurement during the build.
Statements marked ASSUMPTION have not been verified and are checked by a spike before
anything is built on them (section 12).

## 1. Intent

Montjoie is a code-graph database. Every definition in a codebase gets an identity based
on its content, in the manner of Unison, so the engine can follow a function through
renames and moves, tell when its meaning changed, run deterministic algorithms over the
code's structure, and later compare structure across codebases. The city, Olifant and AI
agents are all clients of this engine.

Milestone 1 proves the identity idea on real history, with no editor and no viewer. It is
a command-line tool that indexes a git repository and answers two questions:

- **Lineage:** what is the life of this definition, through every rename, move and edit?
- **Semantic diff:** what actually changed between these two commits, once formatting,
  comments, renames and moves are set aside?

It also lays the store that every later milestone builds on.

```
$ montjoie lineage src/billing/commands.py:cancel_invoice
2026-03-02  a41f9c2  created as void_invoice in src/invoices/service.py
2026-04-17  7be0d31  body changed
2026-06-08  c93a5e0  moved to src/billing/commands.py        (same content)
2026-06-08  c93a5e0  renamed void_invoice -> cancel_invoice  (same content)
2026-09-21  1d27f44  body changed
2026-10-30  e8840ab  identifiers changed: total -> amount

$ montjoie diff main~20 main
Changed in meaning (3)
  src/billing/commands.py:cancel_invoice        body changed
  src/billing/totals.py:refund_total            body changed
  src/billing/ports.py:InvoiceRepository.save   identifiers changed: row -> record
Changed through a dependency (37)
  because refund_total changed: 37 definitions, 12 of them direct callers
Moved or renamed, content identical (6)
  ...
References updated only (9)        hidden; --all to list
Formatting, comments and docs only: 41 files      hidden
```

## 2. Goals

1. `montjoie index` builds a store from a repository's git history, for Python and
   Haskell.
2. `montjoie lineage` and `montjoie diff` answer the two questions above from that store.
3. Output is deterministic. The same repository at the same commits gives byte-identical
   `--json` output on any machine, with any number of threads, and whatever order the
   history was indexed in. For the dependency half this holds for a given indexer version,
   which the output names (section 8).
4. A link the engine is not sure of is always labelled as a guess, with a score.
5. The syntactic half works offline on a bare clone, with no project dependencies
   installed and no outside tool but git's object store.
6. A language is described by data files plus a grammar. The core never branches on a
   language's name. Python and Haskell both go through the same path (section 9).
7. The store holds facts in a form later milestones can query: definitions, their hashes,
   their lineages, and, for indexed commits, the reference graph between them.

## 3. Non-goals

- Live or per-keystroke indexing, file watching, and uncommitted working-tree changes.
- The city, any viewer, any editor integration, any language server.
- A query language. Datalog comes in a later milestone. In this one the store is a SQLite
  file whose schema is documented, so it can be explored with SQL.
- More than one repository in a store, and structural patterns across repositories. The
  `skeleton` hash (section 5.3) is computed now so that work can start from stored data.
- The dependency half for Haskell.
- Languages other than Python and Haskell.
- Rewriting code (renames through the graph) and any change to Olifant, Durandal or
  Alder.
- Versions of outside packages in `meaning`. Upgrading a third-party dependency is not
  reported as a change in this milestone (section 8).
- Following a moved module's own relative imports. A module that moves and has relative
  imports is reported as changed.

## 4. Anti-goals

These would make the milestone a failure even if the commands run:

- **A confidently wrong lineage.** Saying a definition continued from another when it did
  not, without marking the link as a guess. An honest "created here" is better.
- **A change reported as "same content".** Normalisation must never make two definitions
  that could behave differently hash the same. When in doubt a rule keeps the difference.
  This is judged for code the language accepts. The engine does not check that code
  compiles, and its parsers are more permissive than the compilers, so a definition the
  language rejects may hash the same as a valid neighbour (in Python, `raise a, b` and
  `raise (a, b)`). Such cases are fixed when a narrow rule does it and otherwise listed
  in the language's `SOURCES` file. (Ruling made during the build of part 1, when the
  review showed the stricter reading has no end: every construct a permissive grammar
  accepts and the compiler rejects would need its own rule.)
- **Output that depends on the run.** Thread scheduling, map iteration order, wall-clock
  time and locale must not reach the output.
- **Anything leaving the machine.** No network access. The engine never installs a tool.

## 5. Concepts

### 5.1 Definitions and addresses

A **definition** is a unit of code the engine tracks. Per file there are:

- one **module** definition, the file itself;
- the top-level definitions the language's `tags.scm` query captures as `@definition.*`;
- the members of a container (a Python class, a Haskell class or instance), to any depth
  of containers.

Since 8 December 2026 a definition written inside an `if`, `try` or `with` statement,
at the top of a file or in a class body, is a definition too:
`docs/design/2026-12-08-two-engine-limits.md`.

A function nested inside a function is part of the enclosing body, not a definition. This
matches Olifant's unit: "a top-level class or function name (Name) or a method
(Class.method)". For Haskell, a signature and the adjacent equations of one name are one
definition, as Olifant's query file already assumes.

An **address** names a definition at a commit: `path:Qualified.name`, the form Olifant's
`@path:Unit` anchors use. The module is addressed by `path` alone. When a file defines
one qualified name more than once (a redefinition, `@overload`, a property and its
setter), later ones get an ordinal: `path:name#2`.

### 5.2 Containers and holes

When a definition contains other definitions, each inner one is replaced by a **hole**
before hashing. The hole carries no name. So a module's hashes cover its imports and
top-level statements, a class's hashes cover its bases, decorators and class-level
statements, and a change to a method is attributed to the method alone.

### 5.3 The three hashes

Every definition gets two syntactic hashes at every commit, from tree-sitter alone:

- **`shape`**: the definition's concrete syntax tree, normalised (5.4), with its own
  declared name replaced by a placeholder and every other identifier kept. Two
  definitions with equal `shape` are the same code under possibly different names. This
  is plan section 5.3's `bodyHash`.
- **`skeleton`**: the same tree with every identifier replaced by the index of its first
  occurrence in the definition. Equal `skeleton` with unequal `shape` means the two
  differ only by a consistent renaming of identifiers. It is used to classify changes
  (section 7) and is the structural fingerprint a later milestone compares across
  repositories.

A third hash exists only at commits where the dependency half has run (section 8):

- **`meaning`**: the `shape` tree in which every identifier that resolves to a definition
  in the repository is replaced by that definition's `meaning` hash, every identifier
  that resolves outside the repository is replaced by the outside symbol's name without
  a version, and every local is replaced by a canonical index. Two definitions with equal
  `meaning` are the same code calling the same code, all the way down, within the
  repository.

Hashes are BLAKE3, 256 bits, shown as a short unique prefix. The hash input starts with
the language name and a normalisation version, so a change to the rules invalidates old
hashes cleanly.

### 5.4 Normalisation

The serialised tree is: each node's kind, and for a leaf its text. Anonymous tokens
(operators, keywords) are included, because `a + b` and `a - b` differ only in one.
Positions and whitespace are not in the tree. On top of that, per-language rules remove
differences that cannot change behaviour:

- comments are dropped;
- docstrings are dropped (Python: a string expression that is the first statement of a
  module, class or function);
- string delimiters are dropped and prefixes kept (`'x'` and `"x"` are equal; `r"x"` and
  `"x"` are not);
- redundant parentheses and trailing commas are dropped where the tree already carries
  the structure.

The rule list for each language is the builder's to complete. The test that governs it is
in section 11: running the language's standard formatter over a file must not change any
hash, and no rule may merge two definitions that behave differently. Parameter names are
kept in Python, because callers can pass arguments by name.

Where the two halves of that test pull apart, the second wins. Part 1 left a short list
of formatter differences alone, because removing each risked merging code that behaves
differently: in Python, joined implicit string concatenations and quote escapes among
others; in Haskell, merged duplicate imports and the position of `qualified`, which
change module hashes only. They are listed in each language's `SOURCES` file, and the
real-corpus tests pin the exact set of definitions they affect (29 in httpx, 32 in
Olifant, MEASURED), so a new difference fails. A commit that only reformats will show
those definitions as changed.

A file with parse errors is still indexed. Definitions that overlap an error node are
flagged `partial`, and that flag is shown wherever they appear.

### 5.5 Lineages and events

A **lineage** is one definition followed through history. Its id is derived from the
commit that created it and its address there, so the same history gives the same ids on
every machine and in any indexing order. Rewriting history changes them. A lineage has a
list of **events**, each tied to the commit that caused it:

| Event | Meaning |
|---|---|
| created | first appearance; may carry `copied from` another lineage |
| body changed | `shape` changed and `skeleton` changed |
| identifiers changed | `shape` changed, `skeleton` did not; carries the renaming, for example `total -> amount` |
| references updated | `shape` changed only by names that were themselves renamed in this commit |
| members changed | a container whose two versions are equal once the members it gained or lost are left out; hidden by default (added in part 2) |
| reordered | a container whose continuing members are in a different order (decision 7) |
| renamed | the definition's own name changed |
| moved | its file or its container changed |
| moved with parent | its container was renamed or moved; hidden by default |
| deleted | no continuation found |

One commit can produce several events for a lineage (moved, renamed and body changed).
Any event may carry `guess` with a score (section 6.3: pass 3 or the last pass). An event that carries a
guess is never hidden, whatever its kind (part 2, final review).

A renamed function that calls itself has no content event: its own name is written as
`$self` in its `shape`, so the rename changes no hash. The diff marks such a pair
`references updated` only when other text follows the rename.

Three properties hold at every commit, and are tested on generated histories (added in
part 2): a lineage is at one address; a lineage a parent holds is either still held or has
a `deleted` in the commit's history; and the lineages and events seen from a commit depend
only on that commit's history, not on the order anything was indexed in. A fourth is
tested at every merge of those histories, some of which put a file together by hand from
all their parents (final review, second round): a container whose members' order differs
from some parent's has a `reordered` at the merge, unless one parent has that order
whole (section 6.3, "Merges").

## 6. Building lineages

### 6.1 The syntactic layer is a cache over blobs

The definitions in a file, with their `shape` and `skeleton` hashes, are a pure function
of the file's content. So the engine keeps one table keyed by git blob id: blob to list of
definitions. Each distinct blob is parsed once, in parallel, whatever commits it appears
in. A commit's definitions are its git tree joined to that table. Re-indexing after new
commits parses only blobs not seen before.

Only tracked regular files that match a language's globs are read. Submodules, symlinks
and files over 1 MB are skipped; skipped files are counted in the index summary.

### 6.2 Walking history

Commits are processed in topological order, parents first, over the full graph of the
indexed refs (Olifant has 131 merge commits in 1,038, so first-parent history is not
enough). For each commit and its first parent the engine takes the changed paths from the
two trees and compares the definitions of the old and new blobs.

A merge commit is matched against its first parent, and its events say only what no
parent already says. The rules are in section 6.3, "Merges" (settled in part 2; they
replace the first draft of this paragraph, which recorded one lineage as an alias of
another when two parents brought different lineages to one address. There are no
aliases: the first parent's lineage continues, and the other gets `deleted` if the
merge carries it nowhere).

A commit whose parent is missing from the repository (a shallow clone) is indexed as if
it had none, and is marked. When its parents are later present, the stored lineages are
cleared and computed again (part 2, final review).

### 6.3 Matching passes

Within one commit, definitions that keep their address are the same lineage. The rest,
those that disappeared and those that appeared, are matched in passes. Each pass only
considers what earlier passes left unmatched, and only pairs of the same kind.

1. **Same content.** Equal `shape`. This finds renames and moves with no edit.
2. **Same content after this commit's renames.** Take the renames pass 1 found, plus
   the candidate pair's own names, as a map. Apply the map to the old definition's
   identifiers and hash again. If it equals the new `shape`, they match. This finds a
   renamed recursive function, and it classifies an unmoved caller whose only change is
   a renamed callee as `references updated`.

   The map also holds module names. When a module moves, its old and new module names
   join the map and apply to qualified names, so a file whose only change is
   `import Olifant.Server.Draft` becoming `import Olifant.Server.Conjure` is
   `references updated`, not changed. The language data says how a path becomes a module
   name, or which node declares it; a project's source roots are discovered from its
   imports, not configured. How this is done is the builder's call, under the rename
   property test in section 11.

   As built (part 2): `references updated` is judged identifier by identifier, so an
   unrelated identifier that happens to share a renamed name does not defeat it. A
   module rename also gives plain identifier pairs, for code that reaches the module
   through a chain of names: when the old and new module names have the same number of
   components, each position where they differ is a pair (`pkg.util -> pkg.tools` gives
   `util -> tools`). A rename that changes the number of components gives none.
3. **Similarity.** For a definition renamed or moved and also edited in one commit. Equal
   `skeleton` is a strong signal; otherwise a token-level similarity score, with a
   threshold. Every pass 3 link is recorded as a guess with its score, and shown as such.
4. **What the users did** (added after part 2; see
   `docs/design/2026-11-16-matcher-reference-evidence.md`, section 8). It runs last,
   after the containers below have followed their members, and takes only what no other
   pass linked. A pair renamed and rewritten in one commit is linked when definitions
   already linked for certain stopped using the old name and now use the new one, and
   the two still score at least a floor far under pass 3's threshold. A pair pass 3
   cannot score (a tiny definition) is never linked by it, whatever the votes (amendment,
   section 14 of that design). Every link is a guess, at a score of at least the floor,
   supplies no rename, and changes no other link.

**Containers are matched by their members, never by their shell** (amended in part 2).
A container's `shape` covers its shell and counts its members without naming them (5.2),
so two unrelated one-method classes on the same base share one. For a file, a class, or
any other container that has members:

- pass 1 uses the `tree` hash, which covers the members;
- pass 2 requires equality all the way down under the renames;
- pass 3 scores by overlap: the direct members the two share, divided by the number
  either has. They match at one half or more, as a guess. A member that is itself a
  container counts as shared only when equal all the way down, and the shared members
  together must be above the minimum size;
- a last pass follows the members: a container still unmatched continues into the one
  that received at least half of its members in the earlier passes, as a guess. This is
  what follows a file whose only class was renamed and edited in the same commit.

Members of a container matched as a guess are carried as guesses with its score. A
container that follows its members scores no higher than the lowest guess among the
member links it counted (final review).

Rules that keep matching honest and deterministic:

- When several candidates tie, prefer the same name, then the same file, then the
  lexically nearest path. Remaining ties break on address order.
- A definition that still exists is never the source of a move. If a new definition
  equals a surviving one, the new one is `created` with `copied from`. The surviving one
  is looked for in the files the commit touched and, through the store, in the files it
  did not (part 2), since a copy's original is usually in an untouched file. A file can
  be a copy of a file (`cp a.py b.py`); a tiny file never is.
- Equal `shape` alone does not link two tiny definitions across both a rename and a
  move. Below a minimum size (the builder tunes it on the labelled set) such a pair
  needs the same name or the same file. The name is the full name within the file,
  so a trivial `__init__` does not link two unrelated classes.
- When a container is renamed or moved, its members follow as `moved with parent`.

The similarity measure, the threshold and the minimum size are the builder's calls, under
the acceptance bar in section 11. Their final values, after tuning on the tuning half of
the labelled facts (part 2): minimum size 8 items, similarity threshold 0.55, skeleton
floor 0.8, container member overlap 0.5. The two constants of the last pass that follows
what the users of a name did (`docs/design/2026-11-16-matcher-reference-evidence.md`),
the floor at which it may link a scored pair, 0.25, and the most name pairs one witness
may vote for, 4, were set on the tuning half only, and are frozen.

The similarity pass keeps the 64 best candidates of each definition, old or new, so its
memory grows with the number of definitions and not with its square (final review). A
pair is kept when either end keeps it. The links are the same as without the bound
unless more than 64 definitions on each side of a commit all resemble one another at or
above the threshold; there, a definition may take another guess (possibly at a lower
score than its likeness deserves) or be left created and deleted, and the file that held
them may lose its own link. The result depends only on scores and candidate order.

**Renames come only from certain links** (part 2). A link made as a guess never supplies a
rename, in indexing or in the diff: otherwise a change elsewhere could be explained away as
"references updated" on the strength of a guess.

**Merges** (settled in part 2). A commit is matched against its first parent. At a merge:

- a file equal to another parent's takes that parent's state, and a definition whose
  address a parent already holds continues that parent's lineage;
- an event says only what no parent already says: a move is not repeated when a parent
  holds the lineage at that address, nor a content change when a parent holds it with that
  content. A merge that takes one side's version therefore records nothing;
- the first parent's holder keeps a lineage; anything else that would take the same
  lineage is `created`;
- a lineage a parent holds and the merge does not carry gets `deleted`, unless that
  parent's side already recorded it;
- `reordered` at a merge is decided from the order each parent has, not from the match
  against the first parent alone (final review, second round). A container is `reordered`
  when its members' order differs from some parent's order of the members the two share
  (or the match against the first parent found its members reordered), unless one parent,
  by itself, holds every member the merge did not create, directly inside the same
  container, in the merge's order. Every parent that holds the container is asked, and
  each is judged alone and against every such member, whichever parent a member came
  from and however many parents the merge has. A merge that takes a reorder from one
  side and a new member from another therefore repeats the branch's `reordered`: a
  repeated event is accepted, a lost one is not.

## 7. Semantic diff

`montjoie diff A B` compares two commits. It first indexes the history reachable from
both. Pairing is then always the same two steps, so the answer depends only on the
history: definitions at `A` and `B` in the same lineage are paired; then the matching
passes of section 6.3 run between the two trees over what is left unpaired, with the
rename map taken from the pairs so far. The second step is what pairs a function that was
deleted and later restored. Each pair, and each unpaired definition, lands in exactly one
category:

| Category | Rule | Shown by default |
|---|---|---|
| added, removed | unpaired | yes |
| changed in meaning | `shape` differs after the rename map is applied; sub-labelled `body changed` or `identifiers changed: a -> b`; says where it was when its address differs | yes |
| reordered | a container whose continuing members are in a different order; says where it was when its address differs | yes |
| changed through a dependency | `shape` equal or references updated, `meaning` differs | yes, grouped by cause |
| moved or renamed | address differs and it is not merely carried by its container; content identical, or marked `references updated` when it differs only by renamed names | yes |
| references updated only | address unchanged (or carried); differs only by renamed names | count; an entry whose pairing rests on a guess is always listed, with its score |
| formatting, comments and docs only | blob differs, nothing above applies | count of files only |

An address change and a content change are separate facts, and no entry hides either
(amended in part 2: the first table gave each pair one category, which could hide a rename
behind "reordered"). A container that only gained or lost members is not "changed"; its
new or removed members are listed themselves. Any entry that rests on a guess carries its
score.

Two corrections from the final review of part 2. A definition is carried by its
container only when its own name is the same at both ends: a method renamed inside a
file that moved is listed itself. And "references updated only" is a list of entries,
each with its `guess`, not a list of addresses: a pairing made as a guess is never
folded into a bare count.

Only the files that differ between the two commits take part. A definition whose
lineage went between a file that changed and one that is byte-identical at both ends is
therefore reported as removed (or added), not moved.

"Changed through a dependency" needs the dependency half at both commits. Its entries are
grouped by root cause: the nearest directly changed definitions they depend on, each with
the number of definitions affected and how many are direct. When the dependency half is
unavailable for either commit, the diff prints the syntactic categories and one line
saying why the rest is missing. It never fails for that reason.

## 8. The dependency half

For a commit the user asks about (each end of a `diff`, or `--deps` on `index`), the
engine:

1. exports that commit's tree to a cache directory, never touching the working tree;
2. runs the language's indexer there, for Python `scip-python`, which writes a SCIP index;
3. maps every occurrence in the index to the definition whose range contains it, and
   keeps those whose target is itself a definition, giving `references` edges from
   definition to definition, and to outside symbols;
4. computes `meaning` hashes over that graph;
5. stores the edges and hashes keyed by the commit's root tree id together with the
   indexer's name, version and mode, so two commits with the same tree share them and
   nothing runs twice.

**What counts as a dependency.** Only a reference whose target is a definition in the
sense of 5.1. In Python that includes module-level constants, which `tags.scm` captures,
so a function that reads a module's `logger` depends on that constant and not on the
module's imports. A reference to something inside a definition that is not one itself (an
instance attribute set in `__init__`, a class-level attribute, another function's
parameter) stays as text and adds no dependency. *Reason:* otherwise every method that
reads `self.x` would change whenever `__init__` did, and the category would be noise.
The `meaning` input is versioned like the other hashes, so this rule can change later.

**Isolation.** The indexer runs with no third-party packages visible and with the
standard library's version stripped from symbols, so its output is a function of the tree
and the indexer version alone. That is why outside symbols carry no version in `meaning`
(5.3). An explicit `--env PATH` may point the indexer at a prepared environment for
better resolution; results from it are cached under a key that includes a fingerprint of
that environment, and the output marks them as environment-dependent.

**Cycles.** Mutually recursive definitions are hashed as one unit, as Unison does: the
strongly connected components of the reference graph are found, each member is hashed
with references to its fellow members replaced by a placeholder, the members are ordered
by that hash, and each member's `meaning` is the component's hash plus its position.

**Containers.** A reference to a class depends on the class's own `meaning`, which covers
its shell (5.2), not on every method. A language rule may add implied members; for Python
a reference that calls a class also depends on its `__init__` and `__new__`. A reference
the indexer resolves to a specific method depends on that method.

**Unresolved references** to names the repository's own imports should explain stay as
text in the `meaning` input, and the definition is flagged `partial`. MEASURED
(`docs/spikes/2026-11-14-engine-m1.md`): `scip-python` 0.6.8 resolves references between
a repository's own files when the third-party dependencies are not installed. On httpx
0.23.0, 0.25.0 and 0.28.1, run in an empty venv with `--environment` pointing at a file
containing `[]`, it found every in-repository reference the run with dependencies found
(recall 1.0000 on all three; 10267, 10905 and 10961 references), took 5 to 7 seconds,
and two runs from the same path were byte-identical. Standard-library symbols carry the
version string `3.11` whatever the host Python. The index records its `project_root`, so
the indexer must run at a stable path.

**The indexer is an outside tool.** `scip-python` (MIT, an npm package) must already be
on the PATH or named in configuration. The engine does not install it and does not call
`npx`. If it is missing, or fails on a commit, syntactic answers are still given with a
note. `montjoie doctor` reports whether it was found.

The in-memory graph for these steps (strongly connected components, reverse
reachability for "affected by") is the first use of in-process graph algorithms, and the
start of plan section 7.3's list.

## 9. Languages as data

Each language is a directory of data:

- `language.toml`: file globs, ignored folders, the grammar and its revision, the node
  kinds that are comments, identifiers and containers, the field that holds a
  definition's own name, the normalisation rules of 5.4, and the indexer command if there
  is one.
- `tags.scm`: what counts as a definition.

`tags.scm` for Python and Haskell is copied from Olifant's `library/queries/` (Apache-2.0)
with a `SOURCES` note naming the Olifant commit, and the grammar revisions follow the
ones Olifant pins where the published crates allow. Sharing one copy between the two
engines is the aim, but it means changing Olifant, so it is out of this milestone.

Grammars are compiled into the binary from the `tree-sitter-python` and
`tree-sitter-haskell` crates. Loading grammars at run time, as Olifant does, is deferred.

**How strict "data" is.** The core has a fixed set of generic rule kinds written in
Rust (drop a node kind, drop a first-statement string, unwrap a single-child node, merge
adjacent definitions of one name, add implied members to a reference), and
`language.toml` selects and parameterises them. A rule kind is named for what it does,
never for a language, and the core never tests which language it is handling. A new
language may need a new rule kind; that is acceptable when the kind is generic. Rules
written entirely as queries are not required.

The Haskell support is the check on this: it is added after Python works, and anything
it forces into the core that is not a generic rule kind is treated as a design fault to
fix.

## 10. Commands, store and layout

### 10.1 Commands

| Command | What it does |
|---|---|
| `montjoie index [REV...] [--deps]` | Index the history reachable from the given revisions (default `HEAD`). Incremental. `--deps` also runs the dependency half for those revisions |
| `montjoie lineage ADDRESS [--at REV] [--all]` | The events of one definition, oldest first. A bare name works when it is unambiguous; otherwise the candidates are listed |
| `montjoie diff A [B] [--all] [--no-deps]` | Semantic diff. `B` defaults to `HEAD` |
| `montjoie defs [PATH] [--at REV]` | List definitions with their kinds and hashes |
| `montjoie show ADDRESS-OR-HASH [--at REV]` | One definition: hashes, lineage id, flags, its normalised form, and its references when known |
| `montjoie dupes [PATH] [--at REV]` | Groups of definitions with equal `tree` (so a class is a copy only if its members are), above the minimum size, counting a definition's size with everything inside it |
| `montjoie doctor` | The repository, the store's state and schema version, and each language's indexer |

`lineage`, `diff`, `defs`, `show` and `dupes` index whatever history they need first,
with progress on stderr. Every command takes `--json`. The JSON shapes are documented in
the repository and are the contract for tools and agents; the human output is not meant
to be parsed. Dates are the commit's author date; JSON carries the full timestamp and
commit id.

### 10.2 Store

One SQLite file per repository, at `montjoie/store.db` inside the repository's git
common directory, so it is never committed and is shared by worktrees. `--store` moves
it.

**The store is a cache.** Everything in it can be rebuilt from git and the indexers, so a
schema change rebuilds it and deleting it costs only time. All access goes through one
storage interface, so the engine that replaces SQLite later changes one module.

It holds, logically:

- per blob: its definitions, with address parts, kind, byte range, `shape`, `skeleton`
  and flags;
- per lineage: its events;
- per indexed tree: `references` edges and `meaning` hashes;
- bookkeeping: schema version, each language's normalisation version and the
  fingerprint of its data files, which commits are processed.

The physical schema is the builder's. It is documented, with no promise of stability yet.
`docs/store.md` (part 2) says what the store holds and the three things that make it
rebuild: a schema or normalisation version; the lineage parameters (the matcher's
constants, the file-size limit, the ignore set, each language's data files, and an
events version raised by any change that can alter a stored event, now 5 for pass 4 of
section 6.3); and a shallow clone that was deepened. A change to a language's data
files, with or without a new normalisation version, also drops that language's
cached definitions (and with them every lineage) when the store is opened, so no
command reads definitions extracted under the old files (final review, second round).

### 10.3 Repository layout and tooling

A Cargo workspace in this repository, Rust stable pinned by `rust-toolchain.toml`,
edition 2024. The split into crates is the builder's, along these seams, each usable and
testable alone:

- languages: grammar loading, `tags.scm`, normalisation, the two syntactic hashes;
- store: the storage interface and its SQLite implementation;
- history: the git walk and lineage matching;
- dependencies: running an indexer, reading SCIP, `meaning` hashes, graph algorithms;
- the command-line program.

Working set of libraries: `tree-sitter`, `gix` for git, `rusqlite` with bundled SQLite,
`blake3`, `petgraph`, `scip`, `rayon`. CI on GitHub Actions runs format, clippy with
warnings as errors, and tests. Crates are marked `publish = false`; the licence is an
open decision (section 13).

## 11. Testing and acceptance

**Scripted histories.** Tests build small git repositories from a script (write, commit,
rename, move, edit, branch, merge) and compare lineage and diff output to golden files.
Each rule in section 6.3 has at least one history that exercises it, including the ties,
the copy rule, the tiny-definition rule and merges.

**Property tests.**

- Formatter invariance: running `ruff format` or `black` on Python, and `ormolu` or
  `fourmolu` on Haskell, over corpus files changes no hash, except for the known
  differences section 5.4 describes, which are pinned by an exact expected list.
- Mutation sensitivity: changing an operator, a literal, a called name or a keyword in a
  definition changes its `shape`.
- Rename: mechanically renaming a definition and its references is reported as a rename
  plus references updated, with nothing changed in meaning. The same holds for moving a
  module and updating its importers.
- Determinism: indexing twice, and with one thread and many, gives byte-identical JSON.

**Real histories.** Two corpora, both public, cloned in CI at pinned commits in a job of
their own. Each has a set of about thirty lineage facts. The builder drafts the facts
from `git log` and `git show` before writing the matcher, each citing the commit that
proves it; the owner reviews the list. Half of each set is used to tune the thresholds
and the other half is held out, and the acceptance bar is measured on the held-out half.
The corpora:

- Olifant, for Haskell. It must find `Server/Draft.hs` continuing as `Server/Conjure.hs`,
  `BlockJev` to `BlockDecide` to `Order`, and the deletion of the magic circle.
- `encode/httpx`, for Python: public, Python 3 throughout, with several large
  reorganisations. This choice is the designer's call.

**Acceptance bar.**

1. On the held-out half of both labelled sets, at least 90 percent of facts are reported
   correctly, and no incorrect link is reported without the guess label.

   MEASURED (part 2, `labelled_facts_hold`, similarity threshold 0.55, engine commit
   `25e2f01`; the same at `26c39b2`, before the two fix rounds): held-out httpx
   13/15 (0.867), Olifant 14/16 (0.875); tuning half httpx 14/15 (0.933), Olifant 16/16.
   No incorrect link without the guess label: met (0). 90 percent on the held-out half:
   **not met**. The four held-out facts missed, each a link the engine did not make:
   - httpx a7092af `percent_encode` -> `PERCENT`: similarity 0.512, under the threshold;
   - httpx 910aa90 `RedirectBodyUnavailable` -> `RequestBodyUnavailable`: both size 4,
     under the minimum size, so never scored (similarity 0.0);
   - Olifant 64ddfb2 `nameIs` -> `nameMatcher`: similarity 0.218, body rewritten;
   - Olifant 4d4869f `unitHeader` -> `ownerHeader`: similarity 0.541, under the threshold.

   MEASURED again (16 November, `labelled_facts_hold`, engine frozen at `f41c379` with
   the last pass of section 6.3; design
   `docs/design/2026-11-16-matcher-reference-evidence.md`). The facts above had all been
   seen by then, so fresh ones were written blind from held-out commits, 40 for httpx
   and 39 for Olifant, and judged once: httpx 36/40 (0.900), Olifant 36/39 (0.923). No
   fact wrong, and no link without the guess label: met. 90 percent: **met** in both, in
   each by the smallest margin. The engine without the last pass gets 35/40 and 35/39 on
   the same facts. Every miss is a definition renamed or moved and edited in one commit
   (16 of 23 of those are followed). Of the links the pass adds in held-out commits, 9
   were judged right, none wrong, 2 unclear; one of the 9 was a link already known from
   the earlier facts, and each corpus has fewer than ten. The whole account is
   `docs/plans/2026-11-16-matcher-reference-evidence-outcome.md`.
2. All property tests pass.
3. Olifant's full history indexes syntactically in under two minutes on a laptop, an
   index with nothing new takes under a second, and `lineage` answers in under 200 ms once
   indexed.

   MEASURED for the full history (release build, Apple silicon laptop, M1 Max, 8 threads;
   the binary end to end including process start; cold is `index` into an empty store,
   warm a second `index` on the same store; `lineage --json` at the pinned commit for 50
   fixed definitions; part 2, `report_history_timings` run alone, engine commit
   `25e2f01`): Olifant, 1,038 commits, 11,513 events, cold 44.9 s, warm 0.046 s, `lineage`
   median 76 ms (max 81 ms); httpx at tag 0.28.1, 1,499 commits, 15,645 events, cold
   14.4 s, warm 0.050 s, `lineage` median 76 ms (max 95 ms). All three targets are met.
   (Before the final fix wave, at `26c39b2`: 47.8 s and 17.9 s cold, 15,646 events on
   httpx; the one event fewer is a `reordered` that a merge repeated.)

   MEASURED for one tree, not full history (release build, Apple silicon laptop, M1 Max,
   8 threads; `defs --json` end to end including process start; cold is an empty store,
   warm a second run on the same store; Task 10, `report_timings`): httpx at tag 0.28.1,
   1,304 definitions, cold 0.30 s, warm 0.045 s; Olifant at the pinned commit, 4,092
   definitions (2,995 Haskell, 1 partial), cold 0.4 to 0.5 s, warm 0.07 s.
4. `montjoie diff` between two httpx releases shows "changed through a dependency"
   grouped by cause, with the dependency half run on bare checkouts.

   MEASURED (part 3, 17 November, `scip-python` 0.6.8; design
   `docs/design/2026-11-17-engine-m1-part3-dependency-half.md`): `montjoie diff 0.27.0
   0.28.1` on a bare clone of httpx lists 616 of 1,304 definitions as changed through a
   dependency, 491 under 39 causes (the largest `Request.__init__`, 286) and 125 with no
   cause found, 124 of which have a name the indexer resolves at one release and not at
   the other. **Met**, with that caveat: the indexer points every name a package
   re-exports through a star import at one definition of the module it comes from, and
   the engine does not trust such a reference. The edges themselves were measured by
   reading: 54 of 60 blind facts found (0.900) and 0 of 100 sampled edges wrong. The
   whole account is `docs/plans/2026-11-17-engine-m1-part3-outcome.md`.
5. Haskell support landed with no test of the language's name in the core, and with
   every rule kind it added named generically (section 9).

## 12. Risks and the spike that comes first

| Risk | What happens if it bites | Answer |
|---|---|---|
| `scip-python` needs installed dependencies or a matching Python to resolve in-repository references (the ASSUMPTION in section 8) | The isolated dependency half misses edges | Spike first: on three httpx commits a year apart, run it isolated on a bare export and again with the project's dependencies installed. It passes if the isolated run finds at least 95 percent of the definition-to-definition edges the installed run finds. If it fails, `--env` becomes the required way to run the dependency half, criterion 4 is met with a prepared environment, and its output is marked environment-dependent. If that fails too, stop and bring it to the owner. **Spike result (2026-11-14): passed, recall 1.0000 on all three tags; the isolated answer applies and `--env` stays optional** |
| `tree-sitter-haskell` struggles with CPP, Template Haskell or layout | Many `partial` definitions in Olifant | Measure the `partial` rate on Olifant in the spike; above 5 percent, raise it before going on. **Spike result (2026-11-14): passed, 0 of 6951 declarations had a parse error (0.00%); `tree-sitter-haskell` 0.24.1 loads under `tree-sitter` 0.27** |
| Trivial definitions collide on `shape` | Wrong rename links | The minimum-size rule, and labelled facts that include tiny definitions |
| Merge-heavy history | Slow walk, or events attributed to merges | Scripted merge histories; the Olifant corpus |
| Normalisation rule merges two different behaviours | The anti-goal in section 4 | Mutation-sensitivity property test; every rule has a test for what it must keep apart |

The implementation plan starts with the spike, and its findings are written into this
document before the rest is built.

## 13. Approaches considered

**A. Syntactic hashes everywhere, the indexer on demand. Chosen.** Every commit is hashed
with tree-sitter alone; the dependency half runs only on commits someone asks about and
is cached. It proves the idea soonest, gets Haskell almost free, and leaves room for B.
The cost is that "changed through a dependency" is not precomputed across all history.

**B. Our own name resolver at every commit.** Per-language import and scope rules inside
the engine, so dependency edges exist everywhere with no outside tool. Name resolution is
the hard part of a compiler, method calls need types that rules cannot give, and the one
library that did this, GitHub's stack-graphs, was archived in September 2025 and has no
Haskell rules. It can be added later as a middle tier between syntactic and
indexer-confirmed edges.

**C. The indexer at every commit.** The most exact, at minutes per commit over thousands
of commits, with old commits often breaking current indexers. Ruled out.

Within A, three further calls are the designer's and not yet confirmed by the owner:

- **SQLite for this milestone**, behind an interface. It is inspectable with SQL today,
  which stands in for the query language until that is built.
- **Identifiers are kept in `shape`, and locals are not canonicalised syntactically.**
  Telling a local from a global needs scope rules per language, and a mistake there would
  report a real change as "same content". The `skeleton` hash and the
  `identifiers changed: a -> b` label give most of the benefit safely; `meaning`
  canonicalises locals exactly, using the indexer.
- **Olifant's address form**, `path:Unit`, in place of the plan's `path#qualifiedName`,
  because Montjoie will draw Olifant's plans, which already use it.
- **The indexer runs isolated**, so outside packages carry no version and upgrading one
  is not a change in meaning yet. Determinism across machines was judged worth more in
  this milestone.
- **Only references to definitions are dependencies** (section 8).
- **Module moves are covered by the rename map** (section 6.3), because moving a file is
  the most common refactor and Haskell has no dependency half to fall back on.

## 14. Open decisions

Raised by the build of part 1 (see `docs/plans/2026-11-14-engine-m1-part1-outcome.md`):

- **Reordering definitions changes no hash.** Holes carry no name and nothing records
  the order of a container's members (5.2), so swapping two decorated functions, or
  moving a class above its base, changes no hash, though in Python it can change
  behaviour. **Decided, 14 November 2026:** the hashes stay as they are, and part 2
  reports a "reordered within container" event from the source order the store already
  keeps, as its own diff category, shown by default.
- **Hostile input.** A crafted file within the 1 MB limit can take a quarter of an hour
  to analyse. A limit by wall-clock time would make output depend on the machine. The
  candidate design is a per-file budget that fails the command naming the file, with a
  way to exclude files.
- **Pragmas and fixity declarations** (Haskell) hash into the module, and a pragma
  between a signature and its equations splits the definition. Attaching them needs a
  generic mechanism.

- The licence. Olifant is Apache-2.0; nothing is published until this is settled.
- Whether language data moves to a place Olifant and Montjoie both read. Decide after
  this milestone, with what Haskell support taught.

## 15. Part 4: what the tests cover, and what is duplicated

Agreed as a goal on 14 November 2026, after part 1 was run on a real Django project. It
follows part 3, because it reads the reference graph part 3 builds. It is not designed
yet; this section fixes what it is for, so parts 2 and 3 leave room for it.

### 15.1 Tests

Three questions, none of which a hash answers. All three are answered from edges:

- **Coverage: what does each test reach?** A `covers` edge runs from a test to every
  definition reachable from it through part 3's `references` edges. From those the engine
  reports, without running anything, the definitions no test reaches and how many tests
  reach each one. Reach is an upper bound: reaching code is not executing it.
- **Overlap: which tests cover the same ground?** Each test has a set of definitions it
  reaches. Tests whose sets are equal, or contained in another's, are reported, with the
  code that many tests reach and the code that only one does.
- **Affected tests: what does this change touch?** Given a diff from parts 2 and 3, the
  tests whose reach includes a changed definition. The same rule gives caching: a test's
  result stands until the `meaning` of the test, or of anything it reaches, changes.

What part 4 must settle:

- **What a test is.** Language data, not code: file globs, name prefixes and base classes
  (plan section 6.4's test conventions).
- **Reach through a framework.** A test that requests a URL reaches that URL's view only
  if the engine knows the route. That needs a framework adapter in the sense of plan
  section 5.2 (`declares-route`, `requests`).
- **Confirmation from a real run.** Per-test coverage data, where a project has it, turns
  a reached definition into an executed one (plan section 15: conventions at confidence
  0.6, a coverage report at 1.0).
- **Quality.** Whether a test that reaches a definition checks anything about it is
  answered by mutation testing, which Olifant has. The engine's part is to say which
  tests to run for a mutated definition. How far part 4 goes here is open.

### 15.2 Duplication

Part 2's `dupes` already lists exact copies: definitions with equal `tree` (the same
code all the way down, members included) and the same kind. Part 4 adds what that does not cover:

- **Near copies.** Definitions with equal `skeleton` and different `shape` are the same
  code under different names. A further fingerprint with literals abstracted as well
  would catch copies that differ in a constant. Whether that is a fourth stored hash is
  part 4's to decide; it changes no existing hash.
- **Families, not pairs.** Copies grouped into families, each with its members, its size
  and the lines it accounts for, ordered by lines duplicated, so the report says "these
  fourteen modules share this helper" and not a list of pairs.
- **Tests kept apart.** Duplication is reported separately for tests and for other code,
  since a repeated three-line test is usually intended and a repeated function is not.

MEASURED on the Django project that prompted this (582 files, 7,974 definitions): of
2,933 functions outside tests, 309 are exact copies of another, in 69 families, and 406
share a `skeleton` with another, in 100 families. Of 1,693 test functions, 7 are exact
copies and 14 share a `skeleton`.

### 15.3 What parts 2 and 3 must leave room for

- **A hash of a container with its members** (part 2). A container's `shape` covers its
  shell only, so 57 test classes that subclass one base and hold one method share a
  `shape`. A second hash over the shell and its members' hashes identifies a class by
  everything in it, and answers "has anything under this changed?" in one comparison.
- **Edges stored per indexed tree, queryable by target** (part 3), so reach can be
  walked backwards from a definition to the tests that reach it.
- **A definition's size** stored with it (part 2), so families can be weighed by lines.

## 16. After this milestone

Not commitments; the order is to be agreed. A live graph over the working tree with
incremental updates. A first query layer, then Datalog. Many repositories in one store
and structural comparison by `skeleton`. The city, drawn from the engine. Olifant asking
the engine graph questions, as plan section 32.6 describes.
