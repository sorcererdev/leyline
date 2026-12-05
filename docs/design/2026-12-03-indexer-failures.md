# A file the indexer cannot analyse

Status: approved by the owner, 3 December 2026. The plan is `docs/plans/2026-12-03-indexer-failures.md`. Amended in three places by the final review of the build, 4 December 2026 (6.4, 6.6, 6.8, each marked); the amendments were the builder's rulings, and the owner confirmed them with the merge, 4 December 2026.

What the engine does when the indexer of the dependency half fails on one file of a
tree. It changes, in `docs/design/2026-11-17-engine-m1-part3-dependency-half.md`
("part 3"), what is exported and stored (8.2, 8.6) and what `diff`, `index` and `show`
print (8.7 to 8.9), and it builds on
`docs/design/2026-12-03-setup-and-fail-loudly.md` ("the setup design"), whose failure
messages it keeps.

## 1. Why

On Django 5.1 the dependency half cannot be had at all. One test file of 2,788 Python
files makes the indexer end with an internal error, and with it goes every answer about
the other 2,787. Three defects were reported from that run:

1. One file fails the whole half, and the reason shown is `scip-python failed: }`.
2. The failure is not remembered: every call runs the indexer again, about 90 seconds,
   to fail the same way.
3. A file named in the ignore file is still shown to the indexer, so the user cannot
   get round the failure either.

The owner chose, between the engine leaving such a file out itself and the command
failing until the user skips the file, the first: leave it out and say so.

## 2. What was looked at

A spike, `spikes/2026-12-one-file/`, with the indexer started as the engine starts it:

- **Django 5.1 as it is:** exit 1 after 84 s. The error output names the file:
  `currentFilepath: '<absolute path>/tests/model_enums/tests.py',` then `error: Error:
  Debug Failure. False expression.` Its last line is `}`. The same on every run and
  with both copies of the indexer.
- **Without that file in the tree:** exit 0 in 74 to 76 s. One file is the whole
  failure.
- **The indexer's own `exclude` setting does not keep a file out.** It did on Django,
  where nothing imports the file. On httpx a file named in `exclude` that other files
  import was indexed all the same. Only taking the file out of the export always works.
- **Leaving a file out loses more than the file.** On httpx, with `httpx/_urls.py`
  taken out, the index mentions its class `URL` nowhere (769 mentions before). The
  engine then finds 86 of the class's 146 users by its own lookup of imported names,
  and none of the users of the method `URL.copy_with`, for which it prints `used by -`
  today. Names not resolved in the tree go from 4,998 to 5,915 of 24,750.
- **Today's code** (`crates/montjoie-deps/src/tree.rs`, `runner.rs`): what the index
  says is stored under a key of the tree, the language, the indexer, its version and
  the language's `deps.toml`. A failed run stores nothing. The ignore set is applied
  after the index is read, when the graph is derived, and never to the export.

## 3. Goals

1. A file the indexer cannot analyse costs that file, not the tree's whole dependency
   half.
2. Every answer drawn from a half that leaves a file out says so, at its top and in its
   JSON, and says per definition where it matters.
3. A `diff` reports no change through a dependency that comes only from a file being
   left out at one revision and not at the other.
4. A run that failed is not paid for twice.
5. A failure that remains names what failed in words a person can act on.
6. A file the ignore set matches is not shown to the indexer.

## 4. Non-goals

- Mending the indexer, or sending its authors a report.
- A file the indexer hangs on. It names no file, so the run is over its budget as
  today; the ignore file is the way out, and now works (6.7).
- Using the partial index a failed run leaves behind.
- A limit of time per file inside the indexer.
- Files the engine itself skips as too large: they are still exported, as today.
- The property listed as a user of itself, reported from the same session. It is
  another defect.

## 5. Anti-goals

- An answer that looks complete when a file was left out.
- Leaving out a file the indexer did not name, or one outside the export.
- Running the indexer again and again without a bound.
- A `used by -` that means "not known".
- Anything that changes an answer on a tree the indexer analyses whole.

## 6. The design

Two words. A file is **not covered** when the engine reads it and the indexer was not
shown it, because the indexer could not analyse it or because a `diff` asked for it to
be left out (6.5). A file is **ignored** when the ignore set matches it: the engine
does not read it either, and it has no definitions.

### 6.1 Running again without the file

The language's `deps.toml` gains a pattern that finds, in the indexer's error output,
the file it could not analyse and a line of why. For `scip-python` it matches the two
lines quoted in section 2, taking the path and `Error: Debug Failure. False
expression.` The last match in the output is the one used.

