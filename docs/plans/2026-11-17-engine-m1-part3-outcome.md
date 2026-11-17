# Engine M1 part 3, the dependency half: outcome

What was built from `2026-11-17-engine-m1-part3-dependency-half.md`, what was measured,
what the build changed in the design, and what is left. Branch `engine-m1-part3`,
17 November 2026. The design is
`docs/design/2026-11-17-engine-m1-part3-dependency-half.md`.

## The result

Both bars are met on httpx. The first is met with nothing to spare, and three of the
facts behind it are found by coincidence; the report says how below.

| Bar (httpx; the Django project has none) | httpx | a 582-file Django project |
|---|---|---|
| 1. At least 90 percent of the blind facts found as edges | 54 of 60 (0.900): **met** | 60 of 60 |
| 2. Of 100 edges drawn at random and judged, at most 5 percent wrong | 0 wrong, 100 right, 0 unclear: **met** | 0 wrong, 100 right, 0 unclear |

- **Bar 1 is met exactly.** One more miss would have missed it.
- **All six misses are one defect of the indexer.** `scip-python` 0.6.8 gives every
  name that a package re-exports through `from ._x import *` the symbol of the first
  name of the module it comes from: `httpx.Response` is said to be the class `Request`.
  The engine does not trust a reference by another name (design 8.3), so those names
  are unresolved. The six: `httpx.Timeout`, `httpx.Cookies`, `httpx.QueryParams`,
  `httpx.MockTransport` (twice), and `Cookies.set` called on a value made by
  `httpx.Cookies()`.
- **Three of the 54 are found because the indexer's wrong answer is the right one.**
  `httpx.get`, `httpx.create_ssl_context` and `httpx.BasicAuth` are each the first
  name of their module, so the symbol the indexer gives to every name of that module
  is theirs. Without that coincidence httpx would stand at 51 of 60 (0.850).
- **Bar 2 is met because of the same rule.** Before it, 712 of the 2,668 references
  after a dot in httpx's tests pointed at a definition of another name, and would have
  been wrong edges.
- **The Django project resolves less and is not hurt by the defect**: 27 percent of
  its names are unresolved, and 2 are turned away for carrying another name. Its facts
  were written to be provable by reading, so they avoid what goes through the
  framework at run time; the 60 of 60 says the edges that can be read are found, not
  that every call is.

The facts were written from the source alone, by a writer who had seen no index and no
engine, before any code of the dependency half existed, and their hashes were committed
then (tag `base-deps`). No builder or reviewer was given them. The engine was frozen
(tag `frozen-deps`, `50fbadf`) and measured once. A critical defect found after the
freeze was then fixed (below); the engine's full list of edges for both projects, both
samples and every fact's verdict were compared before and after and are byte-identical,
so the measurement stands for the engine as merged.

## What exists

For a commit a command names, the engine exports the commit's source files to a
directory of its own, writes its own configuration for the indexer there, runs
`scip-python` with an empty environment, and keeps what the index says about each name,
by position, in a second store file keyed by the tree. From that and its own
definitions it derives, each time it is asked:

- **the reference graph**: which definition uses which, walkable both ways, with the
  names that refer outside the repository;
- **`meaning`**: a hash of each definition in which every name is written by what it
  refers to, so that renaming or moving a definition changes no `meaning`, and editing
  one changes its own and that of everything that reaches it;
- in **`montjoie diff`**, the definitions **changed through a dependency**, grouped by
  the changed definitions that caused it, and a group for those with no cause found,
  which says how many have a name resolved differently at the two ends.

`montjoie show` prints a definition's `meaning`, what it uses and what uses it;
`montjoie index --deps` runs the dependency half for named revisions;
`montjoie doctor` reports the stores and each language's indexer. Every place that shows
the dependency half names the indexer and its version and says how many names were not
resolved, and how many of those because the index pointed at a definition of another
name. When the indexer is missing, fails, or runs too long, the syntactic answer is
given with one line saying why the rest is not.

