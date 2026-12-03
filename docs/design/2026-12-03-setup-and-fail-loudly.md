# The dependency half fails loudly, and `montjoie setup`

Status: approved by the owner, 3 December 2026. The plan is `docs/plans/2026-12-03-setup-and-fail-loudly.md`.

Two changes that belong together: what the commands do when the dependency half cannot
run, and how its indexer gets onto a machine. They change, in
`docs/design/2026-11-17-engine-m1-part3-dependency-half.md` ("part 3"), the anti-goal
of its section 5 that the engine never calls `npm`, how the indexer is found (8.2),
and what `diff`, `index` and `show` do without the half (8.7, 8.8). What is stored
(8.6) is untouched.

## 1. Why

Part 3 chose to degrade: without the indexer, `diff` and `show --deps` succeed, leave
out what the dependency half would have said, and say so in a last line. Shown to
someone on the 582-file Django project, that was a wrong answer in practice: a diff
with no "Changed through a dependency" reads as "nothing changed that way". The owner
asked for it to be reversed.

And without the indexer is the normal state. It is a Node program that lives in this
repository's spikes folder and is found only through an environment variable. The owner
chose, among four ways of getting it, a command the user runs once.

## 2. What was looked at

- **Today**, with no indexer: `montjoie diff 0.27.0 0.28.1` on httpx exits 0; its last
  line is `Dependencies: python: scip-python was not found; set MONTJOIE_SCIP_PYTHON or
  put it on PATH.`
- **A spike** (`spikes/2026-12-setup/`): from the lockfile of the copy the measurements
  used, `npm ci --ignore-scripts` installs 61 packages in about a second with a warm
  npm cache, 69 MB on disk. No package of the tree declares an install script, so
  nothing of theirs runs while installing. The copy says `0.6.8`, and the release diff
  on httpx with it is the same, byte for byte, as with the measured copy.
- **`--no-deps` exists** on `diff`, and `show` and `index` run the indexer only with
  `--deps`. So the explicit skip is already there; what changes is the default.

## 3. Goals

1. A command that needs the dependency half and cannot have it fails, says why, and
   says what to do. It prints no partial report.
2. Going without the dependency half is a choice the user writes, and the output says
   at its top that it was made.
3. `montjoie setup`, run once, puts the pinned indexer where the engine finds it.
4. Nothing but `setup` ever fetches or installs.
5. What `setup` installs is the version the measurements were taken with, checked.

## 4. Non-goals

- Installing Node.js. The indexer needs `node`; `setup` says so when it is missing.
- Fetching on first use, or shipping the indexer inside the binary (both declined by
  the owner).
- An indexer for a second language, a command to remove or upgrade an installed copy,
  a `--json` for `setup`.
- Any change to what the dependency half computes, or to its cache.

## 5. Anti-goals

- A command other than `setup` that reaches the network.
- An answer that looks complete and is not.
- An installed copy that is found before it is whole, or that is not the pinned
  version.
- Code from the fetched packages running during the install.

## 6. The design

### 6.1 When the dependency half cannot run

The half is **needed** when a command is asked for it: `diff` (unless `--no-deps`),
`index --deps`, `show --deps`. It is needed for every language with an indexer that
has a file at a revision the command reads. A language with no indexer is not a
failure, as today.

When it is needed and the half of a revision cannot be had, for whatever reason part 3
names (the program or a helper not found, the indexer failed, it ran past its budget,
a file ran past the file budget, the dependency file or directory could not be used),
the command:

- prints nothing on standard output, in text and in JSON alike;
- prints on standard error what could not be had and why, then one line of what to do;
- exits with status 1, like every other failure.

```console
$ montjoie diff 0.27.0 0.28.1
montjoie: the dependency half cannot be had for python at 0.27.0: scip-python is not installed.
Run `montjoie setup`, or pass --no-deps to compare without it.
```

The second line follows the reason: for a missing `node`, to install Node.js or set
`MONTJOIE_NODE`; for a budget, the option that raises it; otherwise the reason alone.
It always ends with the way to go without: `--no-deps` for `diff`, leaving out
`--deps` for `show` and `index`.

What was done before the failure stays: an indexed history and a cached index of one
revision are caches.

Two things are not this failure, and stay as they are:

