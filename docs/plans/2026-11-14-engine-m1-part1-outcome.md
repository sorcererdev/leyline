# Engine M1, part 1: outcome

What was built from `2026-11-14-engine-m1-part1-syntactic-layer.md`, what was decided on
the owner's behalf while building it, and what is left for the owner and for part 2.
Branch `engine-m1-part1`, 14 November 2026.

## What exists

`leyline defs` and `leyline show` list every definition in a Python or Haskell
repository at any commit, each with two content hashes, cached per file version in a
SQLite store. Five crates: `sorcerer-leyline-lang`, `sorcerer-leyline-store`, `sorcerer-leyline-history`,
`sorcerer-leyline-testkit`, `sorcerer-leyline`.

All ten tasks were built by a fresh implementer, reviewed by a fresh reviewer, and fixed
where the review asked. A whole-branch review followed, then one fix wave and its
re-review. At the end: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
174 tests, the five real-corpus tests and the language-neutrality check all pass.

## Measurements

| | httpx 0.28.1 (Python) | Olifant ea15e11 (Haskell and Python) |
|---|---|---|
| Definitions | 1,304 | 4,092 (2,995 Haskell) |
| Flagged partial | 0 | 1 (a deliberately truncated fixture) |
| Identical output with 1 and 8 threads | yes | yes |
| Cold run, one tree | about 0.30 s | 0.39 to 0.49 s |
| Warm run | about 0.045 s | about 0.07 s |
| Definitions whose hash changes under the formatter | 29 | 32 (module import lists only) |

Release build on an Apple-silicon laptop. A synthetic 20,000-file repository indexes cold
in 3.3 s. The spike: `scip-python` run in isolation finds 100 percent of the in-repository
references an installed run finds, on three httpx versions; tree-sitter-haskell parses
Olifant with no declaration errors.

## Collisions found and closed

Two definitions that behave differently must never hash the same. The reviews found these
cases where they did, all now fixed with tests that failed first:

- Text between a string's escape sequences was dropped (`'hello\n'` and `'bye\n'`).
- A lone trailing comma (`x[a,]` and `x[a]`; a one-item tuple pattern and a name).
- Self-documenting f-strings (`f'{ x = }'` and `f'{x=}'`), and f-string format specs that
  look like a walrus (`f'{x:=1}'` and `f'{x:= 1}'`).
- Backtick-operator equations in Haskell were hashed from their signature alone.
- Haskell operators the grammar gives children (`*`, `#`-headed) were written unclosed, so
  `a * b` and `a # b` shared a hash. Found last, by the config validation the final
  review asked for. Haskell's `normalization_version` is 2 because of it.

## Rulings made on the owner's behalf

In the order they were made. Each says what it costs if wrong.

1. Work on a branch in the repository itself, not a separate worktree. Cost: none; `main`
   is untouched.
2. The spike reads SCIP indexes with the `scip` crate, not the `scip` CLI binary; and
   `scip-python` is installed locally under `spikes/`, not globally. Cost: a few lines.
3. Every download was put to the owner once, up front, and approved.
4. `report_timings` in the corpus tests asserts nothing, by design: it only measures.
5. The first task's review covered the spike commit only, not the documents the owner had
   already approved. Cost: a two-line `.gitignore` change went unreviewed.
6. Plan Task 3, step 3 was wrong: a decorated class lost its members. Design 5.1 binds; the
   plan text was corrected.
7. `name_trim` applies to the name capture only, before a `unit.name` suffix is added.
8. Generic code paths are tested with a synthetic language built in tests, not by
   registering extra languages.
9. `cargo-insta` was not installed (not on the approved list); snapshots are accepted with
   an environment variable and read by eye. Cost: slightly weaker snapshot review.
10. Uncovered text inside a node is content in some node kinds: a new `verbatim` list in
    the language data. Fixed in Task 4, not deferred, because it was a collision.
11. Task 4's review points on the text format (mark leaf text; mark missing nodes; line
    continuations are layout) were made requirements of Task 5, while changing the format
    was free.
12. **The "same content" rule is judged for code the language accepts.** First ruled the
    stricter way, then withdrawn: the grammars are more permissive than the compilers, so
    the stricter reading has no end. Design section 4 was amended. Cost: a commit that
    breaks or fixes syntax in one of the listed ways shows as "same content"; the cases
    are listed in each language's `SOURCES`.
13. Several review points in Tasks 6, 7 and 9 marked minor were made required: recognising
    a store by application id; an iterative tree walk; tests for bare repositories and
    submodules; a test kit that ignores inherited git state.