The frozen parts are untouched: nothing under `matching/`, `params.rs`,
`language.toml` or `tags.scm` changed, `EVENTS_VERSION` is 5, and no existing hash
moved. The syntactic lists of `diff` are the same bytes whether the dependency half
ran or not. 871 tests pass in the workspace, and 13 more run the real indexer on httpx.

## Numbers

Laptop as in the main design's section 11 (Apple silicon, M1 Max), release build,
`scip-python` 0.6.8.

| At one commit | httpx (tag 0.28.1) | the Django project |
|---|---|---|
| Definitions | 1,304 | 7,974 |
| Edges | 3,923 | 17,725 |
| Names (outside imports) | 24,750 | 190,578 |
| Unresolved | 5,710 (23.1%) | 51,527 (27.0%) |
| of them, pointed at a definition of another name | 712 | 2 |
| Occurrences of the index on no name | 0.7% of names | 2.0% of names |
| Indexing and deriving | 5.3 s indexer | 23.0 s |

| `montjoie diff` | httpx `0.27.0`..`0.28.1` | the Django project, its last 10 commits |
|---|---|---|
| Listed as changed through a dependency | 616 of 1,304 | 565 of 7,974 |
| Causes | 39 | 8 |
| With no cause found | 125, of which 124 have a name resolved differently at the two ends | 0 |
| First run (history, two indexer runs) | 31.3 s (16.2 s of it the history, which `--no-deps` also pays; the two indexer runs 9.4 s and 5.3 s) | 52.3 s |
| Repeat run | 1.17 s | 3.56 s |

The design's two estimates for httpx are met: the engine's own time on top of the two
indexer runs is about 1.1 s (estimate: under 3 s), and a repeat diff takes 1.17 s
(estimate: under 2 s), of which `meaning` is 0.35 s, the graph 0.16 s, parsing 0.10 s
and the cause walk 1 ms.

**What the httpx release diff shows.** The largest cause is `Request.__init__` with
286 definitions (129 direct). The 125 with no cause are, in a sample of twenty, all
tests whose `httpx.X` names resolved at 0.27.0, where `httpx/__init__.py` imported
each name, and are turned away at 0.28.1, where it imports `*`: their `meaning` does
differ between the two commits, because of what the indexer could say and not because
of any code they use. The same diff run from the default store gives the same numbers.

## What the build changed in the design

Ten corrections, each found by a review or by running the engine on real code, each
written into the design (section 11, items 15 to 24). In the order they were made:

1. **A name's several targets are hashed in the order of their hashes**, not of their
   addresses, which a rename could flip.
2. **A container's `meaning` leaves out its members.** One new method on a class had
   changed the `meaning` of everything that mentions the class.
3. **Under renames both ends are hashed again**, and (found by the final review) a name
   is written as the representative of the names the renames link, so a chain or a swap
   of renames lists nothing.
