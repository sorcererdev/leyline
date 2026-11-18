# Probe: which file a module reference means (2026-11-18)

A small tree, indexed with `scip-python` 0.6.8 under the engine's recipe (an empty
environment, `PATH` holding only a link to `node`, the engine's own
`scip-pyrightconfig.json` at the root). The findings are in
`docs/design/2026-11-18-module-files.md`, section 2.

- `proj/sub/user.py` imports `base` from the parent package (`from ..base import alpha`,
  `from .. import base`) and from its own (`from . import base as sib`); both
  `proj/base.py` and `proj/sub/base.py` exist.
- `proj/tasks.py` imports the standard library's `json` and an uninstalled `celery`;
  `proj/json.py` and `proj/celery.py` exist beside it.
- `proj/usekit.py` imports a sub-module by name (`from .kit import tool`, with a
  `proj/tool.py` beside the package), a variable of a package, the standard library's
  `logging` and the project's own `proj/logging.py` under another name.
- `proj/deep/x.py` imports from the parent where no sibling of that name exists;
  `proj/deep/y.py` uses `json.decoder`; `other/use.py` imports a sibling in a directory
  that is not a package; `top.py` imports by the full name.
- `backend/` is a project that lives below the tree's root: `backend/apps/x/views.py` and
  `backend/manage.py` import `apps.y` by the name it has from `backend/`. `tools/run.py`
  imports its sibling `tools/helper.py` in a directory that is not a package.

To run it again, export this directory somewhere, write the configuration file, and
index it as `docs/spikes/2026-11-17-engine-m1-part3.md` section 1 describes; then print
each occurrence with its symbol (`spikes/2026-11-engine-m1/scip2json`).