When a run fails and the pattern names a file, the engine takes that file out of the
export and runs the indexer again, under the same lock, until a run succeeds. It stops,
and the half fails, when:

- the pattern names nothing, or the run was over its budget;
- the path named, once the export's own directory is taken off its front, is not
  exactly a file the engine exported for this run; or
- a sixth file would be left out: at most `MAX_NOT_COVERED` = 5 files are left out of
  one tree this way.

`--indexer-budget` is the budget of each run, not of all of them. Before each further
run a line goes to stderr:

```
scip-python could not analyse tests/model_enums/tests.py; running it again without that file…
```

### 6.2 What is stored

- **With what the index says:** the files not covered, each with its line of why, in
  the order found. They are part of the stored entry, under today's key: which files
  the indexer cannot analyse depends on the tree and the indexer, as the index does.
- **A failed run** (6.6).
- The dependency file's version moves from 1 to 2. By its own rule the file is deleted
  and made again, so every tree is indexed once more.
- `deps.toml` changes (6.1), which by its own rule also runs the indexer again.

### 6.3 What the commands say

`TreeDeps` carries the files not covered, each with its why: only those the engine
reads under the options of the call.

**The note.** Whenever an output shows anything from a half with files not covered, its
first lines are, one per revision and language:

```
Not covered by the dependency half at 5.1: tests/model_enums/tests.py. What their definitions use is not known, and uses of them may be missing.
```

with the paths separated by commas. In `diff` it comes where the `--no-deps` line
comes. The command exits 0.

**The `Dependencies:` line** ends `; 1 file not covered.` (or `; 3 files not
covered.`) when there are any, and is unchanged when there are none.

**JSON.** A language's entry gains `files_not_covered`, a list of `{"path", "why"}`,
empty when the tree is covered whole. In `show --json` a definition gains `covered`,
false when its file is not covered.

In `diff` a language has one entry and one `Dependencies:` line, which describe the
revision compared to, as today. There `files_not_covered` and the line's count are that
revision's, and the entry gains `files_not_covered_from` for the other. The note has a
line for each revision that has any.

**`show`, for a definition in a file not covered:**

```
uses      incomplete: the file is not covered by the dependency half
used by   incomplete: the file is not covered by the dependency half
          tests/client/test_auth.py:test_auth_hidden_url
```

followed by what the engine did find, if anything. For a definition elsewhere the lists
are printed as today, under the note.

**`diff`.** With the rule of 6.5 a definition in a file not covered has the same
`meaning` at both revisions unless its own text changed, so it is reported as changed
or not, never as changed through a dependency for want of an index.

`defs`, `dupes` and `lineage` do not use the dependency half and do not change. A file
not covered stays in all three.

### 6.4 The key, and files left out by request

Today the export holds every file the language's `export` globs match. From now it
leaves out, besides the files of 6.1, the files **left out by request**: those the
ignore set matches (6.7) and those a `diff` asks for (6.5).

When that set is not empty for a tree, its paths, sorted, are hashed into the key's
`config`, the ignored ones and the ones asked for as two lists (amended in the final
review: an ignored file is not recorded as not covered and one asked for is, so a half
made with a file ignored must not answer for the same file asked for). When it is
empty the key is what it is today. So a half made with a file
left out by request never answers for a tree asked without, and changing the ignore
file runs the indexer again only for trees where it changes what is exported.

### 6.5 `diff`: the same files left out at both revisions

A file is **uneven** when it is not covered at one revision and is exported and
covered at the other. Left alone, every definition that uses it would differ in
`meaning` between the two for no change in the code.

`diff` asks both revisions as today. While a file is uneven, it asks the revision that
covers it again with the uneven files left out by request, which runs the indexer once
more for that revision and stores the result under its own key (6.4). The files left
out this way are files not covered at that revision, with the why `left out to match
the other revision`. They do not count towards the five of 6.1, which bounds only what
the indexer names in one run. A line goes to stderr before such a run:

```
running scip-python on 26d48e0634e6 again without tests/model_enums/tests.py, which is not covered at 5.1…
```

A file that exists at one revision only is never uneven. Files are compared by path:
a file the `diff` pairs as moved or renamed is two files here (section 10).

A run asked this way can itself name a file, which may make a file uneven at the other
revision. Each revision is asked again at most twice. If a file is still uneven then,
or a run asked this way fails, the half fails, naming the files not covered at either
revision, with the advice of 6.8: `Add them to .montjoie/ignore, or pass --no-deps to
compare without it.` Ignored at both revisions, they are uneven at neither.