4. **Import statements are left out of `meaning`.**
5. **A reference by another name is not trusted** (the indexer's defect above), and an
   alias is two names in one `f as g`, not two names merely imported side by side.
6. **A reference to a module writes no `meaning`, and a module is never a cause.** On
   httpx 502 of 631 listed definitions were tests that write `httpx.X`, listed under
   the module.
7. **Only source files are exported.** With a `pyrightconfig.json` in the tree the
   indexer assumes the platform it runs on and drops the references in other
   platforms' branches, and an `extraPaths` entry makes it read outside the export.
8. **The export is bounded**: 500,000 files and 2 GiB.
9. **Names inside imports are not counted**, and **the group without a cause says when
   a name is resolved differently at the two ends**.
10. **The engine writes the indexer's configuration at the root of the export**
    (`scip-pyrightconfig.json`). This is the defect found after the freeze: the indexer
    searches the directories above the export for its configuration, and with the store
    in its default place, inside the repository's git directory, it found the working
    tree's `pyproject.toml`, took the working tree as its root and resolved imports
    against whatever was checked out. On httpx the same diff listed 206 definitions
    from the default store and 616 from a store elsewhere. Every test had used a store
    under `target/`. Two tests now compare the default store with another and dirty the
    working tree.

## Found and left as it is

Recorded by the reviews, judged not to block, and not fixed:

- On a run over its budget only the indexer's process is killed, not anything it
  started. Under the recipe it starts nothing.
- The indexer's version is asked on every command that uses the dependency half, twice
  per diff, also when the result is cached.
- `through_dependency` does one walk per affected definition; each diff parses every
  source file of both commits. Fine at 582 files, untried at 20,000.
- The dependency file only grows, and lock files accumulate.
- An indexer failure's reason is the indexer's own last line, which could hold a path.
- A right reference the name rule turns away: a re-export under another name
  (`from ._impl import _Thing as Thing` in a package, used as `pkg.Thing` elsewhere),
  and a chain of aliases across files. They become unresolved names, counted.
- An alias, once seen in a file, is trusted for every use of those two names in that
  file, not only in the alias's scope.
- `show` prints the reason twice when the dependency half is missing.
- A tree with two names that differ only in case cannot be exported on a
  case-insensitive disk, and a tree holding a directory named `scip-pyrightconfig.json`
  cannot be exported at all: the dependency half is unavailable for it, with the reason.
- For a language with a `sort_children` rule and an indexer, sort keys in the `meaning`
  walk would need to follow the written forms. Python has no such rule.
- Under a language's `keep_name`, a definition's own name would be counted as a name.
  No indexed language uses it.

## Left for the owner

- **The star re-exports.** This is what stands between the engine and solid numbers on
  a project that re-exports its names through `import *`: 23 percent of httpx's names
  are unresolved, 712 of them for this reason alone, and 125 definitions of the release
  diff are listed with no cause because of it. The choices: have the engine resolve
  star re-exports itself (it knows the modules and their definitions; a rule for
  `import *` is language data); report the defect to the indexer's authors and wait;
  or leave it and say so in the output, as now.
- **Every reference to a class counts as a use of its `__init__`.** Of the 390
  definitions first listed under `Request.__init__` on httpx, 67 called the class and
  59 only mentioned it (an annotation, an `isinstance`); the rest reached it through
  another definition. Telling a call from a mention needs language data for what a
  call is.
- **Only source files are exported.** The final review called this the owner's call. A
  project that relies on its own indexer configuration to resolve its imports will have
  more unresolved names; the gain is that the result depends on the commit alone.
- **`protobuf` is a direct dependency** of the new crate: `scip`'s types can only be
  read through it, and it was already in the tree as `scip`'s own.
- **A prepared environment (`--env`)** was left out as the design said, and the Django
  project's 27 percent of unresolved names is what it would address.
- **The local tags** `base-deps` and `frozen-deps` are not pushed; this document cites
  them.
- **CI**: the corpus job now installs `scip-python` 0.6.8 with npm and its timeout is
  105 minutes. It has not run on a hosted runner yet.
- **The second project's facts and labels** are not in the repository and never will
  be; only their hash and the counts above are.

## Decisions made while building

Every decision the builder took on the owner's behalf, in the order made, each with
what it costs if it is wrong. The ten corrections above are among them (17, 21, 22, 26
to 35).

Before the first task, from reading the plan against itself:

1. What the index says is read for every file of the tree it has a document for,
   whatever the ignore set and the size limit; those apply only when deriving. *If
   wrong: a little extra reading of large files.*
2. The new crate's `TreeFile` keeps its name beside the history crate's. *A rename.*
3. `TreeDeps.files` is index for index with the files the graph was built from. *A
   lookup by path.*
4. The lookup of the indexer takes the environment as a parameter, and `deps_at` takes
   the lookup, so no test changes the process's environment. *One extra parameter.*
5. The fake indexer of the tests logs each run and uses absolute paths to system
   programs. *Tests adjust.*
6. The test that the core names no language forbids `python` and `haskell`; `scip` is a
   format's name. *The owner tightens it.*
7. `doctor` reads a store's state through a read-only probe added to the store crate.
   *None.*
8. In the test of the diff's pairs, the engine rules the count: a file's module is a
   pair too. *None.*
9. The two report tests assert that the dependency half is there before printing.
   *None.*

During the tasks:

10. The export writes every file without the executable bit, and a test plants an
    interpreter in a tree to show it is not run. *None.*
11. The indexer's helper program (`node`) is data: named in the data file, found on
    `PATH` or through `MONTJOIE_NODE`, and linked into the child's one-directory
    `PATH`. *A data-file change.*
12. The rule that matches a module reference to its file was measured again in a form
    that needs no syntax tree, since the code that applies it has none. *That code
    would take syntax from the language crate instead.*
13. The language-specific parts of that rule are data (`ModuleRule`). *A signature
    change in three tasks.*
14. Under a language's `keep_name`, a definition's own name is a name like any other.
    *One filter.*
15. `protobuf`, at the version `scip` requires, is a direct dependency of the new
    crate. *A hand-written reader for the few fields used.*
16. The count of occurrences that land on no name leaves out files the engine does not
    read. *A second counter.*
17. A name's several targets are hashed in the order of their hashes, not of their
    addresses. *One sort to revert.*
18. On a run over its budget only the indexer's process is killed. *Something it
    started could outlive it; under the recipe it starts nothing.*
19. A file too slow to analyse makes the dependency half unavailable; it does not fail
    the command. *One variant to remove.*
20. A version of what the index is turned into is part of the cache key. *None.*
21. A container's `meaning` leaves out its members. *One walk option to revert.*
22. Under renames both ends are hashed again; later (25 below) by classes of names.
    *One flag.*
23. A damaged or foreign dependency file makes the half unavailable with a reason; it
    does not fail the command. *Revert to failing.*
24. A language with files at one end of a diff only is not indexed at the other end.
    *One more indexer run.*
25. The line "running the indexer" is printed from the run itself. *None.*
26. Import statements are left out of `meaning`. *One walk option to revert.*
27. A reference to a module writes no `meaning`; edges to modules take no part in
    cycles. *One branch to revert.*
28. A reference the index points at a definition of another name is not trusted, and
    is counted. *The names it turns away rightly cost recall: see "Found and left".*
29. A module is never a cause. This reversed an instruction of the builder's own from
    the same task, which a run on httpx showed to mislabel 122 definitions. *One
    condition to revert.*
30. An alias is two names in one alias node. *The looser rule let the indexer's error
    through for two names imported side by side.*
31. Only source files are exported. *More unresolved names in a project that relies on
    its own indexer configuration; one list of globs to change.*
32. Names inside imports are not counted. *A count to restore.*
33. The group without a cause says when a name is resolved differently at the two
    ends. *One key to drop.*
34. The export is bounded by two constants, with no flag; the engine's own failures
    are reported as its own, with no absolute path in a reason; "every reference to a
    class uses its `__init__`" stays as designed and is measured. *A very large
    repository's dependency half is unavailable until the constants are raised.*
35. The defect found after the freeze was fixed before merging, and the engine writes
    the indexer's configuration under the name the indexer looks for first. *The freeze
    was broken; the measurement stands only because the engine's outputs were compared
    before and after and are byte-identical.*

## Files

- The blind facts: `crates/montjoie-cli/tests/corpus-expected/httpx-dependency-facts.toml`,
  with the six missed pinned in `crates/montjoie-cli/tests/deps_corpus.rs`.
- The judged sample: `docs/measurements/2026-11-17-dependency-half/httpx-edge-labels.tsv`.
- The spikes: `docs/spikes/2026-11-17-engine-m1-part3.md` and
  `spikes/2026-11-part3-resolution/`.
