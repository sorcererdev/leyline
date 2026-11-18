# Probe: what the indexer says for names re-exported through a star import (2026-11-17)

A package of a few lines, indexed with `scip-python` 0.6.8 under the engine's recipe
(an empty environment, `PATH` holding only a link to `node`, the engine's own
`scip-pyrightconfig.json` at the root). The findings are in
`docs/design/2026-11-17-star-reexports.md`, section 2.

- `pkg/__init__.py` star-imports `_a` (which has an `__all__`), `_b` (which has none)
  and the sub-package `sub`, which star-imports `sub/deep.py`; it imports `explicit`
  from `_c` by name.
- `tests/test_attr.py` writes `pkg.name`; `tests/test_from.py` imports the names from
  `pkg` by name; `tests/test_star.py` writes `from pkg import *`;
  `tests/test_direct_star.py` writes `from pkg._a import *`.

To run it again, export this directory somewhere, write the configuration file, and
index it as `docs/spikes/2026-11-17-engine-m1-part3.md` section 1 describes; then
print each occurrence with its symbol (`spikes/2026-11-engine-m1/scip2json`).