### 6.6 A failure is remembered

Remembered, under the key of the run: that the indexer ended by itself with a failure
status, wrote no index that can be read, named a file that cannot be left out (6.1), or
ran over its budget, with the reason line and the budget.

Not remembered: a run ended by a signal, an indexer or helper not found, and anything
the engine itself failed at (the export, the lock, the dependency file).

A later call that would run the indexer on that tree fails at once, without running it:

```
montjoie: the dependency half cannot be had for python at 5.1: scip-python failed when it last ran on this tree: <reason>.
Run `montjoie index --deps --retry 5.1` to run it again, or pass --no-deps to compare without it.
```

- A remembered run over its budget counts only when the budget asked now is no larger.
  Its advice stays `Raise --indexer-budget, or …`, and raising it runs the indexer.
- `montjoie index --deps --retry [REV…]` forgets everything remembered for the trees
  of the revisions named, whatever was left out by request, then runs. `--retry`
  without `--deps` is a usage error.
- A failure of a run a `diff` asked for (6.5) is remembered like another, and its
  advice is that of 6.5, not `--retry`. The message of 6.5 then ends with that run's
  reason (amended in the final review).
- A remembered failure that named files it could not leave out keeps the advice of
  6.8 (`Add them to .montjoie/ignore, or …`), not `--retry`: running again would fail
  the same way (amended in the final review).
- A new version of the indexer, a change to `deps.toml` or a change to what is left
  out by request is another key, so nothing remembered applies.
- A command not asked to run the indexer (`show` without `--deps`) says what it says
  today.

### 6.7 The ignore file reaches the indexer

A file the ignore set matches is not exported. The indexer then resolves nothing
through it, where today it resolves types through files the engine does not read. This
is the one place where an answer changes on a tree the indexer analyses whole, and only
for a project with an ignore file. It also lets a project whose ignored directories put
it over the export's limits have a dependency half.

### 6.8 The reason of a failure that remains

- The pattern named a file and it could not be left out: `scip-python could not
  analyse more than 5 files (a.py, b.py, c.py, d.py, e.py, f.py)`, with the advice `Add
  them to .montjoie/ignore, or pass --no-deps to compare without it.` (`or leave out
  --deps` for `show` and `index`); or `scip-python could not analyse <what it named>,
  which is not a file of the export`.
- Otherwise: the last line of the error output that holds a letter or a digit, cut as
  today. Never `}`. Amended in the final review: nor a line the data file's `[failure]`
  table marks with its `skip` expression (the frames of a stack trace), and a path that
  starts at the root is given by its last part, in this line and in a file's why, so
  that no reason holds a path of the machine.
- The end of the error output of the last failing run on a tree, at most 64 KiB, is
  kept as `errors-<tree>.txt` beside the dependency file, for a run that left a file
  out as for one that failed. `index --deps` names that file on stderr. It is never
  read back.

### 6.9 What this touches

- `languages/python/deps.toml`: the pattern.
- `crates/montjoie-deps`: the runner (the pattern, the reason line, the error file),
  `tree.rs` (the loop, the key, what is asked to be left out), `config.rs`.
- `crates/montjoie-store`: the dependency file's version and what it holds.
- `crates/montjoie-cli`: `deps.rs`, `diff.rs`, `show.rs`, `index.rs`, `main.rs`
  (`--retry`), `render.rs`.
- Nothing under the matcher, no hash, no language's `language.toml`, `likeness.toml` or
  `tests.toml`.

## 7. Approaches

