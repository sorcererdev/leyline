# The dependency half fails loudly, and `montjoie setup`: outcome

What was built from `2026-12-03-setup-and-fail-loudly.md`, how it was checked, what the
build changed in the design, and what is left. Branch `setup-and-fail-loudly`,
3 December 2026. The design is `docs/design/2026-12-03-setup-and-fail-loudly.md`.

## What is built

- **A command that needs the dependency half and cannot have it fails.** `diff`
  (unless `--no-deps`), `index --deps` and `show --deps` print nothing on standard
  output, say on standard error what could not be had and what to do, and exit 1, for
  every reason the half can be missing. `diff --no-deps` begins by saying it went
  without. `show` without `--deps` is as before.
- **`montjoie setup`**, run once, anywhere: it installs `scip-python` 0.6.8 into the
  user's folder with `npm ci --ignore-scripts` from a lockfile the binary carries,
  proves the copy, and renames it into place. Nothing else installs or fetches.
- **The indexer is found** by the variable, then the copy `setup` installed, then
  `PATH`. `doctor` says which, whether `setup`'s copy is there, and each helper.

## How it was checked

There is no corpus measurement: nothing the dependency half computes changed.

- **The real run** (one, by the controller, with the user's folder inside the spikes
  folder): `montjoie setup` installed and proved the copy in 2.3 s, 69 MB; a second
  run said `already installed`. With the variable unset, `diff 0.27.0 0.28.1` on httpx
  gives the bytes the measured copy gives, and `doctor` says `installed by setup`.
- **No indexer anywhere**, on httpx: `diff` in text and JSON, `index --deps` and
  `show --deps` exit 1 with an empty standard output and the two lines of design 6.1;
  `diff --no-deps` exits 0 and begins with its line; nothing was written to the
  user's folder.
- **A stray configuration file above the trial tree** (a `pyproject.toml` and a
  `pyrightconfig.json` that exclude everything, in the temporary folder): `setup`
  with the real indexer still proves its copy. Before the review's fix it would have
  kept a copy on an index that did not hold the sample.
- **The whole-branch review** ran each reason against each command; compared this
  branch with `main` using the real indexer on httpx and Olifant (`diff`, `index
  --deps`, `show --deps`: the same bytes, and each binary reads the other's caches
  without running the indexer again); tried all eight combinations of the three ways
  of finding; and ran `setup` with stand-in installers against hostile states (a home
  that is a file, a link, unwritable; links out of the folder; twelve misbehaving
  installers; two runs at once). No real installer was run in any review or test.
- 1,142 tests pass.

## What the build changed in the design

Recorded as section 12 of the design. None reverses what the owner approved.

1. The trial tree's one file is a `sample` key of the recipe, so that it is data.
2. The proof makes its trial tree as a real run makes an exported tree, with the
   indexer's own configuration file in it, and requires the sample's document in the
   index. The design said "as the engine would use it"; the first build left the
   configuration file out.
3. `setup` says once where the copy is: the closing line is the command's.
4. `setup` tells a variable that names something unusable from a program that is
   missing, as the other commands do.
5. An indexer with no recipe that is not found is advised like a helper.

## Found and left

- **A `setup` that is killed leaves its new folder**, which only a `setup` run a day
  later removes. Nothing looks in it.
- **At its ten-minute budget only the installer is stopped**, not what it started.
- **A failed install's reason is the installer's last line of error output.**
- **`diff` indexes the history before it fails for a missing indexer.**
- **A read-only store directory fails `diff --no-deps` too** (as on `main`), so
  `--no-deps` is not a way round that, against design call 2's note.
- **Minor, from the reviews, not fixed:** `found_by` is matched back as a string in
  `doctor`'s text; the check of a recipe's program at run time is a debug assertion
  (every caller reads the recipe through the validating reader); two tests check JSON
  only; no test of a closed standard output.

## Left for the owner

Three defects found on Django 5.1 (2,788 Python files) by another session, outside
this design. They show more now that a missing half is a failure:

- **One file the indexer cannot type-check takes down the whole dependency half**, and
  the reason shown is the last line of its error output, a closing brace.
- **The failure is not remembered**: every call runs the indexer again, about a minute
  and a half on that tree.
- **`--ignore-file` does not keep a file from the indexer**, so there is no way round
  inside the tool.

They want a design of their own: what the engine does when the indexer fails on a file.

Also: Node.js is still required, and nothing installs it. The standing rule "the engine
installs and fetches nothing" now excepts `montjoie setup`, as the owner chose.

## Rulings made during the build

Each was made by the builder's controller without stopping for the owner; each says
what it costs if wrong.

1. The trial tree is a `sample` key of the recipe. *A key the design did not show.*
2. With a recipe and no folder that can be told, the reason stays "was not found".
   *The advice does not mention `setup` there; `setup` could not install either.*
3. An indexer with no recipe that is not found gets a helper's advice. *None; no
   language reaches it.*
4. The library's closing lines were removed and the command's kept. *None.*
5. The fix wave took the review's one important finding and four minors, and left a
   killed run's folder. *A stray folder of some megabytes after a killed install.*
6. Each task's builder was started beside the previous task's read-only reviewer.
   *None seen.*

## Where things are

- Design and plan: `docs/design/2026-12-03-setup-and-fail-loudly.md`,
  `docs/plans/2026-12-03-setup-and-fail-loudly.md`.
- The recipe: `languages/python/setup.toml` and `languages/python/setup/`.
- The spike: `spikes/2026-12-setup/` (its `home/` is where the real run installed, and
  is not committed).
