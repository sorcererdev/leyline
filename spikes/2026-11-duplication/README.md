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