**What the engine does** (the owner's choice):

- **A. Leave the file out and say so.** Chosen. Which files the indexer cannot read is
  a fact about the tree, not a choice; the answer says it; the file stays in the
  syntactic half. Costs a second run of the indexer, once.
- **B. Fail until the user skips the file.** The pattern of `--no-deps`. Every first
  run on such a project is fail, edit, run again, and an ignored file leaves the whole
  engine.

**How a file is left out:**

- **Out of the export.** Chosen: it always works (section 2).
- **Named in the indexer's `exclude`.** Keeps references into the file, when it works.
  It does not work for a file anything imports, which is the file that matters.

**An uneven file in a `diff`:**

- **Leave it out at both revisions (6.5).** Chosen: the comparison is exact.
- **Compare as they are and warn.** No further run, and a section that may hold
  changes that are not changes. Declined by the designer; the owner may prefer it, and
  6.5 can be cut without touching the rest.

## 8. How it is checked

Tests use stand-in indexers, as the existing ones do. No test and no builder runs the
real indexer or an installer.

1. **Stand-ins:** one that fails naming a file while that file is in its tree and
   writes an index otherwise; one that always fails; one that names a file outside the
   export; one that names six files in turn; one ended by a signal.
2. **A probe repository** for 6.5, with two stand-ins: one fails on a file at the
   second revision only, the other fails on it at both. The two `diff` outputs must be
   the same, in text and in JSON, but for the why of that file at the first revision.
   A second probe has the stand-in name a new file when asked again, and a third never
   comes even, for the bound of 6.5.
3. **With the real indexer, once, by the controller, after the code is frozen:**

| Bar | What |
|---|---|
| 1 | Django 5.1 from an empty store: `index --deps 5.1` exits 0 with exactly `tests/model_enums/tests.py` not covered, the indexer having run twice. The same command again runs no indexer |
| 2 | Every edge between two definitions outside that file that rests on the index (not one the engine resolved by its own lookup, which can pass through the file) is the same at 5.1 as at a commit that deletes the file. Edges of the engine's own lookup that differ are counted and reported, without a bar |
| 3 | On httpx, `diff 0.27.0 0.28.1` and a `show --deps` are, in text, byte for byte what `main` prints; in JSON, the same but for the new fields. The same for the `diff` measured in part 3 on a 582-file Django project. Neither has an ignore file |
| 4 | With a stand-in that always fails, the second call starts no process |

## 9. Calls the designer made

1. At most five files are left out of a tree by the engine. *A project where the
   indexer fails on more gets a failure and is sent to the ignore file.*
2. The budget is per run. *A tree with five such files can take six budgets.*
3. Ignored files are not exported (6.7). *Edges through an ignored file's types are
   lost for projects with an ignore file.*
4. An uneven file is left out at both revisions (6.5). *One more run of the indexer
   for a `diff` across the commit where a file starts or stops failing.*
5. Failures are remembered, a run over budget included, and a run ended by a signal is
   not. *A failure caused by a loaded machine is repeated until `--retry` or a larger
   budget.*
6. The retry is a flag of `index --deps`. *One more thing to type; no other command
   gains a flag.*
7. The pattern lives in `deps.toml` and the dependency file's version moves. *Every
   store indexes once more.*
8. The error output is kept as a file beside the dependency file and never shown.
   *One small file per tree that ever failed.*
9. The note is one line of fixed words per revision and language. *It does not say why
   each file failed; the JSON and stderr do.*
10. The JSON field is `files_not_covered`, not `not_covered`, which the
    question-commands design uses for something else. *None.*
11. In `diff`'s JSON the revision compared from has its own field,
    `files_not_covered_from`, beside an entry that otherwise describes the other
    revision. *A reader of the JSON must look at both.*
12. A `diff` asks each revision again at most twice, and what it leaves out by request
    is not counted in the five. *Two revisions that never come even fail, and are sent
    to the ignore file.*

## 10. Risks

| Risk | What happens | What is done |
|---|---|---|
| A later version of the indexer words its error differently | The pattern names nothing; the half fails as today, with a better reason | The version is pinned and is part of the key |
| A tree's file makes the indexer print the pattern for another file | A file that could be analysed is left out | Only an exported file is accepted, and it is listed as not covered |
| Taking a file out makes the indexer fail on another | More runs | The bound of five |
| The users the engine still finds for a definition not covered read as the whole list | A wrong conclusion | The list is headed `incomplete` |
| A project relied on types resolved through ignored files | Fewer edges | Said in 6.7 and in the outcome; measured on the projects at hand |
| A file is moved or renamed between two revisions and fails at one of them only | It is not seen as uneven, and definitions that use it may be listed as changed through a dependency | Accepted: it needs a move and a change in what fails in one `diff`. The note names the file at the revision where it is not covered |

## 11. For the question commands

`docs/design/2026-12-03-question-commands.md` calls an answer complete when no file of
the tree was left unread. A file not covered is such a file: those commands take
`TreeDeps`'s list, count it with the files not read, and never say `complete` for a
target in a file not covered.

## 12. Left to the builder

- The pattern's exact expression, and where the stored entry keeps the files not
  covered and the remembered failures.
- Whether the export is made again for each run or the file is deleted from it.
- The names of the new types and fields inside the crates.
