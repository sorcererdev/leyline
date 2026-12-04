# A file the indexer cannot analyse: outcome

What was built from `2026-12-03-indexer-failures.md`, how it was checked, what the
build changed in the design, and what is left. Branch `indexer-failures`, 4 December
2026; the code checked is the tag `frozen-one-file`. The design is
`docs/design/2026-12-03-indexer-failures.md`.

## What is built

- **A file the indexer fails on is left out, and the engine says so.** When a run
  fails and its error output names a file of the tree, the engine runs the indexer
  again without that file, for up to five files. The result is stored with the files
  it does not cover and why. `show`, `index --deps` and `diff` say `Not covered by the
  dependency half at …`, and their JSON carries `files_not_covered`.
- **A failed run is remembered** under the same key as a result, so a second call
  starts no run and gives the same reason. `index --deps --retry` forgets it and runs
  again. A failure of the engine's own (a store that cannot be written, a program that
  cannot be started) is not remembered.
- **A file named in the ignore file is kept from the indexer.** The ignored files and
  the files left out by request are part of the key, as two lists, so a half is never
  read for a tree asked differently.
- **`diff` leaves the same files out at both revisions.** When a file is not covered
  at one end and is there at the other, that end is asked again without it, at most
  twice an end, so that no difference shown comes from the indexer's failure.
- **The reason is a line a person can read.** What the indexer says of the file where
  the `[failure]` table of `deps.toml` finds it; otherwise its last line that is not a
  stack frame. A path from the root is given by its last part. The whole error output
  is kept in `errors-<tree>.txt` beside the dependency file.

## How it was checked

The four bars of the design's section 8, once, with the real indexer (the copy `setup`
installed), each from an empty store.

| Bar | Result |
|---|---|
| 1 | **Met.** Django 5.1: `index --deps 5.1` exits 0, with `tests/model_enums/tests.py` the one file not covered, after two runs of the indexer (245 s in all, history included). The same command again runs no indexer (6 s) and prints the same two lines |
| 2 | **Met.** At 5.1 and at a commit that deletes the file: 105,374 edges resting on the index and 6,391 from the engine's own lookup, between definitions outside the file. Not one differs, of either kind. No edge at 5.1 touches the file |
| 3 | **Met.** httpx, `diff 0.27.0 0.28.1`, `diff --all` and `show --deps` of three definitions: text and standard error are `main`'s, byte for byte. The JSON differs by `files_not_covered` and `files_not_covered_from` (both empty) in `diff`, and `covered` and `files_not_covered` in `show`, and nothing else. The same for the `diff` of part 3 on the 582-file Django project (63 s with either binary) |
| 4 | **Met, with a note.** With a stand-in that always fails, the second and third calls, and a `show --deps`, start no run. Each still asks the stand-in its version, as every call does: the version is part of the key. `--retry` runs it again |

Also measured:

- **The way round by hand.** Django 5.1 with the file named in an ignore file: one
  run of the indexer, exit 0, and the counts of names are those of the commit that
  deletes the file. An ignored file is not listed as not covered.
- **A second call with an ignore file** costs nothing that shows: on Django
  `index --deps` again takes 6.2 s with one and without, a `show` 7.2 s; on httpx a
  warm `diff` takes 1.2 s either way.
- **Not timed:** a `diff` whose two ends each fail on a different file. No real
  repository at hand has one. The tests fix the number of runs (four to seven in
  their plain cases, fifteen at the bound); on a tree like Django each run is one to
  two minutes.

The whole-branch review read all six tasks' work against the design and asked for one
wave of fixes; a second reviewer checked the wave. 1,197 tests pass; the linter and
the language-neutral check are clean.

## What the build changed in the design

Three amendments, marked in the design (6.4, 6.6, 6.8). They were the builder's
rulings; the owner confirmed them with the merge, 4 December 2026.

1. **6.4: the ignored files and the files left out by request are hashed as two
   lists.** As designed, an ignored file and an asked-for file gave one key, but only
   the asked-for one is recorded as not covered; a half stored for one would have
   answered for the other.
2. **6.8: the fallback reason is never a stack frame**, and a path from the root is
   given by its last part, in a reason and in a file's why. As designed, the reason on
   an unrecognised failure was a line of the indexer's stack with a path of the
   user's machine in it. The `[failure]` table gained a `skip` expression for this.
3. **6.6: a failed ask of `diff` ends with that run's reason**, and a remembered
   failure that named files keeps the advice to ignore them. As designed it advised
   `--retry`, which would run six times to fail the same way.

## Known limits

- **`diff` cannot even out a file the engine itself does not read** (a stub file, or
  one over the size limit) that fails at one revision only. A difference through a
  dependency there may be the indexer's, with no note.
- **`--retry` does not ask again for files already left out of a stored result**; only
  removing the dependency file does. It forgets outside the tree's lock, so a call
  running at the same moment can remember the failure again.
- **Worst case, a tree costs six runs of the budget**, and a `diff` four more asks.
  This is in the README where the budget is.
- **A reason can still hold a path from the root** when the path follows two opening
  characters or an `=` (`("/a/b")`, `--out=/a/b`). The real indexer's lines do not.
  A line that is only a directory path gives an empty reason.
- **A file name that is not UTF-8** in the indexer's error output is matched lossily.
- Some failures of the engine's own are kept from being remembered in one place only
  (where the entry is built), not where the failure is made.
- Minor, not fixed: two lines over the wrap width; the evening tests share a long test
  file; `language_half` takes its arguments by position.

## Left for the owner

Nothing: the three amendments were confirmed with the merge.

## Rulings made during the build

Each was made by the builder's controller without stopping for the owner; each says
what it costs if wrong.

1. The three amendments above. *A key of one more variety; a reason one step less
   literal; a longer line.*
2. A name the indexer gives outside the tree is shown by its last part, and the kept
   error output has it in full. *The reason is less exact.*
3. A dependency file that cannot be written fails the call, rather than the failure
   going unremembered in silence. *The indexer's own reason is not in that message.*
4. A program that could not be started is not remembered. *Each call tries again.*
5. Control characters are stripped from what the indexer says of a file. *None.*
6. When a failing run writes no error output, an older errors file for the tree is
   removed. *None.*
7. `run` keeps a large error type, with the linter's warning silenced. *A value of 136
   bytes moved once a run.*
8. Tests outside the tasks' lists were changed where the new behaviour made them
   false (a failed run is no longer run again; the dependency file's version is 2).
   *None.*
9. The fix wave took the review's four important findings and seven smaller ones, and
   left the limits above. *The limits stand until a later change.*
10. The second reviewer's three small findings on the fix wave were left. *An
    unhelpful reason in rare shapes of error line.*

## Where things are

- Design and plan: `docs/design/2026-12-03-indexer-failures.md`,
  `docs/plans/2026-12-03-indexer-failures.md`.
- The pattern that finds the file: the `[failure]` table of
  `languages/python/deps.toml`.
- The spike: `spikes/2026-12-one-file/`; its `edges/` is the program bar 2 used.