- `show` without `--deps` does not need the half. It shows what it can read and says,
  as today, when it has none and why (nothing stored, or no indexer to read it by:
  the indexer's version is part of the key).
- `show --deps` for a definition the half does not hold. The half was had; that the
  definition is not in it is an answer, and the command succeeds as today.

**Not found has two meanings, told apart.** When the variable is set and what it names
cannot be run, the message says so and the advice is to correct or unset the
variable: an explicit override never falls through to another copy. When the variable
is unset and there is no copy by `setup` nor on `PATH`, the indexer is not installed,
and the advice is `montjoie setup`.

**Going without, said at the top.** `diff --no-deps` in text begins with

```
Without the dependency half (--no-deps): changes through a dependency are not looked for.
```

and keeps its last line. The JSON is as today (`"status": "skipped"`).

### 6.2 `montjoie setup`

Run anywhere; it needs no repository. For each language that has a setup recipe it
installs that language's indexer into the user's folder (6.3) and checks it. Today
that is one language.

The recipe is data, in a new `languages/<name>/setup.toml` with the files it names
beside it, all carried inside the binary. It is not part of `deps.toml`, whose bytes
key the cached indexes.

```toml
version = "0.6.8"                              # what the installed program must say
installer = "npm"                              # found on PATH, or by the variable
installer_env = "MONTJOIE_NPM"
args = ["ci", "--ignore-scripts", "--no-audit", "--no-fund"]
files = ["package.json", "package-lock.json"]  # written into the folder first
program = "node_modules/.bin/scip-python"      # the indexer, inside the folder
```

`package.json` names the one package at exactly `0.6.8`; `package-lock.json` pins all
61 packages of its tree with the SHA-512 of each.

What `setup` does, for each recipe:

1. Finds the helpers the indexer needs (`node`) and the installer. If one is missing
   it stops and says which, and how to supply it.
2. If the folder for this version exists and its program says the pinned version when
   run as the engine runs it, says `already installed` and goes on.
3. Says what it is about to do: what it installs, from where, where to.
4. Writes the recipe's files into a new folder beside the final one and runs the
   installer there, with the user's own environment (their npm configuration and
   proxy apply).
5. Checks the copy as the engine would use it, under the usual isolation: its version
   must be the pinned one, and it must index a one-file tree the binary carries. A
   `node` too old for the indexer fails here and not at the first `diff`.
6. Renames the folder to its final name. Only a folder under its final name is ever
   looked in, so a copy is whole or absent.

A failure at any step removes the new folder, prints one line of why, and exits 1.

**How the fetch is checked.** `npm ci` installs exactly what the lockfile lists and
refuses a package whose bytes do not match its recorded hash; the lockfile is in the
binary. With scripts off, no fetched code runs until step 5, which runs the indexer
itself under the engine's usual isolation.

`setup` runs where the engine can run an indexer, which today is a Unix system;
elsewhere it says so and installs nothing.

### 6.3 The user's folder

`$MONTJOIE_HOME` when set. Otherwise the platform's place for a user's caches:
`~/Library/Caches/montjoie` on macOS, `$XDG_CACHE_HOME/montjoie` or
`~/.cache/montjoie` elsewhere on Unix. The
indexer goes in `indexers/<language>/<indexer>-<version>/` under it. Deleting the
folder undoes `setup`; the next command that needs the half says to run it again.

### 6.4 How the indexer is found

In this order:

1. the variable (`MONTJOIE_SCIP_PYTHON`), as today: the explicit override;
2. the copy `setup` installed, for the pinned version;
3. `PATH`, as today.

The pinned copy comes before `PATH` because it is the version the measurements were
taken with, and a copy on `PATH` can be any. Helpers (`node`) are found as today.

### 6.5 `doctor`

For each language with an indexer: where it was found and by which of the three ways,
its version, and a note when that is not the pinned one; whether `setup`'s copy is
installed; and each helper, found or not. In `--json`, the same as new keys.

### 6.6 The standing rule this relaxes

"The engine installs and fetches nothing" becomes: nothing but `montjoie setup` does,
and `setup` only when the user runs it. `diff`, `index`, `show` and `doctor` never
install and never reach the network.

### 6.7 What this touches

- `montjoie-lang`: the registry carries each language's setup recipe and its files.
- `montjoie-deps`: the order of 6.4; `setup` itself (the folder, the install, the
  check); the reasons' advice.
- `montjoie-cli`: the `setup` command; the failure of 6.1 in `diff`, `index --deps`,
  `show --deps`; the top line of `diff --no-deps`; `doctor`.
- `README.md`, `docs/json.md`, `docs/decisions.md`.

## 7. Approaches

How the indexer is obtained, put to the owner:

1. A better error only.
2. **`montjoie setup`**, run once. **Chosen by the owner.**
3. Fetching on first use: network access nobody asked for.
4. Shipping the indexer in the binary or the release: 69 MB of someone else's program.

How `setup` installs, the designer's choice:

