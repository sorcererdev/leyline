# Spike: one file the indexer cannot analyse

3 December 2026. Throwaway. What happens when `scip-python` 0.6.8 meets a file it
cannot type-check, and which way of leaving the file out works. Run with `run.sh`,
which starts the indexer the way the engine does: empty environment, `PATH` holding
only `node`, the engine's configuration file at the root of the tree, the same
arguments.

The trees are exports of the Python files of Django at its tag `5.1` (2,788 files) and
of httpx at `0.28.1`, made with `git archive` under `target/spike-onefile/`. Nothing
was installed and nothing written outside `target/`.

## What was found

| Run | Result |
|---|---|
| Django 5.1, as the engine runs it | exit 1 after 84 s. The error output names one file, `tests/model_enums/tests.py`, as `currentFilepath: '<absolute path>'`. A partial index of 52 MB is left behind. The last line of the error output is `}` |
| The same tree without that file | exit 0, 74 to 76 s, an index of 70,558,550 bytes, with either copy of the indexer |
| The same tree with the file kept and named in the configuration's `exclude` | exit 0, 79 s, the same index byte for byte |
| httpx with `httpx/_urls.py` named in `exclude` | the file is indexed all the same (it has a document, and 768 of 769 mentions of its `URL` class remain): `exclude` does not keep out a file another file imports |
| httpx with `httpx/_urls.py` removed from the tree | no document for it and no mention of `URL` anywhere (769 to 0); mentions of a class of another file are unchanged (197) |

So:

- One file of 2,788 is the whole failure on Django 5.1, and the indexer says which.
- Leaving the file out of the export is the way that always works. The configuration's
  `exclude` works only for a file nothing imports.
- Leaving a file out loses every reference other files make to its definitions, not
  only what the file itself uses.
- The failure is the same on every run, with both copies of the indexer.

## After the build (4 December 2026)

`edges/` is a small program against the built crates. It reads the stored dependency
half of a revision and prints every edge between two definitions, with whether the
edge rests on the index or on the engine's own lookup. It was used once, for the
second bar of the design's section 8: the edges at Django `5.1`, where the engine
leaves the file out, against those at a commit that deletes the file. Of 105,374 edges
resting on the index and 6,391 from the engine's own lookup, none differs.

```bash
CARGO_TARGET_DIR=$PWD/target/spike-edges cargo run --release --manifest-path spikes/2026-12-one-file/edges/Cargo.toml -- -C target/corpora/django --store <store.db> --at 5.1
```
