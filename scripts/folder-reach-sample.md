# The sample of the folder-reach measurement

The rule that picks the commits on which `leyline diff HEAD WORKTREE` (the last commit
against the uncommitted working folder) is checked against `leyline diff PARENT COMMIT`
(two commits of real history), fixed before the first run. It is applied by
`crates/leyline-cli/tests/folder_reach_corpus.rs`, the ignored test
`the_folder_lists_what_the_commit_lists_on_httpx`.

## The commits

httpx, at `HTTPX_COMMIT` of `crates/leyline-cli/tests/common/corpora.rs`: the 50 commits
before it on its first-parent line, newest first. A merge commit is left out. The corpus
clone `target/corpora/httpx` is never written: each run clones it locally into
`target/folder-reach-corpus/`, made anew, and keeps its store beside that clone.

## What is compared

For each commit, its parent is made HEAD and the commit's files are left in the working
folder. `diff HEAD WORKTREE --json` is run twice, and the two outputs must be the same
bytes. The commit is then checked out and `diff PARENT COMMIT --json` is run.

- `listed` is every address under a cause or in `unattributed` of the commit's
  `through_dependency`; `reached` is the same for the folder's.
- A **miss** is an address in `listed` that is in neither `reached` nor the folder's
  `cannot_speak_for`: the folder neither names the definition nor says it cannot speak
  for it.
- An **extra** is an address in `reached` that is not in `listed`. An extra is under a
  cause when the folder lists it under one, and apart when it is only in `unattributed`.

A miss is **indexer noise** when the commit lists it only because the indexer named a
symbol outside the repository differently in its two runs (for instance
`python-stdlib genericpath/exists().` at the parent and `python-stdlib genericpath/isdir().`
at the commit, for the same unchanged text). The indexer's choice changes from run to run,
so no fixed list can name these. The rule, which asks `leyline show ADDRESS --at REV --json`
for `kind`, `uses` and `uses_outside`:

- The commit lists the miss in `unattributed`.
- The members start with the miss. Each is shown at the commit; a module is dropped (it is
  no member and nothing is walked from it; a miss that is a module is no noise). Of the
  others, each address of its `uses` that the commit lists, under a cause or in
  `unattributed`, is a member too, once. A used address the commit does not list is not
  followed.
- Every member is shown at both ends with `uses` and `uses_outside` stored, and its `uses`
  at the parent are the same addresses as at the commit. The address at the parent is the
  `from` of the member's entry in the commit's `through_dependency` when it has one.
- For at least one member the `uses_outside` differ between the two ends.

A `show` that fails, or whose answer lacks those keys, makes the miss no noise. A miss is
classed in this order: in `KNOWN_LIMIT`; else indexer noise; else unknown.

What the rule cannot tell apart: when a file gets a name outside the repository through
another file's import line and the commit edits that line, the miss has the same shape
(same `uses`, other `uses_outside`). That is the folder's stated limit, not noise, and the
rule counts it as noise. So each miss counted as noise is printed on stderr and written to
`definitions.tsv` with the symbols that differ, to be read.

A commit is counted and left out, with its reason, when the folder's answer has a file
`held` or `broken`, when either command fails (the first line of its error output is
kept, and printed on stderr as it happens), or when either `through_dependency` is null
(a half could not be had).

## The bar

The test fails when fewer than 40 commits were compared, when two runs of the folder's
command differ, when the commits compared list no definition at all (so that it cannot
pass on nothing), or when a miss is neither in `KNOWN_LIMIT` nor indexer noise.
`KNOWN_LIMIT` is a list of `(commit, address)` that starts empty and gets an entry only
after the case was read and the folder's stated limit explains it: a name that a file gets
through another file's import line is not followed, so when that import line is edited,
what uses the name in other files is in neither of the folder's lists. It sets no bar on
extras. It prints the totals: commits in the window, compared, left out by reason,
definitions listed, how many were reached, how many only in `cannot_speak_for`, misses
(with how many are known limit and how many indexer noise), and extras under a cause and
apart.

## Running it

```
scripts/fetch-corpora.sh
LEYLINE_SCIP_PYTHON=<the scip-python program> \
  cargo test --release -p sorcerer-leyline --test folder_reach_corpus -- --ignored --nocapture
```

`scripts/fetch-corpora.sh` makes the httpx clone; `LEYLINE_SCIP_PYTHON` names the indexer
(`node` must be on `PATH`). Without either the test prints why and passes; with
`LEYLINE_REQUIRE_TOOLS` set it fails instead.

It needs about 51 runs of the indexer, one for each tree at an end of a commit: a commit
and the parent of the next newer one are the same tree, so the 50 commits have about 51
ends between them. It is not in CI.

## Where it writes

Under `target/folder-reach-corpus/`: the clone (`repo/`), the store (`store.db`),
`commits.tsv` (one row for each commit, in the window's order, with its status, the sizes
of `listed`, `reached` and `cannot_speak_for`, how many of `listed` each covered, the
misses, `noise` (how many of those misses were counted as indexer noise), the extras
under a cause, the extras apart and the size of `inputs_changed`) and `definitions.tsv`
(one row for each miss and each extra, sorted by commit order then address, with the
causes it is under and an `evidence` column). A miss counted as indexer noise has the
kind `miss_noise` and as evidence `<member>: <symbols only at the parent> -> <symbols
only at the commit>`, `-` for none; any other miss keeps the kind `miss`, and the
evidence is empty for every row but a noise miss.

Besides those, the runs of `leyline` and `git` are given a home made for the test's
process, `leyline-folder-reach-home-<process id>` in the system's temporary directory,
made if missing and not removed, so that the machine's git configuration is never read; and
`LEYLINE_HOME` is set to `target/corpus-tests-home`, the folder the corpus tests share,
from which `leyline` reads the indexer `setup` installed.
