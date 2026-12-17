# Leyline: the plan, version 2

A code navigator built into our editor. The codebase is read into a graph of symbols and
edges, drawn as a zoomable 2.5D city, and kept live as you type. You navigate by zooming
instead of by file tree. Zoomed all the way out you see the stack. Zoomed all the way in
you are in the editor. The same graph feeds a continuous AI reviewer, team plans drawn as
ghost buildings, and conventions the city can check.

The name follows Durandal (Roland's sword) and Olifant (his horn): a *montjoie* is the
cairn of stones that marks the road and tells a traveller where they are, and it was
Charlemagne's rallying cry. The horn calls, the sword acts, the cairn shows the way.
The project was named Montjoie until December 2026; it is now Leyline.

**Note, 16 December 2026.** The engine came first: what this plan calls the analyzer and
the store was built as a command line engine that answers questions about definitions
and their history, and the city was left until the engine could feed it. The city now
arrives as `docs/design/2026-12-09-city-of-a-change.md` has it: `leyline city` draws
one change between two revisions as a read-only map in a browser page, sized and
placed by the definitions themselves, with what the change reaches lit on request. The
tiers, lenses, navigation and rendering of sections 9 to 14 are not built; they stand as
written, for the day the city grows past one change. The rest of this document is left
as it was.

Written 2026-10-08 for the team. Replaces the 2026-10-07 plan. This
version is long on purpose. Every decision carries its reasoning so that either track can
act on it without a follow-up conversation, and so that when a decision turns out wrong we
know which assumption failed. It was reviewed twice before release: once by a reader
asked to find every place an engineer would have to stop and ask, and once by a reader
asked to find every topic from the design discussions that was missing or every item from
the first plan that was dropped without explanation. Both sets of findings are folded in.

---

## 0. How to read this document

Sections 1 to 4 say what we are building and why the first plan changed. Sections 5 to 8
are the model, the analyzer, the store, and the layout: the plumbing track's spec.
Sections 9 to 14 are the city, lenses, navigation, visual language, rendering, and the
query bar: the design track's spec plus the query bar. Sections 15 to 18 are tests,
attached nodes, AI, and the review loop. Sections 19 to 22 are the server contract,
performance, privacy, and licensing. Sections 23 to 28 are repository layout, phases,
acceptance, the demo repo, division of labor, and risks. Section 32 is the integration
with Olifant and Durandal, the existing engine and editor, and overrides earlier sections
where they conflict. Section 33 walks the city as it would look on Olifant's own
repository, the first real demo. Section 29 is open decisions with
the defaults we will use unless someone objects, section 30 is a glossary, and section 31
describes the deferred ops view.

Where a number appears it is marked as one of: MEASURED (we ran it), REPORTED (someone
else published it, source given), DERIVED (arithmetic from reported numbers and stated
assumptions), or ESTIMATE (our reasoning from component behavior, to be replaced by a
measurement in the phase that produces it).

Where this document says "the first plan" it means the 2026-10-07 document. Section 3
and section 4 explain every change of principle. Section 31 lists what was deferred.
Appendix A lists every item of the first plan that is not carried forward, with the
reason.

---

## 1. What we are building

A navigator for an editor we are building ourselves. Four things, in priority order.

1. **Navigate by zooming instead of by file tree.** The repository is a city. You scroll
   to zoom, click to focus, and the deepest zoom level is the real editor buffer. The file
   explorer goes away.
2. **Relationships derived from the code.** Every road and edge comes from the code's own
   structure, resolved by the language's own tooling, never hand drawn. Connections between
   parts of the codebase are visible as geometry.
3. **Very fast codebase queries.** "What touches this table", "what breaks if I rename
   this", "what has no tests", answered in milliseconds from an in-memory graph and drawn
   on the map.
4. **A substrate for continuous AI review.** The same graph gives an AI reviewer exactly
   the context it needs for the function you just finished, so review happens every time a
   unit of work reaches a stable state rather than at pull-request time.

Two things ride on top of those four and are first-class in the design even though they
ship later: team plans visible as ghost geometry after a pull, and conventions as nodes in
the graph that both the city and the reviewer can check.

**Read section 32 first if you work on Olifant or Durandal.** It was written after
reading both repositories and it overrides the editor and conventions assumptions in
sections 11.5, 16.3, 23, 26, and 29.

## 2. What we are not building

- **Not an observability dashboard.** The first plan's center of gravity was production
  traffic lighting up a city. That is deferred to an ops view (section 31). The reasoning
  is in section 4.7.
- **Not a VS Code extension.** Zooming into a floor becomes the editor. That interaction
  is the product, and it cannot be built inside another editor's shell. The buffer
  protocol stays public (section 19.7) so other tools and agents can feed edits in.
- **Not a code generator.** The AI roles judge, review, and propose. Code generation by an
  agent goes through the same buffer path as a human and is not special.
- **Not a server product.** Everything runs on the developer's machine. Git is the sync
  layer for anything shared.

## 3. Principles, each with its reason

1. **Local first, nothing leaves by default.** Point at a folder and the full city, every
   deterministic check, every convention query, and type diagnostics work offline. Anything
   that sends code to a model is opt-in per repository, logged, and can be bound to a local
   model. No AI role is bound to any provider until a person binds it. *Reason:* the tools
   that required uploading code (CodeSee) died; the ones that stayed local (CodeCharta,
   ExplorViz) survived. Commercial customers will ask where their code goes on the first
   call. *Change from the first plan:* that plan also promised "no build setup". We keep
   "no build configuration to write", but trustworthy cross-file edges need the project's
   dependencies installed (section 6.8). Without them the city still works at the
   syntactic tier and says so.
2. **Deterministic substrate, AI as a consumer.** Every node, edge, label, and position is
   derived without a model, so the same repo gives the same city every time. AI roles read
   the graph through a documented API and write back only as findings, annotations, and
   proposals. *Reason:* the first plan said "no AI dependency" to protect determinism. That
   protection is still right. The reviewer and the assistant are consumers of a stable
   graph, which is both the safe way to add AI and the only way to make its output
   checkable against something. *Change from the first plan:* that plan said "we never go
   back to the text to answer anything". The city still never does. The reviewer does,
   because a model judging a regression needs the function body; the graph decides which
   few thousand characters of text it gets.
3. **The graph is the core.** The city, go-to-definition, the query bar, the reviewer, plan
   mode, and the coverage lens are all views of the same graph. *Reason:* one source of
   truth means one incremental update path and no drift between what the map shows and
   what the reviewer sees.
4. **Layout is incremental, never surprising.** A new node is inserted into reserved slack
   inside its parent without moving siblings. A full reflow is an explicit user action with
   an animated diff. Live data changes color, heat, and effects. It never moves buildings.
   *Reason:* the first plan's "layout once" was right for a dashboard and wrong for an
   editor where files appear every few minutes. Squarified treemaps reflow siblings on
   every insertion (REPORTED, Vernier and Telea, VISSOFT 2018). People must recognize the
   city tomorrow, so stability under edits is a hard requirement.
5. **Trustworthy edges or honest edges.** Cross-file edges come from the language's own
   engine. When that engine is unavailable the city says so and shows the syntactic tier.
   *Reason:* section 4.2. A blast-radius answer that is 40 percent wrong is worse than no
   answer, because people act on it.
6. **Every layer and every effect answers a question.** *Reason:* unchanged from the first
   plan. Pretty cities with no question are abandoned within a year.
7. **Nothing is always on.** Language servers start when their language is present and
   stop when idle. The map renders on demand when nothing moves. Models run when a role is
   bound and an event fires. *Reason:* section 20. This is what makes the whole thing fit
   on an ordinary laptop.

## 4. Why the plan changed: the research that drove it

Three independent reviews were run on the first plan, each with web research. The
findings below are the ones that changed a decision.

### 4.1 A 3D code city is a comprehension tool, not a navigator

The evidence for code cities is for analyst tasks. Wettel's controlled experiment showed
CodeCity beating Eclipse plus Excel on questions like "find the biggest, most coupled
classes" (REPORTED, ICSE 2011). Merino's survey of 3D software visualization lists the
recurring unsolved problems as navigation, occlusion, selection, and text readability
(REPORTED, VISSOFT 2018). The 2D-versus-3D literature finds combined or 2D displays match
or beat 3D for most tasks (REPORTED, Tory et al., TVCG 2006). ExplorViz's own 2025
semantic-zoom study, which the first plan cited, reported inconclusive productivity gains
and seven of sixteen participants not noticing the height changes (REPORTED, arXiv
2510.00003). Every editor that shipped a map in 2024 to 2026 chose 2D: Haystack and Code
Bubbles use an infinite canvas with code editable in place, and Windsurf Codemaps are
per-task structured maps. Sourcetrail, which developers genuinely loved for navigation,
was a 2D graph linked to a code pane and closed for lack of paying users, not for the
compile-configuration reason the first plan gave.

**Decision: 2.5D.** A nested treemap viewed top-down with buildings extruded for height.
From above it reads as a clean 2D map with shading for height. Hold a key to tilt and you
have the city. Free fly and rotation are a mode, not the default (section 11.4). This
keeps the third encoding channel (height) and the memorable look while never making text
or editing depend on the camera.

### 4.2 Syntax is not semantics

Tree-sitter gives you a syntax tree, not name binding. "Who calls `save`" from syntax
alone collapses to name matching, and methods on `this` or `self`, interfaces, dependency
injection, decorators, re-exports, and barrel files all produce false or missing edges.
Sourcegraph ranks its tree-sitter "syntactic" navigation explicitly below precise
indexing and uses it only as a fallback (REPORTED, Sourcegraph docs). Static call-graph
tools that are far stronger than name matching still fall to a precision of 0.19 (PyCG)
and 0.35 (Jarvis) on real Python applications (REPORTED, arXiv 2305.05949). GitHub's
stack-graphs, the most serious attempt at real resolution on top of tree-sitter, was
reported archived in September 2025; nothing here depends on it.

**Decision: two analyzer tiers.** Tree-sitter for structure and instant per-keystroke
updates. The language's own server (tsserver, Pyright) for cross-file edges, debounced.
Section 6. The first plan worried that tree-sitter in WebAssembly would be slow on big
repos; parsing is not the bottleneck, cross-file resolution is, so we use the WebAssembly
build for portability and revisit only if Phase 1 measurements say otherwise.

### 4.3 Louvain districts move under edits

Seeding the random generator makes a single run reproducible. It does not make the
result stable when one import is added: Louvain is greedy and node-order sensitive, and
can produce disconnected communities, up to 16 percent in the Leiden paper's tests
(REPORTED, Traag et al. 2019). One new import can move a file to another district, which
breaks principle 4.

**Decision: directories are the districts.** Deterministic, and matches the mental model
developers already have. Clustering is a lens that suggests groupings a person can accept
(section 12.4).

### 4.4 Embedded graph databases are the wrong successor

Kuzu was archived in October 2025 and LadybugDB is the active MIT fork (REPORTED). Both
are columnar and optimized for bulk loads; their own guidance positions row-level
`CREATE` and `MERGE` for occasional writes. A per-keystroke workload is the opposite.
SQLite recursive CTEs degrade past two or three hops on dense graphs (REPORTED, SQLite
forum). graphology in memory does breadth-first search at a hundred thousand nodes in
microseconds to low milliseconds (ESTIMATE from adjacency-list behavior; measured in
Phase 2).

**Decision: in-memory hot store, SQLite cold store.** Section 7. The thin wall separates
hot from cold, not vendor from vendor. If a fleet of repositories ever exceeds memory,
the cold store is the path: SQLite holds the union and the hot store loads one
repository's neighborhood on demand. No graph database is planned.

### 4.5 Nobody ships continuous in-editor review, and noise is why

CodeRabbit is pull-request time with a multi-model pipeline that takes minutes
(REPORTED). Cursor's Bugbot averages about 90 seconds per PR review at roughly a dollar
per run, and an in-IDE continuous version is a forum request, not a product (REPORTED,
Cursor blog and forum, mid 2026). Greptile has the highest catch rate and the most false
positives in the same benchmark; more context raises recall and noise together
(REPORTED). Google's machine-generated review comments resolve 7.5 percent of the time
(REPORTED, Google Research). The approaches with published high agreement are the ones
where a deterministic engine finds and the model judges: Semgrep Assistant at 96 percent
agreement on noise filtering, and BugLens raising static-analysis precision from 0.10 to
0.72 by model post-refinement (REPORTED, arXiv 2504.11711).

**Decision: event-driven review with the graph as the gate.** Section 18. A
pull-request bot that is 20 percent noise is tolerable. A twenty-second loop that is 20
percent noise is uninstalled by lunch.

### 4.6 Jev is a judge, not a writer

TypeSafe AI's Jev, released this month, returns typed decisions with probabilities rather
than text: a yes-probability, a choice among up to 255 options, or a score on a 2 to 10
level rubric, evaluated in one pass over a supplied state (REPORTED, InfoQ, October
2026). Input price is $0.042 per million tokens with free output, and latency is 70 to
500 milliseconds (REPORTED). Context limit is reported as both 32k and 64k tokens by
different sources; verify. Its own documentation says to keep counting and arithmetic in
code, that accuracy drops on large noisy state, and that thresholds must be validated on
domain data. Nothing is published about its behavior on source code.

**Decision: Jev fills the judge role (section 17.2), optional and replaceable.** We build
a labeled set from our own repo before trusting any threshold (section 25.3).

### 4.7 The review's recommendation on scope

Half of the first plan's risk lived in Phase 5, production traffic, by the plan's own
description of the route index as "the fiddliest part". None of that serves navigation or
review. The trace machinery is kept for traced test runs (section 15.3) and the ops view
returns later with the plumbing partly built (section 31).

---

## 5. The graph model

### 5.1 Node kinds

| Kind | Source | Region | Notes |
|---|---|---|---|
| workspace | Root folder | main | One per open folder |
| service | Manifests, docker-compose, top-level package boundaries | main | A region on the map. Carries the C4 name "container" as an alias for architects |
| directory | Filesystem | main | Depth 1 under a service is a district, deeper is a block |
| file | Filesystem | main | A building. Has `fileKind` |
| symbol | Analyzer | main | Class, function, method, variable, type, test. Has `symbolKind`, optional `isComponent`, optional `testKind` |
| package | Import resolution to outside the workspace | harbor | One per external package, with optional subpath berths |
| external-service | Manifests, env files, HTTP client literals to hosts outside the workspace | harbor | Third-party APIs, managed queues, hosted databases. Always harbor berths; at tier 0 the harbor is drawn around the workspace |
| route | Framework adapter | main | Attached to its handler symbol |
| topic | Adapter: queue or event topic literal | main | One per topic literal |
| table, column | Schema adapters | warehouse | Phase 9 |
| annotation | Repo files, UI | attached | Section 16.1 |
| finding | Reviewer, type checker, convention checks | attached | Section 16.2 |
| convention | Repo files | attached | Section 16.3 |
| plan | Repo files, UI | attached | Section 16.4 |

There is no `tier` field on a node. Tier is a viewer concept derived from kind and depth
(section 9). `region` says which part of the map a node lives in: `main`, `harbor`,
`warehouse`, or `attached` (drawn on its target, not placed).

Commits are not nodes. Git contributes metrics (`churn90d`, `ageDays`, `owner`) and the
`co-changes` edge, and the code time slider (section 10, Phase 8) reads git directly. The
first plan listed commits as nodes; a hundred thousand commit nodes answer no question the
metrics do not.

### 5.2 Edge kinds

| Kind | From, to | Source | Confidence |
|---|---|---|---|
| contains | parent, child | Filesystem and analyzer | 1.0; held in the store, never serialized, since nodes carry `parent` |
| imports | file, file or package | Semantic tier; syntactic fallback | 1.0 semantic, 0.6 syntactic. Carries `symbols[]`: the imported qualified names, empty for namespace or side-effect imports |
| calls | symbol, symbol | Semantic tier call hierarchy; syntactic name match fallback | 1.0 semantic, 0.3 syntactic |
| references | symbol, symbol | Semantic tier | 1.0 |
| extends, implements | symbol, symbol | Semantic tier | 1.0 |
| renders | symbol with `isComponent`, symbol with `isComponent` | Framework adapter; a JSX element is a call resolved by tsserver | 1.0 |
| provides, consumes | symbol, symbol | Framework adapter: context, hooks, dependency injection | 0.8 |
| declares-route | symbol, route | Framework adapter | 0.9 |
| requests | symbol, route | Adapter: HTTP client call with a literal path, matched to a declared route | 0.7 static, 1.0 observed |
| queries | symbol, table | Static adapter or traced run | 0.7 static, 1.0 observed |
| foreign-key | column, column | Schema adapters | 1.0. Phase 9 |
| shares-state | symbol, symbol | Adapter: same global, store slice, env var, config key | 0.8 |
| publishes, subscribes | symbol, topic | Adapter | 0.8 |
| observed-call | service, service | Traced test runs (Phase 5) and production traces (ops view) | 1.0, with a count as weight |
| covers | symbol with `testKind`, target ref | Test conventions 0.6; coverage report 1.0 | Section 15. Target may be a node or an edge |
| proposes | plan, target ref | Plan file | Status proposed. Target may be a node or an edge |
| attached-to | annotation, finding, convention, plan; target | Files, reviewer | 1.0 |
| co-changes | file, file | Git history: at least 3 shared commits in the last 365 days | Weight is the count |

Edge identity is the triple `(source, target, kind)`. When the semantic tier confirms an
edge the syntactic tier created, it is the same edge with its confidence changed, not a
new edge.

**Edges whose target is an edge.** `covers` and `proposes` may target an edge (an
integration test covers a road; a plan proposes a new road). The target is a tagged
reference, `{node: id}` or `{edge: id}`. The store keeps a side index from edge id to the
tests covering it and the plans proposing it. In the snapshot, each edge record carries
`coverage` and `proposedBy[]` directly, so the viewer never resolves edge-to-edge
references.

Every edge carries `confidence` (0 to 1), `status` (`real` or `proposed`), `weight`
(count for aggregated roads), and the `graphVersion` at which it was last confirmed.

### 5.3 Node properties

- `id`: opaque unsigned 32-bit integer, allocated once, persisted in the cold store, never
  reused, never written to any file that leaves the machine (section 5.4). Provisional ids
  for proposals are negative.
- `parent`: id. `name`, `qualifiedName`, `path`, `range` (byte offsets in the current
  buffer).
- `kind`, `symbolKind` (`class, function, method, variable, type, test`), `isComponent`,
  `testKind` (`unit, integration, e2e`), `lastResult` (`pass, fail, skipped, unknown`) for
  tests, `fileKind` (`source, test, config, generated, docs, data`) for files, set by pack
  rules, `language`, `region`.
- `exported`: true if the symbol is importable from another file. For Python, true if it
  is referenced from any other file.
- `sizeBucket`: log-bucketed lines of code, integer 0 to 7, the default footprint and
  height (section 8.2).
- `heights`: `{size, blastRadius, complexity}`, each a bucket integer 0 to 7, so the
  viewer can switch height lens without a patch.
- `bodyHash`: hash of the symbol's syntax subtree with whitespace, comments, and source
  positions removed, the symbol's own declared name replaced by a placeholder, and every
  other identifier kept. Changes when behavior might have changed. Does not change when
  the symbol itself is renamed, reformatted, or re-commented. *Reason for keeping other
  identifiers:* if they were stripped, `a.save()` and `a.delete()` would hash equal and a
  behavior change would never be reviewed. *Reason for replacing the own name:* so an
  in-place rename can be recognized (5.4, rule 3).
- `contractHash`: hash of `(name, ordered parameter names, parameter types, return type,
  exported)`. Extracted by a per-pack function from the language server's hover or
  signature-help text; the pack owns that parser. Changes when callers might break. The
  docstring is deliberately not included, because a docstring edit is a comment edit.
- `confidenceTier`: `semantic` or `syntactic`, so the UI can show which tier this node's
  outgoing edges came from.
- `owner`: file-level, inherited by symbols. From CODEOWNERS first, then the dominant git
  author over the last 365 days, marked `inferred`. *Reason:* CODEOWNERS is the team's
  declared intent and is already reviewed in pull requests. Dominant author is the only
  ownership signal every repository has; it is marked inferred so a ghost colored by it is
  not mistaken for a declared owner, and a year is the window because older authorship
  predicts nothing about who answers a question today.
- `metrics`: `churn90d` (commits touching the file in 90 days), `ageDays`, `fanIn`,
  `fanOut`, `transitiveFanIn` (reverse breadth-first search over `calls`, `references`,
  `imports` with depth cap 5, cached), `complexity` (count of branch-node types listed in
  the pack's query file), `coverage` (0 to 1).
- `review`: `{lastHash, lastCadence, lastAt}`, written by the review loop (section 18).
- `layout`: `{x, z, w, d, y}`, written by the layout engine only. Height is not stored;
  the viewer maps the active height bucket to a height (section 8.2).
- `effects[]`: the closed set in section 12.3, computed server-side.
- `createdAt`: graph version at which the node first appeared. The viewer derives "new
  since last visit" from it and a local visit log.
- `status`: `real` or `proposed`; proposed nodes also carry `plan`, `owner`, `branch`.

### 5.4 Identity

Opaque internal ids, with an index from `(path, qualifiedName)` to id. *Reason:* the
first plan used path for files and qualified name for symbols as the id. Both change on a
rename or move, and in both ecosystems the qualified name is path-derived (Python module
path, scip-typescript's descriptors), so annotations, findings, layout positions, and the
"new since last visit" signal would all go stale on every refactor.

Re-linking rules on a change:

1. Same path, same qualified name: same id.
2. File moved or renamed in the working tree: the watcher sees a delete and a create. If
   they occur within 2 seconds and the sets of `bodyHash` values in the two files overlap
   by at least 50 percent (Jaccard), it is a rename; the file keeps its id and symbols
   with matching `bodyHash` keep theirs. On a branch switch (8.5) git's own rename
   detection at 50 percent similarity is used instead, since there the change is a
   commit, not a working-tree move.
3. Symbol renamed in place: a symbol disappears and one appears in the same file in the
   same edit, with equal `bodyHash`; same id.
4. Otherwise: new id. The old id goes in an alias table with a tombstone so stale
   references resolve to "was here, now gone" rather than erroring.

Anything that crosses machines (plans, conventions, annotations in the repo) uses names,
never ids. *Reason:* ids are allocated per machine and per index, so the same symbol has
a different id on every teammate's machine; a name is the only key both sides share, and
a dangling name is a legible failure where a dangling id is not. The name form is `path`
for files and directories and `path#qualifiedName` for symbols. Names are resolved to
local ids on load, and unresolved names are kept as dangling references with a visible
marker.

**Write-back on rename.** When a target that has attached nodes stored in repo files is
renamed, the server rewrites the name references in the working tree's dot-directory
files and reports them as modified, like any other edit. Merge conflicts in those files
are the user's to resolve, as with any file.

---

## 6. The analyzer

### 6.1 Two tiers and why

| Tier | Engine | Owns | Latency | Runs |
|---|---|---|---|---|
| Syntactic | tree-sitter (WebAssembly build), incremental reparse | Files, symbols, ranges, outline, import statements, error nodes, `bodyHash`, `complexity` | Under 10 ms per edit (REPORTED for tree-sitter) | Every buffer change |
| Semantic | Language server over the Language Server Protocol | `imports` symbols, `calls`, `references`, `extends`, types, diagnostics, `contractHash` | Debounced 500 ms after typing pauses (ESTIMATE, tuned in Phase 1) | On pause, scoped to changed symbols |

The syntactic tier is universal: tree-sitter has grammars for well over a hundred
languages. The semantic tier is per language, which is why we never write a resolver.
Every serious language has a language server, and the protocol standardizes exactly the
requests needed: definition, references, call hierarchy incoming and outgoing, type
definition, hover, signature help, and diagnostics. The semantic adapter is one generic
component that launches a server and asks standard questions. Per-language work shrinks
to project discovery and framework adapters.

Where a server does not implement call hierarchy, `calls` edges are computed from
`textDocument/references` by mapping each reference location to its enclosing symbol.

| Language | Server | License | Project discovery |
|---|---|---|---|
| TypeScript, JavaScript | tsserver; the native Go port when stable | Apache-2.0 | tsconfig, package.json, installed node_modules |
| Python | Pyright | MIT | pyproject, requirements, the active virtual environment |
| Go | gopls | BSD-3 | go.mod |
| Rust | rust-analyzer | MIT or Apache-2.0 | Cargo.toml |
| Java | Eclipse JDT LS | EPL-2.0, separate process only | Maven or Gradle |
| Kotlin | JetBrains Kotlin LS | Apache-2.0, partly closed as of 2025 | Gradle |
| C# | OmniSharp or Roslyn LS | MIT | solution file |
| C, C++ | clangd | Apache-2.0 with LLVM exception | compile_commands.json |

**Cold index.** The language server answers one symbol at a time, which at a hundred
thousand symbols is minutes, not seconds. The cold index therefore uses the batch indexer
where one exists: scip-typescript and scip-python (both Apache-2.0) produce the same facts
in bulk. The language server is for incremental updates only. Both ship in Phase 1.

### 6.2 The incremental update, step by step

1. The editor sends every buffer change to the analyzer as `{path, version, edits[]}`
   where each edit is a byte range and replacement text. Unsaved text is the input. The
   file watcher covers only changes made outside the editor, such as a git checkout, and
   emits the same message with the whole file as one edit.
2. The syntactic tier applies the edits to the existing tree-sitter tree and reparses.
   Unchanged subtrees are reused.
3. The analyzer walks the new tree, extracts the file's symbol set, and diffs it against
   the previous set using the identity rules in 5.4. It computes `bodyHash` for each
   symbol and marks which changed. It emits a `patch` event with added, changed, and
   removed nodes, the file's `imports` edges at syntactic confidence, a new
   `graphVersion`, and `reason: edit`.
4. The layout engine inserts new nodes into reserved slack in their parent (section 8).
   No sibling moves.
5. After the debounce, the semantic tier asks the language server for references and
   call hierarchy on only the symbols whose `bodyHash` changed. For each, it computes
   `contractHash`. If `contractHash` changed for an exported symbol, the reverse
   dependency set (every file whose `imports` edge lists this symbol) is re-resolved too.
   Edges are patched at semantic confidence with a second `patch` event.
6. If `contractHash` changed, the server also requests diagnostics for the files in the
   reverse dependency set. Type errors become findings with `rule: type-error` (section
   18.4).
7. Clustering, full layout, owner recomputation, and `transitiveFanIn` recomputation
   never run on this path. They run on structural events: a directory added or removed, a
   reflow request, a branch switch, or an explicit refresh.

Budgets, all ESTIMATE until Phase 1 measures them: the syntactic `patch` is emitted within
30 ms of the edit; the semantic patch arrives under one second after the pause on a
mid-size repo; diagnostics for the reverse dependency set within three seconds.

### 6.3 Reverse dependency sets

For every exported symbol the store keeps the set of files whose `imports` edges name it.
This is the rust-analyzer approach: demand-driven invalidation, where an edit re-resolves
only what depends on what changed. Without it, a change to a barrel file would re-resolve
the repository. The `symbols[]` list on `imports` edges exists for this.

### 6.4 Language packs

A pack is a directory with:

- the tree-sitter grammar and a query file mapping grammar nodes to `symbolKind`, to the
  branch-node types that count toward `complexity`, and to import statements,
- a launcher: how to find or install the language server, project discovery rules, and
  how to detect that dependencies are installed,
- a `contractHash` extractor for the server's hover or signature-help text,
- `fileKind` rules (test file patterns, config, generated, docs, data),
- zero or more framework adapters,
- test conventions: how to map a test file to the file it probably covers,
- default exclusions.

The core knows nothing about languages. TypeScript and Python packs ship first. A pack
for a language with a server and a grammar is days of work (ESTIMATE), because the hard
parts are the server and tree-sitter.

### 6.5 Framework adapters

Adapters add edge kinds the language server cannot see because they are conventions of a
framework rather than of the language.

| Framework | Edges added | How |
|---|---|---|
| Express, Fastify, Flask, FastAPI, Django, Spring, ASP.NET, Go routers | `declares-route` | Pattern match on route registration calls and decorators, resolved to the handler symbol by the semantic tier |
| HTTP clients (fetch, axios, requests, httpx) | `requests` | Literal path in the call, matched to a declared route in any service of the workspace |
| React | `renders` (from tsserver), `provides` and `consumes` for context, hook usage as `calls` to the hook, Next.js file-based routes as `declares-route` from the path | tsserver resolves JSX elements; the adapter adds context and route-from-path |
| Prisma, Drizzle, SQLAlchemy, Django ORM, TypeORM, Entity Framework | `queries` | Model classes to tables; query builder calls to tables where the table is a literal |
| Redux, Zustand, Pinia, and similar stores | `shares-state` | Slice definitions to the symbols that read or write them |
| Message queues and event emitters | `publishes`, `subscribes` | Topic literals |
| Environment and config | `shares-state` | Reads of the same env var or config key |

Each adapter lives in a language pack and declares the edge kinds it produces. The first
plan's known blind spot (dynamically built table names and query builders) stands; traced
test runs fill it (section 15.3).

**Polyglot workspaces.** A TypeScript frontend and a Python backend share no import, so
no language server links them. The two static facts that cross the boundary are the
route literal (a `fetch('/api/orders')` on one side, a `declares-route` for
`/api/orders` on the other, joined by a `requests` edge) and the table (two services
querying `orders`). These become region-to-region roads at tier 0 at confidence 0.7,
confirmed to 1.0 by traced test runs. There is no other static polyglot edge and the
city does not pretend otherwise.

### 6.6 Exclusions

A file named `.leyline/ignore` at the repo root, gitignore syntax, with pack
defaults: generated code directories, vendored dependencies, lockfiles, minified bundles,
files above one megabyte, binary and data files. Excluded files are not nodes. *Reason:*
generated and vendored code distorts every lens: size, churn, complexity, coverage. A
single generated client can be the tallest building in the city.

### 6.7 Stack detection and owners

Services, external services, and the workspace tier come from a hand-maintained rules
table over manifests, docker-compose, environment files, and infrastructure files, as in
the first plan. Owners come from CODEOWNERS where present, then from the dominant author
over the last 365 days in git log (section 5.3). Churn and age come from one pass over
git log, updated incrementally on commit.

### 6.8 Degraded modes

The analyzer has three states per language and the UI shows which one is active.

- **Semantic:** server running, dependencies installed. Full edges.
- **Syntactic:** no server, or dependencies missing. Structure and syntactic imports;
  `calls` edges at low confidence, drawn dashed; blast radius marked approximate.
  Dependencies missing counts as no server because tsserver and Pyright resolve imports
  by reading node_modules or the virtual environment; without them every cross-package
  import is unresolved and the call hierarchy stops at the package boundary, which is
  exactly the blast-radius answer principle 5 forbids us to show as real.
- **Structure only:** no grammar. Files and directories from the filesystem.

A repo of a language with no pack still gets a city. *Reason:* principle 5. The user
should always know which answers to trust.

### 6.9 Python

Pyright resolves what is typed or inferable. Decorators, `getattr`, dynamic dispatch, and
Django's string-named relations are not. The Python pack therefore ships with the Django,
Flask, and FastAPI adapters on by default (SQLAlchemy's `queries` adapter joins them in
Phase 9), draws unresolved `calls` at
syntactic confidence, and promotes traced test runs (15.3) to the primary source for
`queries` and dynamic `calls`. *Reason:* section 4.2's PyCG and Jarvis numbers. On real
Python the static answer is wrong more often than right, so Python shifts weight from
static to observed, and Python's dynamism makes observation cheap: a `sys.settrace`
tracer under the test suite yields exact call edges for everything the tests touch.

---

## 7. The graph store

### 7.1 Hot store

graphology in memory, with adjacency held in typed arrays where it matters. Unsigned
32-bit ids. Reverse dependency sets. A monotonically increasing `graphVersion` bumped on
every patch. Every node and edge records the version at which it was last confirmed, so
"changed since version N" is a scan with no extra bookkeeping.

### 7.2 Cold store

SQLite, written asynchronously from the patch stream. Holds the durable copy of the
graph including ids, the findings store, the previous body text of every reviewed symbol
(section 18.2), the labeled set (section 25.3), coverage and trace history, trails, and
the query bar's saved questions. On startup the hot store loads from SQLite and the
analyzer reconciles against the working tree, so a cold start is a diff, not a full
index.

### 7.3 Queries the store must answer and how

| Query | Algorithm | Expected cost at 100k symbols (ESTIMATE) |
|---|---|---|
| Neighbors of X by edge kind, 1 or 2 hops | Adjacency walk | Microseconds |
| Blast radius of X | Reverse BFS over `calls`, `references`, `imports` with a depth cap and a visited set; returns nodes with depth | Low milliseconds |
| Path between A and B | Bidirectional BFS | Low milliseconds |
| What touches table T | Reverse walk over `queries` then one hop over `calls` | Microseconds |
| Changed since version N | Scan of version stamps | Milliseconds |
| Fuzzy search by name | Trigram index over `name`, `qualifiedName`, `path`, built in Phase 2 | Milliseconds |
| Dead code | Symbols with no incoming `calls`, `references`, `renders`, `declares-route`, or `covers`, and not reachable from a package entry point (the files named by package.json `main` or `exports`, or re-exported from a top-level `__init__.py`, as recorded by the pack's project discovery) | Milliseconds |
| Aggregated roads between districts | Precomputed on structural change, incremented on patch | Constant |
| Cycles between districts | Tarjan on the district-level graph, on structural change | Milliseconds |
| Transitive fan-in for the height lens | Reverse BFS per node, depth cap 5, cached, invalidated by reverse dependency sets | Seconds for the full repo, once |
| Co-change coupling | Precomputed from git log, updated on commit | Constant |

All of these are plain graph algorithms and none needs a query language. The raw query
language for the query bar (section 14) compiles to these.

---

## 8. The layout engine

### 8.1 Coordinate frame and structure

Right-handed, y up. The ground plane is x and z. Each node's `layout` is `{x, z, w, d,
y}`: `x, z` is the minimum corner in absolute workspace units, `w` runs along x, `d`
along z, and `y` is the base elevation, zero for everything except floors, which stack
inside their building. The workspace spans 0 to 10,000 on both ground axes. Height is not
stored; the viewer computes it from the active height bucket (8.2).

A nested treemap. The workspace is the canvas, services are regions, top-level
directories are districts, subdirectories are blocks, files are buildings, symbols are
floors. The initial pack of a cold-indexed repository is a strip treemap ordered by name
with directories first, each child allocated area for `sizeBucket + 1`, and 15 percent
of each container left as slack. New children are placed into slack by a greedy
insertion that picks the slot minimizing aspect-ratio damage without moving any sibling.
*Reason:* Vernier and Telea benchmarked twelve treemap algorithms on real repositories
for exactly this and found squarified among the least stable, with ordered and
greedy-insertion variants trading a little aspect ratio for far less visual change
(REPORTED, VISSOFT 2018). Stable Voronoi treemaps are the alternative if rectangular
slack proves too lumpy; they are a swap behind the same interface.

**Floors.** Floors are the file's top-level symbols in source order. If a file has
exactly one top-level class and no other top-level symbol, that class's methods are the
floors. Deeper nesting is not laid out; it appears in the floor card's outline.

### 8.2 Sizes

Footprint area comes from `sizeBucket`, which is log-bucketed lines of code in eight
steps, so a few added lines never change a footprint. Height comes from the active height
lens: the viewer reads `heights[lens]` and maps the bucket to a height with a fixed table.
A building changes footprint only when it crosses a bucket boundary, and then it grows
into its own slack, not into a sibling.

### 8.3 Reflow

When slack in a container is exhausted, the container is marked `crowded` and shown
with a visual cue. The user triggers a reflow of that container, which re-packs its
children and refills slack. The resulting `patch` carries `reason: reflow` and a new
`layoutHash`, and the viewer animates it over 500 ms. Reflow is never automatic.
*Reason:* principle 4.

### 8.4 Ghost layout

Proposed nodes (section 16.4) use the same insertion into slack when they fit. A proposal
that adds a whole directory or more nodes than a container's slack can hold gets a ghost
district packed in the margin of its parent region by the same strip algorithm, drawn
translucent and tagged with the plan. When the proposal is accepted and real code lands,
the ghost district becomes a real district in place; a reflow may be offered then.

### 8.5 Branch switches

A branch switch is a structural event. The analyzer diffs the working tree, and nodes
that exist on both branches keep their layout. Nodes only on the new branch insert into
slack. Nodes only on the old branch are removed. If the switch adds more than slack can
hold, the affected containers are marked crowded. The `patch` carries `reason:
branch-switch`. The city is per working tree, and git worktrees get their own city.
*Reason:* simplest model that matches how people already use branches, and it keeps
principle 4 across the most common structural change.

---

## 9. The city: tiers and representation

*Note, 16 December 2026: the first city is narrower than this section. It is the map of
one change described in `docs/design/2026-12-09-city-of-a-change.md` and built as
`leyline city` (outcome: `docs/plans/2026-12-16-city-of-a-change-outcome.md`). A file is
a block and a definition is a building; there are no tiers yet.*

| Tier | C4 alias | Metaphor | What you see | Building unit | Question it answers |
|---|---|---|---|---|---|
| 0 | Context | Workspace | Services as labelled regions, thick aggregated roads between them, external services as harbor berths around the edge | Region | What are the parts and which depend on which |
| 1 | Container | Service | Districts are top-level directories, roads weighted by import count | District | How is this organized, where are the layers |
| 2 | Component | District | Blocks are subdirectories, buildings are files | File | Where is the big, risky, central code |
| 3 | Code | Building | Floors are the file's top-level symbols in source order | Class or function | What does this file do and what talks to it |
| 4 | Source | Floor | The real editor, scrolled to that symbol, map docked as a strip | Lines | Show me the code |
| Harbor | | Edge of the map | External packages and services as berths, roads from your code to them | Package | What do we depend on and how much |

Tier is derived by the viewer from `kind` and depth: `workspace` and `service` at 0 and
1, `directory` at depth 1 under a service is a district, deeper is a block, `file` is a
building, `symbol` is a floor. The C4 aliases are kept because architects know them and
because our layers are derived from the folder rather than hand drawn, so they never
drift from the code.

Each tier changes representation, not just scale. Tier 1 districts are flat colored
areas with a label; tier 2 shows buildings; tier 3 shows floors with signature and
docstring on each floor card; tier 4 is text.

**A building is a file.** *Reason:* in both first-class languages the file is the unit of
import and ownership, and it is what git tracks. A file with one class is effectively
that class with methods as floors (8.1). A utility file with twenty functions has twenty
thin floors, which is honest. Incoming edges land on one face of the building and
outgoing leave from the other, so a glance says hub or leaf before any text is read.

**The floor is where the map becomes the editor.** Zooming into a floor morphs that card
into the real editor buffer at that symbol. The editor is not a separate panel. Zooming
out from the editor lands back on the building with the cursor position marked. The map
stays docked as a strip beside the editor so one key returns to the city without losing
the file. *Reason:* Code Bubbles and Debugger Canvas measured faster code understanding
and fewer navigation actions when code was editable inside the canvas (REPORTED, Bragdon
et al. 2010; DeLine et al.). A separate panel reduces the city to a prettier file tree.

**The harbor.** External packages are not indexed as buildings; node_modules and virtual
environments are never part of the city. Each package is a berth at the edge of the map
with roads from the buildings that import it, width by count. Subpath imports can be
their own berths (React hooks versus React context). Packages imported from nearly
everywhere (80 percent or more of files in a service) are collapsed into the district's
border by default, with a toggle, because a road from every component to React says
nothing. The informative roads are the uneven ones: a state library used by three
districts, a payment SDK used by two files. External services (third-party APIs, hosted
queues and databases) are berths too, reached by `requests`, `publishes`, and `queries`
edges. *Reason:* this makes dependency coupling visible as design. "Does domain logic
import a UI library" is a road going the wrong way. "What breaks if we upgrade
react-router" is every building with a road to that berth, drawn by the same blast-radius
engine.

**Edges.** Drawn only where sparse: region to region, district to district, and on
selection. File-to-file and symbol-to-symbol edges are never drawn by default. On select,
incoming edges are one color and outgoing another, capped at fifty with the remainder
collapsed to the parent region as a count. Above about twenty edges they are bundled
along the containment hierarchy (REPORTED, Holten 2006, hierarchical edge bundling). At
coarse tiers, aggregated region-to-region edges carry a weight, as Softwarenaut did.
*Reason:* the hairball is the failure mode of every graph view; edges as query results
rather than as the base picture avoid it.

**Architecture is visible directly at tiers 0 and 1.** A cycle between districts is a
loop in the roads. A layer importing upward is a road going the wrong way against the
declared layer order (an annotation, section 16.1). A district with roads to everything
is a god module. These are graph queries drawn as geometry, not AI findings.

---

## 10. Lenses

All toggles on the same city, in build order. Lens state belongs to the viewer and is
reported in viewer state (19.4); the server's `lens` command exists so the assistant can
switch it.

| Lens | Data source | Shows | Phase |
|---|---|---|---|
| Structure | Directory plus parser | The city itself | 3 |
| Height: size (default) | `heights.size` | Stable, matches intuition | 3 |
| Height: blast radius | `heights.blastRadius` | Tall means dangerous to touch | 3 |
| Height: complexity | `heights.complexity` | Where bugs live | 3 |
| Dependencies | Semantic tier | Edges on demand, blast radius of a symbol | 3 |
| Findings | Findings store | Open findings on buildings and floors | 4 |
| Coverage | Test runs | Solid versus hollow floors and roads | 5 |
| Conventions | Convention nodes | Honored versus violated, by district | 6 |
| Plans | Plan files | Ghosts by owner | 6 |
| Risk | Git history | Churn times complexity, age, owners | 8 |
| Code time | Git history, file level | Scrub from first commit to today; compare two commits | 8 |
| Co-change | Git history | Files that change together but do not import each other | 8 |
| Database | Schema adapters | Warehouse district, code to table edges | 9 |
| External coupling | Harbor roads | Ratio of harbor roads to internal roads per district | 10 |
| Cluster suggestion | Leiden over imports | Suggested groupings that cross directories | 10 |

Height is always a slowly changing, bucketed property. Churn, errors, and findings are
color and effects, never height. *Reason:* a building that changes shape while you type
breaks recognition; color changing does not.

Switching height lens animates buildings between heights over about half a second,
entirely in the viewer.

**Code time** replays file-level structure and churn from `git log --name-status` only.
There is no per-commit semantic analysis, because that would be a cold index per commit.
The slider shows files appearing, growing by bucket, and disappearing; selecting two
commits highlights the files that differ between them. *Reason:* this is cheap, since git
already stores the deltas, and it answers "how did this grow" and "what did I change"
without pretending to know call edges in the past.

---

## 11. Navigation

### 11.1 Zoom

Zoom is continuous but tiers snap at fixed scale thresholds with a 150 ms crossfade.
Three levels are visible at once at most: parent context, current, children. Nothing
auto-expands on hover. *Reason:* ExplorViz's user study found views that auto-opened on
zoom "unexpected" (REPORTED). Every drill is reversible and in history.

### 11.2 Inputs

Map bindings are active only when the map has focus. In tier 4 the editor has focus and
its own bindings; `Ctrl+Shift+M` toggles focus between the editor and the map strip. The
F12 family is forwarded from the editor to the map by the `editor-shell` package (section
23), so go-to-definition in the editor moves the camera in the strip.

| Input (map focused) | Effect |
|---|---|
| Scroll | Zoom around the cursor |
| Click | Focus and fit the node |
| Enter, double-click | Drill one tier into the focused node |
| Backspace, Escape | Pull out one tier |
| Home | Return to the locked top-down view of the current tier |
| Ctrl+P | Fuzzy jump: type a name; the camera flies to the building and drills to the floor |
| Arrows | Move focus between siblings |
| Alt+Left, Alt+Right | Navigation history |
| F12 | Go to definition: camera moves to the target building with a trail |
| Shift+F12 | Find references: incoming edges painted and listed; arrows step through the list by moving the camera |
| Ctrl+Shift+F12 | Walk an edge: pick an outgoing or incoming edge from a popup and jump along it |
| P | Pin the focused node for compare |
| L | Mark the focused node as a landmark (a persistent label visible from any tier) |
| Q | Focus the query bar |
| T (hold) | Tilt the camera |
| F | Toggle free fly |

Fuzzy jump stays primary. The keystroke everyone already has becomes a camera flight.
This alone replaces the file explorer.

### 11.3 Orientation aids

- A breadcrumb strip always shows the path from workspace to symbol; each crumb is
  clickable. This replaces the first plan's free-fly mini-map. *Reason:* the "desert fog"
  problem in zoomable interfaces (REPORTED, Jul and Furnas 1998) is solved by knowing
  where you are in the hierarchy, not by a second map.
- Landmarks: the first plan's research said semantic zoom needs landmarks. Pinned
  landmarks (`L`) keep a label visible at every tier; the tallest building per district is
  an automatic landmark.
- Trails: buildings visited this session stay lit, and the city remembers them across
  sessions in the cold store. The working set becomes spatial instead of hidden in a tab
  row.
- Peek: hovering a building shows a card with the top symbols, size, callers, churn,
  coverage, and open findings. *Reason:* the questions a file tree answers by opening a
  file (what is in here, is it big, is it tested) are answered without a tier change.
- Compare: pin a building, select another, and the map draws the paths between them.
  *Reason:* "how do these two things relate" is the question people currently answer by
  grepping both; drawing the paths between two pinned nodes is the blast-radius engine
  intersected.
- Queries land on the map: a saved question highlights buildings and lists them, and the
  list and the highlights are one selection.

### 11.4 Camera modes

- **Locked top-down orthographic**, the default. Reads as a 2D map with shading for
  height. The editor tier only exists in this mode.
- **Tilt**, held key, 30 to 45 degrees. The city view, for overview moments. Releases
  back to locked.
- **Free fly and rotation**, toggled mode. *Reason for keeping it:* it is the demo. It is
  the memorable thing stakeholders and customers will remember, and the GPU cost is nil
  because the scene is already 3D and a free camera is a different view matrix over the
  same instanced meshes. *The real costs, which are design work, not rendering:* labels
  must billboard toward the camera with overlap resolution, picking must be depth-aware,
  and facades need enough design not to read as gray boxes. Free fly exits automatically
  when entering tier 4 and a single key returns home. The layout and the editor never
  depend on the camera. Free fly is built in Phase 3 but is not in Phase 3's done-when.

### 11.5 The editor tier

Tier 4 is the real editor buffer. The editor is Neovim (section 32); in the companion
window shape the floor jumps to Neovim, and in the GUI shell shape the morph below applies
to the embedded Neovim grid. The morph
is: the floor card scales up and crossfades into the buffer scrolled to the symbol with
the symbol's range highlighted. The map docks as a strip on the side showing the building
and its neighbors with the current floor highlighted. The gutter shows the symbol
outline, coverage per function, and finding markers. Escape or zoom-out reverses the
morph. Multiple open files are still tabs, but each tab has a map location and switching
tabs moves the strip.

Editor scope through Phase 7: open, edit, save, tabs, diagnostics from the language
server, completion from the language server. Nothing else. Ownership is in section 26.

---

## 12. Visual language (the design track's domain)

### 12.1 Kinds and color

Color is `fileKind` at the building tier (source, test, config, generated-but-included,
docs, data) and `symbolKind` at the floor tier. Districts take a muted version of their
dominant kind. Harbor berths are a distinct family. Proposed geometry is translucent in
the owner's color.

### 12.2 Height

See section 10. Height is one of three bucketed lenses. Buckets are log scale with eight
steps so most buildings sit in the middle and outliers are obvious.

### 12.3 Effects

Every effect is a graph query feeding a visual. `effects[]` on a node is a closed set
computed server-side; two more are viewer-side. The vocabulary from the first plan
survives, re-aimed at the signals the editor has every day. Production signals return with
the ops view.

| Effect id | Condition (default threshold) | Visual, first draft, change freely |
|---|---|---|
| `finding-open` | A finding attached with state open | Warning light, caution tape on the floor |
| `test-failing` | A covering test with `lastResult: fail` | Crack |
| `uncovered` | No `covers` edge at confidence 1.0 | Overgrown, dark |
| `dead` | Matches the dead-code query (7.3) | Boarded up |
| `high-churn` | `churn90d` at or above 10 | Scaffolding and cranes |
| `convention-violated` | Any convention in scope evaluates false | Faded paint, notice on the door |
| `plan-overlap` | Two proposals target this node | Hazard stripes |
| `plan-stale` | Proposing plan older than 30 days or branch merged | Ghost fades |
| `branch-touched` | A fetched remote ref modifies this file (diffed in Phase 6) | Lights on, a worker visible |
| `high-fan-in` | `transitiveFanIn` at or above 50 | Lit at the top |
| `crowded` | Container slack exhausted | Construction fence around the district |
| `syntactic-only` | `confidenceTier: syntactic` | Dashed roads, sketch-style buildings |
| viewer: new since last visit | `createdAt` after the local last-visit version | Fresh paint |
| viewer: trail | In the local visit log | Lit path |

"Someone editing right now" across machines is deferred with live presence (16.4); on
the local machine the building you are editing simply has focus.

Rules from the research: no effect changes building shape; refresh effects no faster
than every few seconds; appearance changes that are not tied to a question are
distracting (REPORTED, ExplorViz 2025).

### 12.4 Clusters as suggestions

Leiden community detection over the import graph runs on request and draws suggested
groupings as outlines across districts: "these twelve files in three directories form a
feature". The user can accept a suggestion, which creates an annotation naming the
feature and tagging the files; it never moves anything. The designer role may propose a
name for the cluster. *Reason:* section 4.3.

---

## 13. Rendering notes for the design track

- Three.js via react-three-fiber. Instanced meshes with distance culling and level of
  detail, proven to a million instances in ExplorViz's stack (REPORTED). Note that at
  tier 3 floors multiply the instance count; level of detail must collapse floors at
  distance.
- Phases 0 to 3 render on the main thread, because react-three-fiber lives in the React
  tree and the floor-to-editor morph composites the canvas with a DOM editor. Moving the
  renderer to a Web Worker with an OffscreenCanvas is a Phase 3 optimization behind a
  flag, taken only if measurements show the map blocking typing.
- Render on demand: no frame is drawn when nothing moves. Sixty frames per second while
  interacting. Paused when the pane is hidden.
- Labels: pooled 3D text for near objects, billboarded in free fly. Overlap resolution by
  priority: focused, then landmarks, then pinned, then by size.
- Picking is depth-aware and prefers the focused tier.
- The fake city generator (Phase 0) must produce: every tier, harbor berths, an external
  service, proposed geometry including a ghost district, every effect in 12.3, coverage
  markers, trails, a crowded container, a syntactic-only district, a patch stream with
  every `reason`, and chat references, so that every visual has something to be designed
  against before real data exists.
- Electron is the shell. *Reason:* the only stable WebGL path across the three desktop
  platforms; Tauri's Linux WebKitGTK graphics problems are real (REPORTED, Tauri docs).
- Sketching the look in a game engine (Godot) against the snapshot file is fine if it is
  faster. Game engines are not the shipped viewer, because of web export limits and the
  editor morph.

---

## 14. Ask the city

A query bar with three layers.

1. **Saved questions** anyone can click: what touches this table, blast radius of this
   symbol, what has no tests, what is dead (7.3), what changed this week, what violates
   convention X, what imports package P, what is in no convention's scope.
2. **A raw query language** that compiles to the store's algorithms (7.3). Shape:
   `from <selector> walk <edge kinds> [in|out] [depth N] where <predicate> select
   <fields>`. Selectors match on kind, name pattern, path pattern, `symbolKind`, and
   metrics. The exact grammar is a Phase 2 deliverable; convention scopes (16.3) reuse
   the selector grammar.
3. **Natural language** on top, handled by the assistant (section 17.3): the question is
   translated to raw queries and the answer is a highlight plus a list, so a wrong
   translation is visible rather than plausible.

Every result is a selection: it highlights on the map, lists in a panel, and can be
pinned or turned into a saved question.

---

## 15. Tests and coverage

### 15.1 Tests as nodes

A test is a symbol with `symbolKind: test` and `testKind`. Test files are identified by
pack `fileKind` rules. `covers` edges are created at two levels: from test conventions,
test file to covered file at confidence 0.6 (the test file `foo.test.ts` probably covers
`foo.ts`); and from coverage reports (lcov, coverage.py JSON, Istanbul), test to symbol at
confidence 1.0, ingested after a test run. `lastResult` on a test node comes from the
runner's report.

### 15.2 What each kind covers and how it is drawn

| Test kind | Covers | Drawn as |
|---|---|---|
| Unit | Symbols | Floors are solid when covered, hollow (wireframe) when not; the building has a band showing percent |
| Integration | Roads: the `calls`, `imports`, or `observed-call` edge between the services or districts it exercises | The road is solid or hollow |
| End to end | Routes and the path through the city they exercise | The path lights, using the trace mechanism |

*Reason:* a test that drives service A into B is not "about" one building. Attaching it to
the road it exercises is both honest and useful: an uncovered road between two services
is the integration gap people actually worry about.

### 15.3 Traced test runs

Running the test suite with a tracer emits the same `trace` event that production traffic
would in the ops view. What a traced run yields depends on the language:

- **Python:** a `sys.settrace` tracer gives symbol-level call paths, so dynamic `calls`
  and `queries` edges land at confidence 1.0 and fill the static blind spots.
- **TypeScript and others:** OpenTelemetry auto-instrumentation reliably carries service,
  route, handler file, and table, not function names. Traced runs yield `requests`,
  `observed-call`, `queries`, and route coverage edges at confidence 1.0; symbol-level
  observed edges are not promised.

Trace ingestion accepts both the old and new OpenTelemetry attribute names (for example
`db.statement` and `db.query.text`) because the ecosystem will emit both for years. When
tests run in a container, a "stack root to source root" path mapping (the way Sentry does
it) is a per-repo setting.

### 15.4 Test runner integration

Phase 5 adds, opt-in per repository, the ability to run the tests that cover a symbol
(jest or vitest, pytest) at the save cadence, and to ingest their coverage and results.
Until a repo opts in, the judge question in 18.4 is the only behavior-change detector.

### 15.5 The coverage lens

Aggregates at every tier: a district is as covered as its buildings and roads. The
coverage number per symbol feeds the reviewer's prior (section 18.6).

---

## 16. Attached nodes

Four node kinds share one mechanism: each attaches to a stable target by an
`attached-to` edge, is stored by name (never id) when it lives in a file, survives
re-analysis, and re-links on rename by the rules in 5.4 with write-back of names. The
in-memory mechanism (by-name targets, re-linking, tombstones) is built in Phase 2 because
the first findings need it then; file persistence, remote refs, and ghosts come in Phase
6. This mechanism is the thing to get right, because conventions, plans, and findings all
ride on it.

**Files.** YAML under `.leyline/` at the repo root: `annotations/<district>.yaml`,
`conventions/<id>.yaml`, `plans/<id>.yaml`. Node references are `path` for files and
directories and `path#qualifiedName` for symbols. Edge references are
`{kind, from, to}` with the same name forms.

### 16.1 Annotations

Notes, renames of districts, ownership marks, `deprecated` marks, accepted cluster
suggestions, and the `layer-order` annotation: an ordered list of district names per
service that the layer-violation smell (17.5) reads. Written on the map, stored one file
per district to limit merge conflicts. Shared and versioned in the repo by default; a
per-person overlay is an open decision (section 29).

### 16.2 Findings

Written by the reviewer, the type checker, deterministic checks, and convention checks.
Schema:

```
key: hash(rule, targetName, sorted(evidence.refs))
target: symbol or file (by id locally, by name in the cold store)
rule: type-error | deterministic:<check> | convention:<id> | reviewer:<category> | smell:<id>
source: type-checker | deterministic | reviewer | designer | convention
severity: info | warning | error       (emitted by the source; the judge may lower it; type errors are always error)
message
evidence[]: {kind: caller | callee | table | route | test | type | diff, ref: name}
bodyHash: the target's bodyHash when raised
state: open | suppressed | fixed | stale
reason: not-a-bug | known | null       (set on suppression)
accepted: boolean                       (a person confirmed it; counts as a positive label)
firstSeen, lastSeen: graphVersion
cadence: function | save | commit
confidence: 0 to 1
```

The message is not part of the key, because two model runs phrase the same bug
differently; the key is the rule, the target, and the structured evidence. The store, not
the model, decides whether a finding is new: a finding with the same key and the same
`astHash` as an open or suppressed one is a repeat and is not shown again. *Reason:* the
model has no memory between calls and cannot be asked to be consistent; the store has the
key and the `bodyHash` and is deterministic, so a dismissal is honored exactly, which is the
single behavior that decides whether the loop is tolerable.

Verbs people perform map to states as follows. **Dismiss** sets `suppressed` with
`reason: not-a-bug`. **Suppress** sets `suppressed` with `reason: known`. **Accept** keeps
`open` and sets `accepted: true`. **Fixed** is set by the store when the target's
`bodyHash` changes and the finding is not re-raised on the next cycle. A finding whose
target's `bodyHash` changed becomes `stale` until that cycle runs. Every state change by a
person is recorded in the labeled set (section 25.3).

### 16.3 Conventions

**Superseded by section 32.2.** Conventions are Olifant rules, generators, and
recognition; Leyline imports them and writes no convention files. The schema below is
kept only to show what each Olifant concept replaces.

A convention is a node with:

```
id, statement (one sentence), rationale
scope: a selector in the query grammar (14), e.g. kind=symbol and path~"src/api/**" and symbolKind=function and has(declares-route)
exemplars[]: names of nodes that embody it
enforcement: query | lint | judge
  query: a raw query whose result set must be empty; runs on every patch touching the scope
  lint: an ESLint, Ruff, or Semgrep rule id run as a process; runs on save
  judge: a yes-probability question for the judge role with its threshold; runs only on the symbol under review at the function cadence, and on an explicit "check district" action (`POST /conventions/:id/check`, 19.7) that shows its cost before running
severity
```

Stored in one versioned file per convention, so a convention change is a reviewable diff.
Loaded as nodes attached to their scope. The reviewer inherits the conventions whose
scope covers the symbol it is reviewing and cites them by id in findings. The conventions
lens colors districts by honored versus violated, using the last evaluation of each
convention in scope.

**Mining.** The designer role may propose candidate conventions from patterns it sees in
the graph ("every route handler calls exactly one service function"). The judge role then
scores a sample of existing nodes against the candidate for pennies; prevalence is the
evidence that it is really a convention, and re-running it over time is drift. A
candidate becomes a convention only when a person accepts it. *Reason:* conventions you
agreed on are the ones you accepted, never the ones a model assumed.

### 16.4 Plans

A plan is one file per plan:

```
id, owner, status: draft | active | done | abandoned | archived, created, updated, branch
intent: a short paragraph
proposal:
  add:    [{kind, parent, name, symbolKind?}]           parent is a name reference
  link:   [{kind, from, to}]                             new edges, name references
  change: [{kind, from, to, set: {kind?, to?}}]          edit an existing edge
  remove: [name or edge reference]
```

Every plan is drawn as ghost geometry colored by owner. Ghost edges are real edges in the
graph with `status: proposed`, so blast radius sees them ("three real callers and one
planned caller from Alice's work") and overlaps between plans show as hazard stripes.

**Branches.** The server reads plan files from every fetched remote branch updated within
the last 30 days (tags excluded) using `git show <ref>:<path>` with no checkout, so a
plan on a feature branch is visible to the team as soon as they fetch, labelled with its
branch. *Reason:* if plans were visible only after merge they would be documentation,
not coordination. The lighter alternative, committing plans to main early as intent
commits, also works and is allowed. The same fetched refs are diffed against the working
tree to produce the `branch-touched` effect.

**Lifecycle.** When code matching a proposed node lands in a fetched ref (same parent,
same name), the ghost solidifies. A plan whose branch has merged, or whose `updated` is
older than 30 days, fades and then is set to `archived` by the server. One plan at a time is the *editing plan* on
a machine, which prevents ghost spam; any number can be displayed.

**What this does not give.** Live "editing right now" presence across machines, because
the file watcher is local. Plans over git are the asynchronous version of that. If live
presence is wanted later it is a small relay and an optional feature, not a model change.

---

## 17. AI as a first-class citizen

### 17.1 Roles, not models

Three roles, each bound per repository to a provider with a data policy. No role is bound
until a person binds it (principle 1); the machine profile (20.3) suggests a binding in
the UI and never applies one. Providers speak an OpenAI-compatible chat endpoint, so
Ollama, llama.cpp, vLLM, and any cloud vendor work without special code. The judge role
additionally accepts a typed-decision provider.

| Role | When it runs | Input size | Suggested cloud provider | Local option |
|---|---|---|---|---|
| Judge | Every stable edit, every candidate finding, every convention with `enforcement: judge` | Structured state, 1 to 5k tokens | Jev | The local reviewer model with constrained output, or a 1 to 3 B model |
| Reviewer | Per completed function; on save | Dirty symbol plus one hop, 6 to 15k tokens | A small cloud model | 7 to 14 B model on a GPU |
| Designer | On request: plan mode, explanations, architecture review, convention mining | Two hops plus conventions plus plans, up to the model's budget | A frontier model | A large local model if the machine has it |

*Reason for roles:* the fast cadences send a few thousand tokens because the graph does
retrieval. That is the regime where small and local models are adequate. The designer
role is where they are weakest and it runs least often. Binding by role lets a team put
the cheap frequent work local and the rare expensive work wherever they trust.

**Structured output.** Every role returns JSON against a schema. The reviewer's schema is
in 18.3. Providers are called in JSON mode or with grammar-constrained output where the
server supports it. On a parse failure the call is retried once; on a second failure the
cycle is dropped and logged. *Reason:* a 7 B local model will occasionally produce prose;
the loop must degrade to silence, not to noise.

### 17.2 The judge role and Jev

Jev's primitives map directly onto the decisions the loop needs:

| Decision | Primitive | State sent |
|---|---|---|
| Is this finding worth showing at this cadence | Yes-probability | The finding, its evidence, the symbol's coverage and fan-in, the cadence |
| Does this change alter what callers rely on | Yes-probability | Old and new body, whether `contractHash` changed, caller signatures |
| Does this symbol follow convention C | Yes-probability | The convention statement, one or two exemplar snippets, the symbol |
| Name this cluster suggestion | Choice among candidate names from the designer, plus "other" | Cluster members and their directories |
| How risky is this completed change | Score on a concrete rubric | Graph-derived facts (counts computed in code), the diff |

Rules from Jev's own documentation: numeric facts are computed in code and passed as
fields, state is structured JSON with questions referencing fields by path, and state is
kept small. Jev is a cloud API, so it is subject to the privacy policy (section 21) and
is optional.

**Fallback.** When no typed-decision provider is bound, the judge role runs on the local
reviewer model, asked for an integer from 0 to 100 under constrained output. A provider
capability flag `logprobs: true` enables a likelihood-based probability instead. The
fallback is slower and less calibrated, and its thresholds are validated separately.

**Validation before trust.** Nothing is published about Jev on source code. Before any
threshold is used in the product, we build a labeled set from the demo repo (section
25.3) and measure calibration on it. If calibration is poor the judge role falls back to
the reviewer model and the deterministic gates.

### 17.3 The assistant speaks in node ids

- It resolves names through the graph before writing them, using the `/resolve` and
  `/search` endpoints as tools. Every reference in chat is a chip. Clicking a chip calls
  the same fit-to camera move a breadcrumb uses, at whatever tier the node lives. A
  reference that fails to resolve degrades to plain text and is logged, which is also the
  hallucination detector.
- Mentions in the current answer stay highlighted on the map while the answer is on
  screen.
- It knows the current selection, tier, visible set, pinned nodes, and lens (the viewer
  sends them; section 19.4), so "why is this one so tall" works without naming anything.
- It has a fly-to tool. Its camera moves are visible and in history, so Alt+Left undoes
  them.
- Natural-language questions in the query bar (section 14) are its first job: translate
  to raw queries, answer as a selection.

### 17.4 Plan mode on the map

You say what you want to build. The designer role reads the nearest cluster, the
district's existing patterns, its conventions, and active plans, and proposes where the
feature lives as a plan diff in the schema of 16.4. The server validates it (parents
exist, kinds are legal, names do not collide), assigns provisional negative ids, and
emits it as a `proposal` event. Ghost floors, buildings, regions, and roads appear before
any code exists. Blast radius of the proposal runs through the same engine. You adjust by
dragging ghosts between parents or deleting them (`PATCH /proposals` with `move` or
`delete` ops, 19.7), and the assistant revises. An accepted proposal is written as a plan
file, which makes it a team-visible plan after a push and the thing the reviewer later
checks real code against. A proposal that would violate a convention in its target
district is flagged before acceptance, with the option to change the convention instead.

When an agent then writes the code, its edits go through the same buffer path as a
human's, so the city updates live as the agent builds and the ghosts solidify as it goes.

### 17.5 Architecture review

A catalog of smells as deterministic queries over the graph, each with a saved question:
dependency cycles between districts, layer violations (a road against the `layer-order`
annotation), god modules (fan-out to most districts), hub files with no tests
(`transitiveFanIn` high, coverage zero), shotgun surgery (high co-change between files
that do not import each other), feature envy (a symbol calling another district more
than its own), dead code (7.3). The designer role's job is to explain which of these
matter here and to propose a refactor path as a plan. It never detects. *Reason:*
detection is cheap, deterministic, and explainable; models are good at the explanation
and bad at being exhaustive.

---

## 18. The continuous review loop

### 18.1 Trigger: event-driven, not a timer

A function or class becomes a review candidate when all of these hold:

1. Its tree-sitter subtree has no `ERROR` or `MISSING` nodes and its block is closed.
2. No edits inside its range for 2.5 seconds (configurable).
3. Its `bodyHash` differs from `review.lastHash`. Renaming the symbol itself,
   formatting, and comment edits do not change `bodyHash`, so they never trigger a
   review.

In practice this is expected to feel like a review every fifteen to thirty seconds while
writing (ESTIMATE), because that is how often a function reaches a stable state, and it
costs nothing while you are mid-expression. *Reason:* a fixed timer reviews half-typed
code, and half-typed code is where the noise comes from.

### 18.2 What the reviewer receives

For the dirty symbol, assembled by the context endpoint (19.7) in a stable order so
prompt caching hits:

- The previous version of the body: from the cold store's copy at `review.lastHash`, or
  from HEAD if never reviewed.
- The current version.
- The one-hop neighborhood: callers and callees (signatures, and bodies if small), the
  enclosing class, resolved types of parameters and return, any route or table edge, the
  tests with `covers` edges to it and their `lastResult`, and the conventions whose scope
  covers it.
- The judge's answers to the pre-questions in 17.2 (contract change, risk score).

Budget: 6 to 15k tokens at the function cadence, up to 30k on save (ESTIMATE; tuned in
Phase 4).

### 18.3 The question and the answer

One narrow question: what regressions does the new version introduce relative to the
old, given these neighbors and these conventions. Not "review this code". *Reason:*
general review prompts produce style comments; a regression question produces bugs.

Output schema:

```
findings: [{
  category: logic | null-safety | contract | concurrency | resource | security | convention:<id>,
  message: one sentence,
  severity: info | warning | error,
  evidence: [{kind, ref}],        at least one graph fact, by name
  confidence: 0 to 1
}]
```

A finding with no evidence is dropped before it reaches the judge.

### 18.4 Cascades, handled by kind

The question "if I change x, can z break through an untouched y" is just transitive
dependence. Good encapsulation limits it and never eliminates it, so we do not assume
isolation. We separate the two ways a cascade happens, because each has a different and
mostly cheaper detector than a model.

- **Contract changes.** The signature, return type, or exported shape of x changed:
  `contractHash` differs. This propagates through every transitive caller, and the type
  checker finds the breakage deterministically. On a contract change the server requests
  diagnostics for the reverse dependency set and surfaces errors as findings with
  `rule: type-error` on the buildings where they occur. This is the cascade detector and
  it is more reliable than any model.
- **Behavior changes with the same contract.** x returns the same type but a different
  value, order, or side effect; `bodyHash` changed and `contractHash` did not. The graph
  cannot see this. The detectors are test-impact analysis (run the tests with `covers`
  edges to x and to its one-hop callers, 15.4) and the judge question "does this change
  what callers rely on". A yes escalates the reviewer's scope to two hops at the save
  cadence rather than silently staying at one.
- **High fan-in symbols.** A symbol with forty transitive callers is not reviewed forty
  callers deep every twenty seconds. The deterministic checks and covering tests run
  across all of them, the user is told plainly that this edit touches forty paths, and the
  deep semantic pass waits for the save or commit cadence.

Non-call coupling exists as edges so the graph sees more cascades: `shares-state`,
`queries`, `publishes` and `subscribes`. A change to x that writes a table z reads is a
real cascade that no call graph shows, and here it is one hop.

### 18.5 Three cadences, one substrate

| Cadence | Trigger | Scope | Role | Confidence floor |
|---|---|---|---|---|
| Function | Stable edit (18.1) | Dirty symbol plus one hop | Reviewer, small; judge gates | High: only findings citing a concrete graph fact |
| Save | File saved, or stable for 60 seconds | Two hops; escalated symbols | Reviewer, larger model allowed | Medium |
| Commit | Pre-commit hook or on demand | All changed symbols, their reverse dependency sets, full conventions | Designer-class model allowed | Low; this is the PR-style review |

*Reason for three:* tolerance for a false positive is set by what it interrupts. At the
function cadence it interrupts typing, at save a natural pause, at commit it is read like
a PR review. Scope, model size, and the confidence floor can each loosen exactly as the
interruption gets cheaper. The findings store dedupes across all three (16.2), so a
finding dismissed at the function cadence does not return at the save cadence for the
same `bodyHash`.

### 18.6 Noise gating, in order

1. Deterministic flags from the graph first, in the semantic state only: unresolved call
   target, unused import, caller argument count mismatch, type errors, convention
   queries. These are shown without a model and are the "find" half of find-then-judge.
   In the syntactic state every cross-file call is unresolved, so these flags are off.
2. Dedupe against open and suppressed findings for the same key and `bodyHash`, before
   any model call, so repeats consume nothing.
3. The judge decides whether each remaining model finding clears the bar for this
   cadence, with the finding's evidence, the symbol's coverage, and fan-in as state.
4. The confidence floor rises with cadence (18.5).
5. A symbol with a passing covering test needs a higher bar; a symbol with no tests and a
   route or table edge gets a lower bar. This is the one prior diff-only reviewers cannot
   have.
6. Display: a marker on the building and floor, a gutter note in the editor, never a
   stream. Findings are dismissed with one key and the dismissal is recorded.

### 18.7 Cost of the loop

DERIVED from list prices cached 2026-09-25; verify before quoting. Assumes 6 to 15k fresh
input tokens, a 4k cached prefix, about 400 output tokens, and 60 to 120 cycles per hour
after gating.

| Model class | Cost per hour of typing |
|---|---|
| Haiku-class cloud | about $0.50 to $2 |
| Sonnet-class cloud | about $1 to $4 |
| Opus-class cloud | about $2 to $8 |
| Judge (Jev) | about $0.02 |
| Local | electricity |

Per finding this is well below PR-bot pricing, because the graph does the retrieval and
the model only judges. Per day it is not trivial at the Opus class, which is why the
function cadence defaults to the smallest model that passes the labeled set.

---

## 19. Server and contract

Five pieces behind thin walls, as in the first plan, with the AI roles and the editor
added as first-class participants.

```
editor buffers ──┐
folder watcher ──┤
git (local + remote refs) ──┤──► Analyzer ──► Graph store ◄── plan / convention / annotation files
test runs, traces ──────────┘        │              ▲
                                     ▼              │ findings, proposals
                                  Server ◄──────── AI roles (judge, reviewer, designer)
                                     │
                     snapshot (HTTP) + events (WebSocket, both directions)
                                     ▼
                                  Viewer / Editor
```

The viewer never computes layout and never parses code. It draws what it is told.
*Reason:* positions are the one thing that must be identical across sessions (principle
4), and a single owner of `layout` is the only way to enforce that; and the contract is
the handshake between tracks (section 26), so a viewer that computed layout could not be
redesigned without re-testing stability.

### 19.1 Transport and envelope

One WebSocket at `/events`, bidirectional. Every frame is `{seq, t, p}`: a sequence
number, a type, and a payload. Server-to-viewer `seq` is monotonic; a gap triggers a
snapshot refetch. Viewer-to-server frames carry no `seq`. Command types are prefixed
`cmd:`; viewer-to-server types are prefixed `view:`. Frames are batched about every 50
ms.

The HTTP surface is on localhost on a random port. Every request carries a per-launch
bearer token written to a file in the user configuration directory; requests with an
`Origin` header are rejected. *Reason:* without this any browser tab could post to
`/buffer`.

### 19.2 World snapshot (HTTP GET /snapshot, JSON; binary later if needed)

Flat node list with the properties in 5.3 except `review` and `metrics` detail beyond
what lenses need. Flat edge list: `id, source, target (tagged ref), kind, weight,
confidence, status, coverage, proposedBy[]`. Plus `layoutHash`, `graphVersion`, the
machine profile (20.3), and the per-language tier state.

### 19.3 Events (server to viewer)

| Type | Payload |
|---|---|
| `patch` | `graphVersion`, `layoutHash`, `reason: edit | reflow | branch-switch | structural`, nodes added, changed, removed; edges added, changed, removed |
| `metrics` | node, `{churn90d?, coverage?, transitiveFanIn?, …}`: the carrier for metric updates |
| `effects` | node, `effects[]` |
| `finding` | the finding record (16.2), or a state change |
| `buffer-stable` | symbol, `bodyHash`, `contractHash` or null when semantic resolution has not completed. Emitted for external agents; the internal review loop consumes it directly |
| `coverage` | symbols, edges, routes with coverage values and `lastResult` from a run |
| `trace` | an ordered path of nodes with timestamps (test run or production) |
| `annotation` | annotation record |
| `proposal` | plan id, the proposal diff with provisional ids |
| `tier-state` | language, state: semantic, syntactic, structure-only |
| `crowded` | container id |

The viewer animates layout changes over 500 ms when `reason` is not `edit`, and snaps
when it is.

### 19.4 Viewer state (viewer to server, `view:state`)

`{selection[], focused, tier, visibleNodes[], pinned[], landmarks[], lens, cameraMode}`,
sent on change, throttled to ten per second. This is what lets the assistant know what
you are looking at.

### 19.5 Commands (server to viewer)

`cmd:fly-to {node, tier}`, `cmd:highlight {nodes[], color}`, `cmd:ghost {proposalId,
show}`, `cmd:lens {name}`, `cmd:select {nodes[]}`.

### 19.6 Chat references

`{type: ref, id, tier, label}` inline in assistant messages. The chat renderer turns them
into chips.

### 19.7 Local API for the editor, tools, and agents (HTTP on localhost)

```
POST  /buffer                  {path, version, edits[]}                 -> {graphVersion}
GET   /changed-since           ?v=graphVersion                           -> {symbols[], files[], edges[]}
GET   /symbol/:id                                                        -> node record incl. hashes, range, review
GET   /resolve                 ?name=path#qualifiedName                  -> {id} or {alias, tombstone}
GET   /search                  ?q=&kinds=&limit=20                       -> ranked {id, name, qualifiedName, path, kind}
GET   /neighbors/:id           ?hops=1|2&kinds=calls,imports,…           -> nodes and edges with depth
GET   /blast-radius/:id        ?depth=N                                  -> nodes with depth, capped
GET   /context/:id             ?budget=12000&include=callers,callees,types,tests,routes,tables,diff,conventions
                                                                         -> ranked snippets, stable order, byte ranges
GET   /diff/:id                                                          -> working-tree hunks for the symbol
GET   /tests/:id                                                         -> tests with covers edges, lastResult
GET   /conventions             ?scope=name                               -> applicable conventions
POST  /findings                [finding records]                         -> keys, with dedupe result per record
PATCH /findings/:key           {state?, severity?, reason?, actor: user | judge | store}   store stamps bodyHash, cadence, role, time
POST  /conventions/:id/check   {scope: name}                            -> {cost estimate}; a second call with {confirm: true} runs it
GET   /findings                ?target=id | ?state=open
POST  /proposals               {plan diff}                               -> {proposalId, provisional ids, validation}
PATCH /proposals/:id           {op: move, node, parent} | {op: delete, node} | {op: accept} | {op: reject}
POST  /query                   {raw query}                               -> selection
WS    /events                                                            -> the event stream, both directions
```

This is documented and stable so coding agents and editor hooks can send edits and read
context. It is how Claude Code hooks or any agent participate without being special.

---

## 20. Performance and machine profiles

### 20.1 Budget per component

All ESTIMATE from how the component parts behave today, to be replaced by measurements
in the phases that produce them.

| Component | Mid-size repo | Notes |
|---|---|---|
| Electron editor shell | 300 to 500 MB RAM | Same as VS Code |
| tsserver or Pyright | 0.5 to 1.5 GB RAM each | Same as VS Code with those extensions; started lazily |
| In-memory graph, about 100k symbols | 100 to 300 MB RAM | Typed arrays for adjacency keep it at the low end |
| SQLite cold store | Negligible | Disk, asynchronous |
| The map | 100 to 200 MB VRAM | Instanced meshes at 100k buildings are routine; floors at tier 3 multiply this and need level of detail |
| Local reviewer, 7 to 8 B at 4-bit | 5 to 6 GB VRAM or unified memory | The only genuinely new demand |
| Local reviewer, 14 B at 4-bit | 9 to 10 GB | Noticeably better |

Without a local model this is a normal editor's footprint, about two to four gigabytes,
which is VS Code plus tsserver plus a browser. Any laptop from the last five or six years
with sixteen gigabytes runs it. Eight gigabytes is tight for the same reason it is tight
for VS Code on a large TypeScript repo, and the mitigation is the same: lazy language
servers and the syntactic tier on very large repos.

### 20.2 Where "most modern computers" splits

Review at the function cadence needs prompt processing of a few thousand tokens plus a
few hundred output tokens in a handful of seconds.

- **Discrete GPU with 8 GB or more, or Apple Silicon with 16 GB or more:** all three
  roles can run locally.
- **Integrated-GPU laptops:** the judge role can run locally on a 1 to 3 B model, since
  it is a short classification with almost no output; the reviewer binds to a cloud
  provider or to the save cadence only, where tens of seconds is acceptable.
- **Everyone:** the full city, deterministic checks, type diagnostics, conventions as
  queries, and coverage, because none of that touches a model.

### 20.3 Machine profile

At startup the server measures available memory, GPU and VRAM, and core count, and picks
defaults: map quality (instance count before level of detail, label density), frame rate
caps, and which cadences are enabled. It *suggests* a provider binding per role in the UI
and never applies one. The profile is in the snapshot so the viewer can adapt. The user
can override any default.

### 20.4 Always-off by default

Language servers start when a file of their language is opened or when a cold index is
requested, and stop after ten minutes idle. The map renders on demand. Models run only
when a role is bound and an event fires. The syntactic-only mode is a first-class state,
not an error.

---

## 21. Privacy

Nothing leaves the machine unless a provider is bound to a role for this repository.
Each binding has:

- a redaction list (path patterns and secret patterns never sent). *Reason:* repositories
  contain secrets, customer data in fixtures, and vendored third-party code the team has
  no right to transmit, and the exclusions file (6.6) is not the same list, because a
  file can be worth indexing and still not be sendable;
- an audit log of every request: role, provider, byte count, the node names included (by
  `path#qualifiedName`, since ids are local and change on re-link), the time. *Reason:*
  "what left the machine" must be answerable per request after the fact when a customer's
  security team asks, and it is what makes the opt-in verifiable rather than trusted. It
  is also how a finding is traced back to the request that produced it;
- a per-role toggle, so a team can allow the judge and forbid the designer.

Every role can be bound to a local provider. The city, deterministic checks, convention
queries, type diagnostics, coverage, plans, and annotations never need a network. This is
a selling point and goes on the first slide to a commercial customer.

---

## 22. Licensing

All core components are MIT, BSD, or Apache. Language servers and linters run as
separate processes, so even a weak-copyleft server never links into our code. A license
audit with a software bill of materials runs before any release.

| Component | License | Status |
|---|---|---|
| tree-sitter core | MIT | Individual grammars vary; audit each one bundled |
| TypeScript, tsserver, and the native port | Apache-2.0 | Verified 2026-10-08 |
| Pyright | MIT | Pylance is the proprietary one; do not confuse them |
| scip-typescript, scip-python | Apache-2.0 | |
| gopls | BSD-3-Clause | |
| rust-analyzer | MIT or Apache-2.0 | |
| Eclipse JDT LS | EPL-2.0 | Verified 2026-10-08; separate process only, never linked or modified |
| JetBrains Kotlin LS | Apache-2.0, partly closed source as of 2025 | Check current status |
| OmniSharp, Roslyn | MIT | |
| clangd | Apache-2.0 with LLVM exception | |
| ESLint, Ruff | MIT | Lint enforcement, as processes |
| graphology, Three.js, react-three-fiber, Electron, Monaco | MIT | |
| SQLite | Public domain | |
| OpenTelemetry | Apache-2.0 | |
| tbls (database introspection, Phase 9) | MIT | |
| ExplorViz (reference code) | Apache-2.0 | Usable |
| CodeCharta (reference code) | BSD-3 | Usable |
| Sourcetrail | GPL-3.0 | Reference only, never copy code |
| CodeQL | Free for open source only | Out |
| Semgrep engine | LGPL-2.1; some rule sets carry extra terms | Process only, audit rules |
| Jev, cloud model providers | Commercial terms of service | Optional layers |

---

## 23. Repository layout

One monorepo, TypeScript throughout, with these packages and owners (D is the design
track, P is the plumbing track):

| Package | Owner | Contents |
|---|---|---|
| `contract` | P | TypeScript types and JSON schemas for every message in section 19, the finding, convention, and plan file schemas, and the effect enum. Versioned; a breaking change bumps the major version |
| `fake-server` | D | Implements the full section 19 surface over the fake city generator, including a patch stream with every `reason`, so the viewer is developed against the real transport from day one |
| `server` | P | Analyzer, store, layout, review loop, provider interface, local API. Runs as a child process of the editor shell on a random port announced through the token file |
| `viewer` | D | The map, lenses, effects, navigation, chips, ghosts |
| `editor-shell` | shared | Electron window for the map, and later the embedded Neovim renderer and the morph (D); the durandal.nvim bridge module in the durandal.nvim repo, save and watch, and the language-server client for the semantic tier (P). See section 32 |
| `packs/typescript`, `packs/python` | P | Language packs (6.4) |

The first plan's server was to grow from an existing server. Whether any of that code is
reused is an open decision (section 29); the contract does not depend on it.

---

## 24. Phases

Each phase ends with something that runs on the second screen. "Who" is D, P, or both.

| Phase | Build | Who | Demo moment | Done when |
|---|---|---|---|---|
| 0. Contract and fake city | The `contract` package; the fake server and generator producing everything in section 13; the viewer rendering it | P writes contract, D builds generator, fake server, and viewer | The design track designs against it before any real analysis exists | Viewer renders, zooms, morphs into a fake editor, shows ghosts and chips, and survives a patch stream with every `reason` |
| 1. Two-tier analyzer | tree-sitter tier with incremental reparse, scip cold index, language server tier for TypeScript and Python, identity rules, reverse dependency sets, patches with graph version, exclusions, git churn, owners, and `co-changes` edges, degraded modes, the route adapter and the React adapter for the demo repo's stack | P | Edit a file, watch the patch arrive in under a second | `imports` and `calls` edges reach precision and recall of 0.95 or better against the scip index of the demo repo; both identity rules (file rename, in-place symbol rename) pass a scripted test that preserves ids (the same test is extended to layout in Phase 3); two cold indexes of the same commit produce identical graphs |
| 1b. Remaining adapters | The framework adapters in 6.5 except the ORM adapters (Phase 9) and the HTTP-client `requests` adapter (Phase 10); for the Python pack this includes Django, Flask, and FastAPI route and state adapters, with SQLAlchemy's `queries` edges arriving in Phase 9 | P | Each adapter's edges appear on a fixture repo | Each adapter has a fixture and a test |
| 2. Query bar and blast radius | Hot and cold store, the algorithms in 7.3 including search and dead code, raw query grammar, saved questions, the in-memory attach mechanism, a minimal findings store (key, target, open state) holding type diagnostics as the first findings | P | Rename a symbol, see everything that breaks before saving | The saved questions return correct results on the demo repo in under 50 ms, verified against a hand-made answer key |
| 3. 2.5D map with editing in place | Layout with slack and initial pack, tiers, locked camera plus tilt plus free fly, breadcrumb, landmarks, trails, fuzzy jump, peek, compare, height lenses, tier 4 editor morph, harbor, the Monaco host and buffer bridge | D leads, P supplies layout and bridge | First stakeholder demo: fly through the real repo and edit without leaving the map | Recognizable and stable across a day of edits with no automatic reflow; sixty frames per second while interacting at the mid-size target; a memory budget per component is recorded |
| 4. Live substrate | Changed-since, context endpoint, the full findings store (states, reasons, dedupe) extending Phase 2's, labeled-set capture, judge and reviewer roles, provider interface with a local binding, structured output handling, the gates in 18.6 | P | Finish a function, see a finding within twenty seconds; dismiss it; it never returns for the same body | Dismissed findings never return for the same key and hash; noise rate measured on the labeled set |
| 5. Tests and coverage | Test nodes, covers edges, coverage ingestion, test runner integration, traced test runs, `observed-call` edges, coverage lens | P, D for the hollow floors | Hollow floors fill as tests run; an integration test lights a road | End-to-end tests light routes; Python traced runs produce symbol-level edges |
| 6. Attached nodes | File persistence for annotations, conventions with all three enforcement modes, plan files, remote-ref reading and diffing, ghost rendering and ghost districts, reconciliation, stale fading, rename write-back | P, D for ghosts | Pull, see a teammate's plan as ghosts, see where it overlaps yours | Plans and conventions survive re-analysis and a branch switch; a renamed target's references are rewritten in the files |
| 7. Assistant | Chips, viewer state as context, fly-to, natural-language queries, plan mode with proposals and drag edits, architecture smell catalog, designer role, convention mining with judge scoring | P, D for chips and ghost editing | Describe a feature, watch it appear as ghosts, click into every part, let an agent build it and watch the city update | Every reference resolves or is visibly stripped |
| 8. Git time and risk | Code time slider from `git log --name-status`, two-commit compare, churn lens, co-change lens | P, D | Watch the city grow commit by commit | Slider works end to end |
| 9. Databases | ORM adapters, read-only introspection via tbls, warehouse district, foreign-key roads | P | Click a table, see every file and finding that touches it | Three evidence sources merge without duplicates |
| 10. Workspace tier and clusters | Tier 0 from manifests, external services, `requests` cross-language roads, external coupling lens, cluster suggestions | P, D | Zoom out past the service, see the stack | Second repo added without changing anything else |
| Later. Ops view | Section 31 | Both | The first plan's showpiece | Routes, files, and tables light under load |

Phase 0 and Phase 1 run in parallel. Phase 1b runs alongside Phases 2 and 3. Phase 4
depends on 1 and 2 only, so it can begin while 3 is being polished. Phases 5 and 6 can run
in parallel. The user study in 25.1 is a gate after Phase 5.

---

## 25. Acceptance targets and validation

### 25.1 Tasks

Measured after Phase 5 on the demo repo with about five developers against a baseline of
file tree plus grep in the current editor:

1. Open the handler for route X.
2. List everything that breaks if symbol Y is renamed.
3. Find the most central untested file in district Z.

Done when the city is faster on all three and nobody is lost (every participant can say
where they are at any moment).

### 25.2 Performance targets

- **Mid-size repo** (a few thousand files, about 100k symbols): syntactic patch within 30
  ms, semantic patch under one second after the pause, sixty frames per second while
  interacting, cold index in tens of seconds using the scip indexer.
- **Large repo** (tens of thousands of files): loads and navigates with degraded but
  working performance; the syntactic tier may be the default.
- **Memory:** a stated budget per component measured on a sixteen-gigabyte laptop with
  the editor open, set in Phase 3 and enforced after.

Past the large target is the fleet tier and a later problem. These are targets, not
ceilings; their purpose is to make the architectural bets testable.

### 25.3 The labeled set

From Phase 4 on, every dismiss, suppress, or accept on a finding is recorded with the
finding key, `bodyHash`, cadence, role, and actor. Every convention compliance decision a
person makes is recorded the same way. This set validates judge thresholds, tunes the
confidence floor per cadence, and is the evidence for "the reviewer is quiet enough".
Without it every threshold is a guess.

---

## 26. Division of labor

**Design track.** The visual language for tiers, lenses, effects, ghosts,
harbors, and coverage. Level-of-detail rules. The locked camera, tilt, free fly, and the
morph from floor to editor. Labels, picking, breadcrumb, landmarks, trails, peek cards,
chips, ghost drag editing. The fake city generator and fake server. The Monaco host and
tabs. Working in react-three-fiber against the contract.

**Plumbing track.** The contract package. Analyzer tiers, language packs and adapters,
graph store, layout engine, server, findings store, provider interface, review loop, plan
and convention loaders, coverage and trace ingestion, the local API, the query language,
the buffer bridge from Monaco model events to `/buffer`, save and watch, and the shared
language-server client.

The contract in section 19 is the handshake. Either side can be rebuilt without the other
noticing.

---

## 27. The demo repo

- You know it well, so you can catch the tool lying. The only hard rule.
- An Olifant project using a pack, so the project model and rules exist (section 32.4).
- Python first, then Rust, then TypeScript, following the packs that exist; two languages
  is better, because then the harbor, the `requests`
  roads, and the workspace tier have something to show.
- Mid-sized, roughly 200 to 2000 files.
- Real git history, dozens of commits at least, more than one author so owners exist.
- A local test suite, so coverage, traced runs, and the runner integration exist.
- Conventions you can articulate, so the convention lens has something to check.
- An HTTP API and a database, so route and table edges have something to find.
- Runs on your machine, so traced test runs are possible.

The OpenTelemetry demo application (many services, several languages, instrumentation
pre-wired) is a stand-in for the ops view only. It does not replace your own repo for
checking truth.

---

## 28. Risks, stated plainly

- Semantic edges need the language's dependencies installed. Without them the city drops
  to the syntactic tier and must say so.
- Python's dynamic patterns defeat static resolution. Framework adapters, the confidence
  lens, and traced test runs fill the gap. Python shifts weight from static to observed.
- A function-cadence reviewer lives or dies on noise. The gates in 18.6 are not optional,
  and the labeled set is how we know.
- No published results exist for typed-decision models on source code. Thresholds are
  validated on our own labeled set before any threshold is trusted.
- Local review at the function cadence needs a GPU. On CPU the cadence stretches to the
  save cadence.
- Local models produce malformed output sometimes. The loop drops the cycle rather than
  showing prose.
- Clustering is unstable across edits. It is a lens, never the base structure.
- Path-based identity breaks on rename. Opaque ids and re-linking are required from
  Phase 1, not retrofitted.
- Large proposals need their own ghost layout. A thirty-file package cannot be crammed
  into slack.
- The route index per framework will always have gaps. Traced test runs fill them.
- Symbol-level observed edges exist only where a tracer can see functions (Python). For
  TypeScript, traced runs give routes, tables, and handler files.
- Floors multiply instance counts at tier 3; level of detail is not optional.
- Licenses: everything core is permissive, language servers and linters are processes,
  CodeQL is out, Sourcetrail is reference only, and an audit runs before release.
- The first plan's team brief changed. The design track's work moved from free-fly city and
  production damage effects to 2.5D with a locked default camera, in-place editing,
  ghosts, and harbors. This document is that brief.

---

## 29. Decisions still open, with the default we will use

| Decision | Default unless someone objects |
|---|---|
| Demo repo | To be chosen this week against section 27 |
| Editor component | Neovim, via durandal.nvim: companion window first, embedded GUI shell second (section 32). Monaco is dropped |
| Reuse of the first plan's existing server code | Reuse only what fits the `server` package and its license; the contract does not depend on it |
| Raw query grammar | The shape in section 14; finalized in Phase 2 |
| Annotations: per person or shared | Shared, versioned in the repo; per-person overlay later if asked |
| Findings: per person or shared | Per person in the cold store; shared only through the commit cadence |
| Stale plan threshold | 30 days since `updated`, or branch merged |
| Which remote refs are read for plans | Branches updated within 30 days, tags excluded |
| Which local model server to document first | Ollama, because it is the one most developers already have |
| Judge role at launch | Jev when a person binds it under the repo's privacy policy; the local reviewer fallback otherwise |
| Memory budget numbers | Set from Phase 3 measurements |
| Debounce for the semantic tier | 500 ms, tuned in Phase 1 |
| Stable-edit pause for review | 2.5 seconds, tuned in Phase 4 |
| Slack per container | 15 percent, tuned in Phase 3 |
| Ubiquitous-package collapse threshold | Imported by 80 percent or more of a service's files |
| Trace retention | 7 days of test-run traces |
| Whether the first workspace demo uses two of our repos or one plus the OpenTelemetry demo | Two of our repos |

---

## 30. Glossary

- **Tier:** a zoom level with its own representation, derived by the viewer from kind
  and depth (section 9).
- **Region:** which part of the map a node lives in: main, harbor, warehouse, attached.
- **Lens:** a viewer toggle that changes what height or color encodes (section 10).
- **Effect:** a visual tied to a graph query, from a closed set (12.3).
- **Harbor, berth:** the edge of the map where external packages and services live.
- **Slack:** reserved empty area in a container for insertion without reflow (section 8).
- **Ghost:** geometry for a proposed node or edge (8.4, 16.4).
- **Attached node:** annotation, finding, convention, or plan (section 16).
- **bodyHash, contractHash:** hashes that distinguish behavior changes from contract
  changes (5.3, 18.4).
- **Judge, reviewer, designer:** the three AI roles (17.1).
- **Cadence:** function, save, commit (18.5).
- **Labeled set:** recorded human decisions on findings and conventions (25.3).
- **Semantic, syntactic, structure-only:** analyzer states per language (6.8).
- **Editing plan:** the one plan open for editing on a machine (16.4).
- **Name reference:** `path` or `path#qualifiedName`, the only identity that crosses
  machines (5.4).

## 31. What the ops view will be, when it returns

Everything in the first plan about production traffic: an OpenTelemetry-compatible trace
endpoint accepting both old and new attribute names, a production route index, traffic
as shader-driven particles, `observed-call` edges between services with counts, declared
versus observed integrations at tier 0, production damage effects (fire on error rates,
smog on latency, cobwebs on unused tables), trace camera rides, dead zones (structure
minus traffic), and a traffic time slider with retention as a setting. It attaches to the
same graph, uses the same `trace` event that traced test runs use from Phase 5, and lights
up services, routes, handler files, and tables, which is what auto-instrumentation
reliably carries. Function-level production heat remains roadmap by one of two routes: a
tiny opt-in hook added to each service, or the OpenTelemetry profiling signal once it
leaves alpha. The stack-root-to-source-root mapping from 15.3 applies here too. None of
it changes the navigator.

---

## 32. Integration with Olifant and Durandal

This section was added after reading the two existing repositories under `sorcererdev`:
`olifant` (Haskell, Apache-2.0, about 15,000 lines plus six packs, 420 commits) and
`durandal.nvim` (Lua, a Neovim plugin that is a thin client of `olifant lsp`). It
corrects two assumptions the rest of this document made before those were read, and it
names what Leyline should consume from Olifant rather than rebuild.

### 32.1 What already exists

**Olifant** is a conventions engine. Conventions are written as data in packs:
generators (`generator.toml`: typed inputs, edits at anchors, composition), rules
(`rules.toml`: an ast-grep query, a message, a severity, and generators that fix it), owned
regions, and language adapters (`languages/<name>.toml`: file globs, a tree-sitter grammar
via ast-grep, anchor phrases, hole kinds, and a compiler check command). Packs exist for Elm,
Rails, Redwood, Rust with htmx, Python with htmx, and Olifant's own source. Models fill only
typed holes, through an OpenAI-compatible endpoint (Ollama) or Anthropic, with every fill
parsed and compile-checked. A `Decide` unit already wraps Jev-style typed decisions with
validated answers and "unsure" always allowed. Recognition classifies hand-written code as
an instance of a generator, with a labelled corpus per pack.

`olifant lsp` is a language server that holds every open buffer as an overlay, serves many
projects per session (nearest `.olifant/` wins), debounces slow work at 300 ms, caches
answers, cancels superseded work, and ties edits to document versions. It implements the
standard diagnostic, code action, inlay hint, hover, completion, and inline completion
requests, plus custom `olifant/*` methods. One of those is **`olifant/model`**: a project
model in a vocabulary every pack shares (`service, command, query, port, adapter, resource,
model, test, page`, related by `uses, implements, calls, covers`), built from each pack's
`model.toml`, with stable ids of the form `project:billing/commands/cancel_invoice`. Its
documentation says: "Nothing draws the model yet: it is the seam a view of the whole system
builds on."

What Olifant does **not** have: a symbol table, cross-file references, a real call graph
(its `callersOf` is a text search), any language server client, or a database. It parses
through the ast-grep command line, not a library.

**Durandal** is the editor side of the product, and today that is Neovim. `durandal.nvim`
starts `olifant lsp`, forwards buffers to it, and renders its answers: the action menu,
hints, ghost text, follow-ups, the generate picker, rule findings as diagnostics.

### 32.2 What this changes in the plan

Two assumptions were wrong and are corrected here. Where this section conflicts with an
earlier section, this section wins.

**The editor is Neovim, not Monaco in Electron.** Sections 11.5, 23, 26, and 29 assumed a
web editor component. Durandal's editor is Neovim, and durandal.nvim and olifant are
investments to keep, not replace. Two integration shapes are possible and both are
supported by the contract in section 19:

| Shape | What it is | What you get | What you lose | When |
|---|---|---|---|---|
| A. Companion window | The city is an Electron window beside Neovim. A small durandal.nvim module forwards buffer edits, cursor position, and the current file to the Leyline server over a local socket, and executes jump commands from it | Everything in this plan except the morph: zoom, lenses, queries, findings, ghosts, chips, and click-to-jump in both directions | Tier 4 is "jump to Neovim" rather than the floor becoming the editor; the docked strip lives in the companion window | Phase 3 |
| B. Durandal GUI shell | An Electron shell that embeds Neovim (`nvim --embed`, rendered through its UI protocol on a canvas) next to the map. durandal.nvim and olifant run unchanged inside it | The morph: tier 4 becomes the embedded Neovim grid at the symbol, in one surface with the map | Building or adopting a Neovim GUI renderer; precedents exist in Electron and native, licenses to verify | Phase 3b, after A ships |

**Decision: A first, B as the shell the IDE grows into.** *Reason:* A costs a Lua module
and a socket and risks nothing that exists. B is the product vision in section 9 and is
reachable without touching Olifant or durandal.nvim, because the editing engine stays
Neovim. Monaco is dropped. The `editor-shell` package in section 23 becomes: for A, the
Electron window plus the durandal.nvim bridge module (Lua, in the durandal.nvim repo); for
B, the same plus the embedded Neovim renderer. Keybindings in 11.2 apply when the map
window or pane has focus; inside Neovim, durandal.nvim maps `F12`-family and a "show on
map" command to Leyline requests.

**Conventions are Olifant's, not a new schema.** Section 16.3 defined a convention node
with its own file format and three enforcement modes. Olifant already has all three, with
tests, a book, and packs:

| Section 16.3 said | Olifant already has | What Leyline does |
|---|---|---|
| `enforcement: query` over a selector | A rule in `rules.toml`: `files` globs plus an ast-grep `match` or `missing` | Imports each rule as a convention node scoped by its `files` glob; takes findings from `textDocument/diagnostic` (source `olifant`, code = rule id) as findings with `rule: convention:<id>` |
| `enforcement: lint` | A language adapter's `[check]` command | Same path: compiler and lint findings arrive as diagnostics |
| `enforcement: judge` | `Decide` and recognition: typed questions, validated, with an unsure answer | The judge role calls Olifant's decider for convention questions rather than Jev directly, so one `[model]` config governs both |
| Exemplars | A generator's fixture app and `exemplar = "fixture:…"` | Exemplar links point at fixture files |
| Mining, human acceptance | Recognition with a labelled corpus and `olifant/recognitionFeedback` | The conventions lens shows recognition bands; acceptance feeds the corpus |
| Convention file format under `.leyline/conventions/` | Packs and `.olifant/` | Deleted. Leyline writes no convention files |

The conventions lens (section 10) colors districts by Olifant rule findings. The reviewer
(section 18) inherits the rules whose `files` glob covers the symbol and cites them by id.
Section 16.3's schema is withdrawn.

**Proposals have a second source: generator plans.** An Olifant generator's plan
(`olifant/plan`, or `olifant gen --plan`) is a list of files created and edits inserted,
before anything is written. That is a proposal in the sense of section 16.4. Leyline
renders a planned generator run as ghost buildings and floors before `<CR>` applies it, so
"preview this generator on the map" is the first ghost feature to ship, ahead of AI plan
mode, and it needs no model.

**The project model is a first-class layer.** `olifant/model` gives Leyline typed
architecture elements and relations that no language server can derive: which file is a
command, a port, an adapter, which adapter implements which port, which test covers which
command. Leyline imports it as follows:

- Each element attaches to the file or symbol at its `path` and `line`, adding an
  `element` property (`kind`, `id`) to that node. Buildings are colored by element kind
  when the project-model lens is on, and districts are labelled by their dominant kind, so
  a ports-and-adapters architecture reads directly off the map.
- Relations become edges: `uses` and `implements` are new edge kinds at confidence 0.9,
  `calls` maps onto the existing `calls` kind at 0.9 (it is convention-derived, not
  semantic, so semantic confirmation raises it to 1.0), and `covers` maps onto `covers`
  at 0.9.
- Element ids are stable across machines by construction, so they are a valid name form
  for cross-machine references (5.4) alongside `path#qualifiedName`.
- The layer-order annotation (16.1) can be derived from element kinds for packs that
  follow ports and adapters: commands and queries above ports above adapters.

**One model configuration.** `[model]` and `[model.backends.*]` in `.olifant/config.toml`
are the source of truth for providers. Leyline' role bindings (17.1) name a backend
from that table rather than carrying their own endpoint configuration. The privacy policy
in section 21 is enforced on both sides against the same list.

**Packs are shared.** A Leyline language pack (6.4) lives inside the Olifant pack
directory as `graph.toml`: the symbol-kind query file for the vendored grammar, the
language server launcher, `fileKind` rules, and test conventions. `model.toml` is already
the architecture-level framework adapter. The vendored tree-sitter grammars are reused;
Leyline links tree-sitter as a library rather than shelling out to ast-grep, because
incremental reparse per keystroke needs the tree in memory.

### 32.3 Process topology

```
Neovim ──stdio──► olifant lsp (Haskell): buffers, rules, generators, model, decide
  │
  └─socket──► leyline server (TypeScript): graph, layout, analyzer tiers, review loop
                 │                 ▲
                 ├──► tsserver / Pyright / rust-analyzer (semantic tier)
                 └──► Electron window: the map (shape A) or the shell (shape B)
```

Neovim is the hub. durandal.nvim already attaches to every buffer for Olifant; the bridge
module adds an `on_lines` forward to the Leyline server as `/buffer` edits, sends
cursor and file changes as `view:state`, relays `olifant/model`, diagnostics, and plan
previews on project load and on change, and executes `cmd:fly-to` by jumping. The
Leyline server never talks to `olifant lsp` directly, because that server has one
client over stdio. If a second transport is ever wanted, it is an addition to Olifant, not
a requirement.

The Leyline server stays in TypeScript as a sibling process. *Reason:* the viewer is
JavaScript regardless, graphology and the tree-sitter library bindings are mature there,
and keeping Olifant unchanged is the cheapest way to protect it. Pyright appears twice,
once as Olifant's checker through `uv` and once as the semantic tier; they are separate
processes and do not conflict.

### 32.4 Changes to phases and the demo repo

- **Phase 0** adds the durandal.nvim bridge module and shape A's window to the fake city
  work: the design track's fake server speaks to a real Neovim from day one.
- **Phase 1** adds the `olifant/model` importer and the Olifant diagnostics importer. The
  Python pack comes first, because Olifant's `python-htmx` pack exists and has a fixture
  app with tests and a model; Rust is second, because `rust-htmx` exists and
  rust-analyzer is strong; TypeScript follows through the Redwood pack. This replaces
  "TypeScript or Python first" in sections 6.4 and 27.
- **Phase 3** ships shape A. Phase 3b, after it, ships shape B.
- **Phase 6** drops the conventions file format and keeps plans and annotations under
  `.leyline/`. Generator-plan ghosts move into Phase 3, since they need no AI.
- **Phase 7**'s judge calls go through Olifant's decider for convention questions.
- **The demo repo** must be an Olifant project with a pack, so `olifant/model` and rules
  exist. The `python-htmx` fixture app is too small to need zoom; the demo repo is a real
  project that has adopted the pack, or the sandbox grown by `scripts/slice-python.sh`.

### 32.5 What stays open

- Whether shape B adopts an existing Electron Neovim GUI or builds a renderer. Verify
  licenses before adopting.
- Whether the review loop's findings should also be surfaced through Olifant's diagnostics
  so Neovim shows them in the gutter without a second client. Recommended: yes, through
  the bridge, as plain Neovim diagnostics from the Leyline source.

### 32.6 Making the city first class in Olifant and Durandal

Sections 32.1 to 32.4 make Leyline a sibling that reads from Olifant. Nothing in
either repository knows it exists; the only hook is the project model's documented seam.
First class means two more things: Olifant reads from the city, and the product names the
city as its third piece. This section lists what that takes, cheapest first, and when.

**Product and surface.**

- The city is Montjoie, with a repository `montjoie` under the same org, beside `olifant`
  and `durandal.nvim`. Check the name on GitHub, npm, and crates before publishing, since
  it is a common French word. (Written of the name Montjoie; the project is now Leyline.) The user book gets a chapter after "The language server", and the
  internals book a unit entry for whatever Olifant gains below.
- `.olifant/config.toml` gets a `[view]` table: `enabled`, the socket path or port, and
  which lenses are on by default. Absent means off, so projects that never adopt the view
  see no change.
- `olifant doctor` checks whether the view server is running and answering, the way it
  checks ast-grep and the model backend, and says how to start it.
- The bridge module lives in durandal.nvim as a documented feature with its own
  `:checkhealth` lines, not as a fork.

**The seam, made explicit.** Three small additions on the Olifant side turn "read from
Olifant" into a supported interface:

- `olifant model --json`: a CLI command over the existing `App.projectModel`, so
  Leyline can index a project without Neovim in the loop (cold index, CI, agents).
- Elements carry a byte range, not only a line, so the view attaches each one to the exact
  symbol and survives edits above it.
- `olifant lsp` pushes `olifant/model` changes and plan previews as notifications
  (`olifant/modelChanged`, `olifant/planPreview`), so the city updates when a generator
  runs or a `model.toml` reloads instead of polling.

**Olifant consuming the graph.** This is what makes the city part of the engine rather
than a picture of it, because it makes Olifant better at its own job. Olifant's queries
today are globs, ast-grep rules, compiler output, and any command that prints JSON. Its
rules are therefore file-local: "commands must not import Diesel" is expressible; "no
command may reach an adapter through any path" is not. The graph answers the second kind.
Two levels:

| Level | What | Cost | When |
|---|---|---|---|
| Command query bridge | Leyline ships `leyline query <raw query> --json`. Olifant's command queries call it, so a rule, a `one_of` choice list, or a `model.toml` relation can be a graph query with no Haskell change. "Ports this service has" becomes a graph walk instead of a glob | A CLI entry point in the `server` package | Phase 2, with the query bar |
| Native `GraphQuery` | A fifth variant in Olifant's `Query` type beside glob, command, AST, and uncovered, speaking to the view server over its socket. Rules gain cross-file reach, recognition gains call-graph features to classify with, generators can anchor on relationships (`after the last caller of X in this file`) rather than only on file structure | A unit in Olifant: parse, run, cache, and a `noGraph` port for tests | Phase 6, with conventions |

*Reason for the order:* the bridge proves the queries are wanted before Olifant takes a
dependency; the native variant removes a process spawn per query and lets the catalog
cache graph answers like any other.

**The strangler workflow is the first customer.** Olifant's migration tooling already asks
which functions read or write which tables and names a rewritten definition's callers,
using text search. The graph answers both exactly: `queries` edges for tables,
`calls` edges for callers. The city draws the migration as it happens: the legacy district
shrinking, each `olifant:switch` as an effect on its building, the switched function's
new home lit. This is the first place a native `GraphQuery` pays for itself.

**Dogfooding.** Olifant has a pack for its own source with a project model
(`packs/olifant-dev`). The first real city is Olifant itself, with Haskell at the
syntactic tier (there is a grammar) and `haskell-language-server` as the semantic tier if
it proves worth the memory. If the view is useful on the engine that produces it, the
argument is made.

**Sequencing.** The sibling integration (32.2 to 32.4) ships first, because it changes
nothing in Olifant and proves the city on a real project. The command query bridge ships
with it in Phase 2, since it costs nothing and gives Olifant cross-file rules at once. The
`[view]` table, the doctor check, the model notifications, and the book chapter land in
Phase 3 with the companion window. The native `GraphQuery`, ranges on elements, and the
strangler integration land in Phase 6. After that the city is part of the build, not
beside it.

## 33. The city on Olifant itself

Section 32.6 says the first real city is Olifant. This section walks that city tier by
tier, using what the repository actually contains, so that the design track has a concrete target
and so that the first demo answers questions the team already has about its own code.
Where a detail depends on what the `olifant-dev` pack declares, it says so.

### 33.1 What the analyzer sees

The repository has one service, `olifant`, with about 150 Haskell files under `src/` and
`app/`, roughly 15,000 lines of library code with specs beside the units they test, plus
`packs/` (about 700 files: six packs, each with generators, fixture apps, language
adapters, and tests), `book/`, and `scripts/`. The fixture apps are real programs in Elm,
Rust, Python, Ruby, and JavaScript, so the city is polyglot from the first index.

Tiers per language on a developer's machine: Haskell at the semantic tier through
`haskell-language-server` when the project has been built, otherwise syntactic with the
tree-sitter Haskell grammar; the fixture apps at the syntactic tier unless their
dependencies happen to be installed, which makes them the first live demonstration of the
sketch-style degraded rendering (12.3, `syntactic-only`). Exclusions: `dist-newstyle`,
the `olifant-test-cache` directories, and the vendored Elm grammar's C source.

### 33.2 Tier 0 and the harbor

One region, `olifant`. The harbor around it is where this city is unusual, because
Olifant's design is to shell out rather than link:

- **Package berths:** `lsp` and `lsp-types`, `megaparsec`, `toml-parser`, `aeson`,
  `regex-tdfa`, `hspec` and `hedgehog`. The `lsp` berth has one thick road, from the `Lsp`
  unit, which is the point: the protocol touches one file.
- **External-service berths:** `ast-grep`, `cargo`, `uv` with `pyright`, `elm`, `ghc`,
  `git`, and `curl` to the configured model backend. Every road to these starts at the
  `Process` unit, so the single building that talks to the outside world is visible at a
  glance, and "what runs a subprocess" is one click on that berth.

### 33.3 Tier 1: the service

Districts are the top-level directories: `src/Olifant` (by far the largest), `app`,
`packs`, `book` (colored as docs), `scripts`, and the dot-directories collapsed. Inside
`packs`, blocks are the six packs, and inside each pack the fixture app is its own block
with its own language color.

The roads between districts say what the internals book says in its units table: `app`
imports `src/Olifant`, nothing imports `app`, `packs` is reached only by the test suite's
`covers` roads, and `book` has no roads at all. The district order for the layer-violation
smell derives from the units table itself (33.4), so a road from a low unit to a high one
would draw against the grain.

### 33.4 Tier 2: the library district

This is where the city earns its keep. The book describes the library as units, each a
facade file plus an optional directory of internal modules, with an explicit bottom-up
import order. The map draws exactly that:

- Single-file units (`Naming`, `Toml`, `Glob`, `Rules`, `Region`, `Newness`,
  `Migration`, `Decide`, `Catalog`, `ProjectModel`, `App`, `Output`, `Cli`, …) are
  buildings directly in the district. Units with internals (`Server`, `Language`,
  `Generation`, `Recognize`, `Template`, `Generator`, `Anchor`, `Preview`, `Process`,
  `Cli`) are blocks containing the facade building and its internal buildings.
- Under the **size** lens, `Lsp.hs` is the tallest building at about a thousand lines,
  then `Cli.hs`, `App.hs`, `Catalog.hs`.
- Under the **blast-radius** lens the picture inverts: `Template`, `Toml`, `Naming`, and
  `Language` become the towers, because nearly every unit depends on them transitively.
  `App` and `Server` are wide, not tall: they import almost everything and almost nothing
  imports them. That is the layering the book promises, now checkable by eye.
- Every unit's spec sits beside it, so each building has a covering test and the floors
  render solid. Two exceptions the book itself names: `Fill` and `Suggest` have no spec of
  their own and are covered through others, so they render hollow until a coverage report
  says otherwise. `GeneratorTesting` is called only by its spec and not by the CLI, so the
  dead-code query flags it and it renders boarded up. These three are the first findings
  the team can check against what they already know.
- Under the **risk** lens the strangler work lights up: `Migration`, `Newness`, and the
  parts of `Server` and `Cli` the recent commits touched carry scaffolding, because they
  have the highest ninety-day churn.
- `olifant.cabal` is a config-colored building whose module lists are owned regions.
  When a unit file is added, the region refresh edits it, and the road from the new
  building to `olifant.cabal` appears with the `patch`.

### 33.5 Tier 3 and 4

Zoom into `Lsp.hs` and its floors are the handler registrations and the position
helpers, with incoming roads from nothing and outgoing roads into `Server`, `App`,
`Output`. Zoom into `Server.hs` and the floors are the feature functions the book lists,
each with its callers from `Lsp` on one face and its callees in `Server/*` on the other.
Tier 4 jumps to Neovim at that function, or, in the GUI shell, becomes it.

### 33.6 The project model layer

The `olifant-dev` pack declares a project model, and its elements are the units
(`haskell:unit`). With the project-model lens on, each unit building is labelled as an
element and the relations the pack declares are drawn at confidence 0.9. If the pack's
`model.toml` declares `uses` between units, those roads overlay the import roads and agree
with them; where they disagree, the convention is out of date or the code is, and the map
shows which.

### 33.7 Conventions, ghosts, and plans on this repository

- **Conventions.** The pre-merge hook runs `olifant check`, which checks the owned regions
  and any rules the `olifant-dev` pack declares. Those become convention findings on the
  map, and the conventions lens colors the library district by them. A stale module list
  is a notice on the door of `olifant.cabal`.
- **The first ghost needs no AI.** Run the pack's own generator, `olifant gen unit --set
  name=Graph`, and before anything is written the plan is a new `src/Olifant/Graph.hs`,
  its `GraphSpec.hs`, and two region edits in `olifant.cabal`. The city shows two ghost
  buildings in the library district, a ghost `covers` road between them, and a ghost road
  to the cabal file. Press `<CR>` in Neovim and they solidify. That is the demo moment for
  the generator-plan proposals in 32.2, on the engine itself.
- **Plans.** The strangler feature was developed on branches named `strangler`,
  `strangler-minors`, `picker`, `recognize`. With plan files on those branches, a teammate
  on `main` sees the ghost of the `Migration` and `Newness` units and their planned roads
  into `Server` before the merge, and sees hazard stripes if their own plan touches
  `Server/State`.
- **Review loop.** A signature change in `Template.render` changes its `contractHash`;
  `haskell-language-server` reports the breakage across every unit above it, and the
  findings land on those buildings within seconds. The towers under the blast-radius lens
  are precisely the buildings where that warning matters most.

### 33.8 What this demo proves

If the city on Olifant shows the layering the book describes, flags the three coverage and
dead-code facts the book already admits, draws a generator's plan as ghosts before it
lands, and reports a contract change across the units it breaks, then the four goals in
section 1 are demonstrated on the team's own code with nothing invented. That is the
acceptance bar for the first stakeholder demo, and it is reachable by the end of Phase 3 with
the Haskell pack at the syntactic tier and the project model imported.

## Appendix A. First-plan items not carried forward, with reasons

| First-plan item | Disposition |
|---|---|
| Commits as nodes | Dropped; metrics and `co-changes` carry what they answered (5.1) |
| "We never go back to the text" | Kept for the city; relaxed for the reviewer (principle 2) |
| "No build setup" | Reworded to "no build configuration to write"; dependencies must be installed for semantic edges (principle 1) |
| C4 names | Kept as aliases in the tier table (section 9) |
| Databases, queues, third-party APIs at tier 0 | Kept as `external-service` and `topic` nodes (5.1) |
| Dead zones | Static half kept as the dead-code query and `dead` effect; traffic half in the ops view |
| Compare two commits | Kept in the code time lens (section 10) |
| Landmarks and mini-map | Landmarks kept (11.3); mini-map replaced by breadcrumb with reason |
| "Deprecated" annotation | Kept (16.1) |
| WebAssembly tree-sitter risk | Dismissed with reason (4.2) |
| Server grown from an existing server | Open decision (section 29) |
| Godot sketching | Kept (section 13) |
| tbls introspection | Kept (Phase 9, section 22) |
| Entity Framework adapter | Kept (6.5) |
| Old and new OpenTelemetry attribute names | Kept (15.3, 31) |
| Function-level heat routes | Kept in the ops view (31) |
| Stack root to source root mapping | Kept (15.3, 31) |
| Declared versus observed integrations | Kept in the ops view (31) |
| OpenTelemetry demo app as stand-in | Kept for the ops view only (27) |
| "Stable across runs" done-when | Kept in Phase 1's done-when as identical graphs from two cold indexes |
| Louvain feature clustering as the district structure | Replaced by directories, with clustering as a lens (4.3) |
| Embedded graph database behind the wall | Replaced by the SQLite cold store (4.4) |
| Free-fly camera as the default | Replaced by locked top-down with free fly as a mode (4.1, 11.4) |
| Production traffic as Phase 5 | Deferred to the ops view (4.7, 31) |
| Fleet of many repos | Deferred; the path is the cold store (4.4) |
