# The engine is renamed Leyline: outcome

What was built from `2026-12-10-rename-to-leyline.md`, and how it was checked. Branch
`rename-leyline`, 10 December 2026; the code measured is the tag
`frozen-rename-leyline`. The design is `docs/design/2026-12-10-rename-to-leyline.md`.

## What is built

The engine is Leyline. Its command is `leyline`. Its crates are `sorcerer-leyline`
(the command) and `sorcerer-leyline-lang`, `-store`, `-history`, `-deps`, `-dupes` and
`-testkit`, in the folders `crates/leyline-*`. It reads `.leyline/ignore`, keeps its
store at `leyline/store.db` in the git directory, installs into a cache folder named
`leyline`, and reads `LEYLINE_*` variables.

**Nothing old is read.** There is no fallback: an existing `.montjoie/ignore` has to be
moved to `.leyline/ignore` by hand, a `MONTJOIE_*` variable has to be set under its new
name, `leyline setup` has to be run once more, and history is computed again on first
use. Three tests pin this: the old ignore file is not read, an old store is neither
read nor touched, and the old variable is not read.

No behaviour changed. The hosted repository was already renamed
(`sorcererdev/leyline`); the checkout's `origin` now points there.

## What keeps the old name

- **Nine hash tags and two sample seeds.** They are bytes mixed into hashes, so they
  say `montjoie` as before and no hash moved. Each has a comment saying so. The plan
  counted eight tags; the build found a ninth (the header of every definition's hash)
  and the review found the two seeds, which choose the hundred edges a reader judged in
  an earlier measurement. `docs/json.md` says that the bytes keep the engine's first
  name.
- **The corpus of the engine's own history**, which is this repository at commit
  `5b83f47`, when the crates were `crates/montjoie-*`: its key, its list of formatter
  differences, its label `montjoie` in the test harness, the entries that pin its
  misses.
- **The five fact files and their checksum file**, untouched. Their comments say how
  each key was made.
- **The 24 hashed sample files** under `crates/leyline-lang/tests/corpus/`.
- **Quoted commit subjects** in old plans, which are the subjects those commits have.
- **Three passages about the old name itself** (what a montjoie is, that it is a
  common French word, that its names were free), each with a note that the project is
  now Leyline.
- The store's stamps (`MJOY`, `MJDP`) and some test helpers named `mj`. Changing a
  stamp would be a change of behaviour.

The old name is left on about 3,400 lines in some 30 files, the rename's own three
documents among them; 3,284 of those lines are the corpus's two data files.

## How it was checked

One task, built by a fresh builder in three commits (the crates; the command and
everything a user sees; the documents), each with the whole suite passing. Then a
review of the branch on the most capable model, one fix round of eight items, and one
re-review, which approved it. The whole suite passes on the frozen code: 1,403 tests,
none failed, 49 ignored.

**Every change that is not the name was read.** Both trees were normalised (every
spelling of the old and the new names replaced by one token, layout ignored) and
compared file by file. What differs is: the three new tests, the comments on the tags,
the readme's paragraph on the name, the notes on the three passages, `use` lines and
the lock file put in a new order because the crate names sort differently, and one
closure the formatter rewrapped.

That comparison cannot tell a name rightly kept from one wrongly renamed, and the
review found those: the two seeds, seven statements of what is fed to a hash, three
comments naming the corpus, four quoted commit subjects and the three passages about
the name. All were restored in the fix round. The review also found that one new test
could have run a real indexer on a machine that has one; it is now isolated.

### On frozen code

Each history indexed from nothing with the binary from before the rename and with the
renamed one, and every event compared, every column:

| | httpx | Olifant | Django | The engine's own |
|---|---|---|---|---|
| Commits | 1,499 | 1,038 | 3,000 | 288 |
| Events before | 15,685 | 12,358 | 55,283 | 7,740 |
| Events after | 15,685 | 12,358 | 55,283 | 7,740 |
| Events that differ | none | none | none | none |

Indexing took 14.6 s on httpx and 87.5 s on Django, as before.

The ignored corpus tests give what they gave before the rename: httpx 36 of 40
held-out facts, Olifant 36 of 39, the engine's own history 29 of 33. The dependency
tests with the real indexer give the same result test by test: 8 pass and 15 fail, as
on `main` before the rename (see "Found while measuring").

A store written before the rename and moved by hand into the new place is accepted,
and its history is computed again once: comments in the language data files were
renamed, and those files are part of each language's fingerprint (ruling R3).

## What the build changed in the plan

- **The readme changed in the second commit, not the third.** Five tests compare its
  examples with real output.
- **A ninth tag and two seeds** joined the eight tags the plan listed.
- **The plan's rule for expected files was too narrow.** The header of
  `httpx-through-dependency.txt` names today's command and path and was renamed.
- **The plan said two things about `params.rs`**: that only crate paths change there,
  and that every variable is renamed. The two tuning variables in it were renamed.
- The plan's seven rulings stood.

## Rulings made in the build

Each is the owner's to reverse.

- **R3. Comments in `language.toml` and `tags.scm` were renamed,** though that moves
  each language's fingerprint. The store's path changed, so no old store is read in
  place; the only cost is that a store moved by hand is computed again. The other way
  leaves paths to folders that no longer exist in those comments for good.
- **R8. The three passages about the old name keep it,** with a note. The wording of
  the notes is the controller's.
- **R9. The fixed author of the commits that the dependency tests make is "Leyline
  Tests".** Those commits' ids moved; no test depends on them, and the tests give the
  same results.
- **The readme's sentence on the name** is the planner's wording.
- The rest (the ninth tag and the seeds stay; the corpus's label stays; quoted commit
  subjects stay; a test also plants an old store) follow from the design's rule that
  data keeps the old name.

## Found while measuring

- **Olifant's history has 840 more events than the last time it was measured**
  (12,358, where the name round's outcome says 11,518). They are all from Rust files in
  Olifant's repository, which the engine reads since Rust, step one. Its Haskell and
  Python events are the 11,518 they were. The outcome of Rust, step one, did not say
  so.
- **Fifteen of the 23 dependency tests that run the real indexer fail, and have since
  3 December.** A helper in `tests/deps_corpus.rs` decodes what the dependency store
  holds as raw positions, and since the store began to remember failed runs it holds
  an entry around them. The tests are ignored by default and no builder runs them, so
  nothing noticed but CI, whose `corpus` job has been red since. CI's `check` job is
  red for another cause: a time bound of 3 s on a slower machine. Neither is the
  rename's, and neither is fixed here.

## Known after this

- Nothing tells a user that an old ignore file, variable, store or cache is no longer
  read. The engine has one user, who knows.
- The spikes were renamed in text and manifests and not built; their lock files are
  no longer in sorted order.
- Three drafts that were never committed (live text, the city of a change, boundary
  names) still say Montjoie.
- The folder on disk and the names of the engine's crates when published are for the
  move into the shared repository. No name is reserved on crates.io.
