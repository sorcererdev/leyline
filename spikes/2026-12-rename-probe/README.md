# Probe: what the indexer says that a rename needs

Behind `docs/design/2026-12-11-structural-rename.md`, 14 December 2026.

`tree/` is a planted package. The indexer (scip-python 0.6.8, the copy under
`spikes/2026-11-engine-m1/node`) was run on it by hand with the recipe of
`languages/python/deps.toml`: an empty environment but for a PATH holding `node`,
`--environment` a file holding `[]`, and `scip-pyrightconfig.json` at the root.
`dump.py OUT.scip TREE` reads the result's bytes without any library and prints every
occurrence (line, columns, the text there, its roles, its symbol) and every relation.
`output.txt` is what it printed.

What it shows:

- **The index says which method implements which.** `Child#run()` and `Other#run()`
  each carry a relation to `Base#run()` marked as an implementation, and each class
  one to its base. The engine reads no relation today.
- **The relation reaches outside the repository.** `Err#with_traceback()` is related to
  `builtins/BaseException#with_traceback()`. `Err#mine()` has no relation.
- **A name inside `__all__` has no occurrence.** Only the name `__all__` itself has
  one. What an export list names is not in the index.
- **An imported name has an occurrence on its own text** (`helper` in `from ._b import
  helper`). **With an alias the occurrence is on the whole clause** (`helper as
  aided`), and a use of the alias has one on the alias's text.
- **A property's second definition and the decorator naming it are references** to the
  first, not definitions (`size` on lines 12 and 13 of `pkg/_a.py`).
- **A call on a value of unknown type has no occurrence** (`thing.run()`).
- A name reached through a package's plain import resolves (`pkg.helper()`).