14. gix compiles its transport modules; no HTTP or TLS client is linked and the engine
    never fetches. Judged consistent with "no network access". Cost: none known.
15. **Haskell extensions that make whitespace significant** (`LexicalNegation`,
    `NegativeLiterals`) are documented, not fixed: the grammar gives `(- 1)` and `(-1)`
    the same tree. Cost: under those extensions, two different programs share a hash.
16. Our copy of Olifant's `tags.scm` gained one pattern (backtick-operator equations).
    The deviation is recorded so it can be offered upstream. Cost: the two copies differ.
17. Extraction's cubic blow-up with nesting depth was fixed in Task 9 though it predated
    it, because nothing may hang on arbitrary input.
18. **Attaching pragmas to definitions is deferred to part 2.** Cost: in Haskell code that
    writes `{-# INLINE f #-}` between a signature and its body, `f` appears as `f` and
    `f#2`.
19. The corpus formatter tests compare against an exact, checked-in list of known
    differences, because "no hash changes at all" is not achievable safely. Cost: the
    lists are regenerated when a formatter version changes.
20. **No time budget for hostile files in this plan.** Results are now saved in batches
    and memory was halved, and the inputs are documented as known limits. Cost: a crafted
    file can stall a run for a quarter of an hour.
21. `PATH` for `defs` is relative to the directory the command runs from, as in git, and
    a `PATH` that matches nothing says so. With `--json` it still prints a valid, empty
    document.
22. The JSON key stays `normalized`; the human label stays `normalised`.
23. An identifier-kind node with children is written whole, and Haskell's
    `normalization_version` went to 2. Cost: every Haskell store rebuilds once.
24. Parked, to fix in part 2: an absolute `PATH` through a symlinked directory to a file
    that is in the commit but not on disk is wrongly reported as outside the repository.

## Decisions for the owner

These are design calls, written into design section 14.

1. **Reordering definitions changes no hash.** Swapping two decorated functions, or
   moving a class above its base, is invisible to the hashes, though in Python it can
   change behaviour. Recommended: keep the hashes as they are and have part 2 report a
   "reordered within container" event from the stored source order.
2. **Hostile input.** Recommended: in part 2, a per-file budget that fails the command
   naming the file, plus a way to exclude files, so successful output stays the same on
   every machine.
3. **The standard in ruling 12**, and the two documented limits in rulings 15 and 18.
4. **The licence**, still open from the design, and whether Olifant and Leyline should
   share one copy of the language files (ruling 16 makes the copies differ by one
   pattern).

## Carried into part 2

From the final review, so the next plan can design for them:

- A parsed-file handle in `sorcerer-leyline-lang`: re-hashing with a rename map, identifier lists
  and token similarity over many definitions in one file need the tree kept.
- The rename-aware re-hash fits at the walker's identifier step. Sort keys must be
  computed under the map; a module rename applies to a qualified name as a unit, which
  needs a generic notion in the language data; identifiers inside `source` nodes are raw
  text and will not be mapped.
- Expose the ordered identifier table, for `identifiers changed: a -> b`.
- Haskell's `skeleton` is weak: operators and constructors are identifiers, so `a + b`
  and `a - b` share one. Weigh that when tuning similarity.
- Widen the `Store` trait on purpose: which of these blobs are missing; lookups by
  `shape` and `skeleton`; processed commits. Settle one representation for commit and
  blob ids first.
- A hash of a container with its members (design 15.3), so a class is identified by
  everything in it. The finding behind it:
- A container's own hash says little. On a 582-file Django project (7,974 definitions,
  none partial, 0.7 s cold), the most-shared hashes were test classes: 57 classes that
  subclass `SimpleTestCase` and hold one method share one `shape`, 49 on `TestCase`
  another, because a class's hash covers its shell and counts its members without naming
  them (design 5.2). Matching a class across a rename or move must lean on its members,
  as module matching already does, and the minimum-size rule must treat a shell with few
  statements of its own as tiny.
- Smaller: two languages claiming one path; SQLite hardening for a copied `.git`
  directory; an unreadable `.git` is still reported as "not a git repository".
- For part 3: `source` nodes hide references from `meaning` substitution; a
  normalisation bump should not discard indexer results; store edges so they can be
  walked from a definition back to what refers to it.
- For part 4 (design section 15, added after this part): what the tests cover and how
  they overlap, which tests a change affects, and near-duplicate code grouped into
  families. Part 2's `dupes` covers exact copies only.