- **`npm ci` from a lockfile carried in the binary.** Every package pinned and
  hash-checked by the tool that already does that; no install script runs. Taken.
- Downloading the 61 packages ourselves: an HTTP client and a copy of what npm does.
- `npm install` of the one package at a version: its 60 dependencies float and are
  not checked against anything we hold.

## 8. How it is checked

There is no corpus measurement: nothing the dependency half computes changes.

- **No indexer anywhere** (the variable unset, `PATH` without it, an empty
  `MONTJOIE_HOME`): `diff`, `index --deps` and `show --deps` exit 1 with the message of
  6.1 and an empty standard output, in text and in JSON; `diff --no-deps` exits 0 and
  begins with the line of 6.1; `show` without `--deps`, `defs`, `lineage`, `dupes` are
  as before.
- **Every other reason** fails the same way: a missing helper, an indexer that fails,
  one past its budget, a dependency file that cannot be opened.
- **`setup` with a stand-in installer** (tests need no network): it installs, checks,
  and says `already installed` the second time; a failing installer, a wrong version
  and a missing helper each leave no folder behind.
- **One real run**, by hand, with `MONTJOIE_HOME` inside this repository's spikes
  folder (the approved place for this package): `montjoie setup`, then
  `diff 0.27.0 0.28.1` on httpx with the variable unset gives the bytes the measured
  copy gives.
- Every existing test passes. The tests that pin "exit 0 and a last line" for a
  missing indexer are rewritten for 6.1, and named in the plan.

## 9. Calls the designer made

Each says what it costs if wrong.

1. **Exit status 1, not a status of its own.** *A script cannot tell "no indexer" from
   another failure without reading the message.*
2. **Every reason fails, the dependency file included.** Part 3 called that file a
   cache whose loss should not fail a command. *A read-only store directory now fails
   `diff`; `--no-deps` is the way round.*
3. **The pinned copy is found before `PATH`.** *Someone who keeps their own copy on
   `PATH` and has run `setup` gets `setup`'s; the variable is their override.*
4. **The platform's cache folder.** *A system cleaner may remove it; the cost is
   running `setup` again.*
5. **`setup` runs the installer with the user's environment**, not isolated: npm
   needs its configuration. *The user's npm settings, a registry mirror among them,
   decide where the bytes come from; the hashes still decide which bytes are taken.*
6. **`setup` installs for every language that has a recipe, with no argument.** *With
   two indexers, a user who wants one fetches both.*
7. **A copy on `PATH` of another version is still used**, with a note in `doctor`.
   *Results from a version nobody measured, as today.*
8. **`show` without `--deps` never fails for the half**, and `show --deps` succeeds
   when the half is had and does not hold the definition. *A reader may still miss
   the line that says so.*
9. **A variable that names something unusable is an error of its own**, not a reason
   to look elsewhere. *Someone with a stale variable and a good `setup` copy must
   unset the variable.*
10. **`setup` proves the copy by indexing one small file.** *A second or two more, and
    a failure there that the real trees would not have had.*

## 10. Risks

- **A behaviour change for scripts** that ran `diff` on machines without the indexer
  and relied on exit 0. They need `--no-deps`.
- **The registry.** If a pinned package is withdrawn, `setup` fails until the recipe
  is changed. An installed copy keeps working.
- **Windows** is out, as it is for the indexer itself.
- **No minimum version of Node.js is written down.** Step 5's trial index is the
  check; a `node` that passes it and fails on a larger tree would not be caught.
- **A later release that pins another version** installs beside the old copy and
  leaves it.

## 11. Left to the builder

- The exact words of each reason's advice, within 6.1.
- How the registry carries the recipe's files; the names of things in code.
- The stand-in installer of the tests.

## 12. Corrections made during the build

Each is a change to a section above. None reverses what the owner approved.

1. **The recipe has a `sample` key** (6.2): the one file of the trial tree, so that it
   is data and not a file name in the engine.
2. **What "as the engine would use it" means** (6.2, step 5). The trial tree is made
   as a real run makes an exported tree, with the indexer's own configuration file in
   it, and the proof requires the sample's document in the index. The first build left
   the configuration file out and accepted any index that was not empty; the
   whole-branch review showed a configuration file in the temporary folder steering
   the indexer.
3. **`setup` says once where the copy is** (6.2): the lines that come before each step
   are the library's, the closing line is the command's.
4. **`setup` tells a variable that names something unusable from a missing program**
   (6.1's distinction, applied to `setup` too).
5. **An indexer with no recipe that is not found** is advised like a helper: install
   it or set its variable.

