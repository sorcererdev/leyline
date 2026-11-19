# Spike: how much duplication each definition of a copy finds

Throwaway scripts behind section 2 of `docs/design/2026-11-19-duplication.md`. They read
a tree and write nothing; none executes the code it reads. They are kept as the
evidence for that section, not as a model for the engine.

- `families_from_defs.py DEFS.json [MIN_ITEMS] [SHOW]`: from the output of
  `montjoie defs --json`, the families of equal `tree` and of equal `skeleton` (with
  members), for test code and other code.
- `levels_by_ast.py REPO MIN_NODES [SHOW]`: with Python's `ast`, functions that are
  identical, the same but for names, the same but for names and literals, and that share
  80 percent of their statements.
- `alike_by_tokens.py REPO MIN_TOKENS [K:THRESHOLD]`: with Python's `tokenize`,
  likeness as the multiset Jaccard of runs of K tokens with names and literals blanked,
  families joined only when every pair is alike.

Run as `python3 -I script.py ...`. What counts as test code is a guess by path, written
into each script.

## The probe and the oracle (plan Task 1)

Written before any code of the design, and committed first.

- `probe/`: planted copies and decoys, as `make_probe.py` wrote them. The tree is what
  the tests read; nothing in it is meant to run.
- `expected-families.tsv`: what `montjoie dupes` must give for the probe.
- `oracle.py TREE LISTING [--names]`: which listed Python functions are the same but for
  names and values, by `ast` and `tokenize`, standard library only. It never imports or
  runs what it reads, and declines (`?`) where the design does not settle the answer.
- `probe-listing.tsv`: the listing the expectations imply for the probe's Python
  functions; `oracle-on-probe.txt` is the oracle's answer to it.
- `probe.sha256`: the hashes of the expectations and of the oracle as committed.

The oracle was tested by a second reader over two rounds (153 cases of its own making).
Left as they are: under `data` = 1 a quote character at the end of a triple-quoted
f-string piece is declined; two spellings of one path through letter case or a symbolic
link are not caught.

After the freeze the oracle was changed once, in how it finds a function and not in how
it judges one: a listed last line may run past the function's own last line over blank
and comment lines, which the engine counts as the function's (a comment at the end of a
body). Before that change a listing of real code stopped at the first such row. The
second reader's 153 cases and the probe give the same answers before and after. The
oracle as it stood at the freeze had the SHA-256
`de7e120edf23498710d7cd4329abb777471821c70af4fb7717a7002b912661da`;
`probe.sha256` holds the hash of the oracle as it judged.
