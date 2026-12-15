# The sample of the rename measurement

The rule that picks the definitions `leyline rename` is measured on (structural rename
design, "How it is judged", bars 1 to 5), fixed before the first run. It is applied by
`crates/leyline-cli/tests/rename_corpus.rs`; its unit tests there plant input for each
part of it.

## The commits

- httpx: `HTTPX_COMMIT` of `crates/leyline-cli/tests/common/corpora.rs` (tag 0.28.1).
  The corpus clone `target/corpora/httpx` is never written: each run clones it locally
  into a folder of the test's own under `target/rename-corpus/`, made anew.
- Django: whatever commit `target/corpora/django` has checked out (a shallow clone at a
  release tag), printed in the first line of the test's output. That clone is read in
  place and never written: only dry runs, with the store in a folder of the test's own
  under `target/rename-corpus/`.

## The definitions

The input is the command's own list, `leyline defs --json` at that commit; no second
parser is used. From it a definition is kept when all of these hold:

1. Its `kind` is `function`, `class` or `constant`, the kinds `defs` gives a function,
   a class and a constant. A module is never kept.
2. Its language has dependency data (`DepsConfig`): the command renames only there.
3. Its path is not test code: no pattern of its language's `tests.toml` matches it (the
   patterns are read in gitignore syntax, as everywhere else in the engine).
4. It is not nested in a function. Its container is the definition whose qualified name
   is its own with the last `.`-separated part taken off, in the same file; a definition
   with no `.` in its name is at the top of its module. A definition kept by `defs`
   whose container, or any container further out, is a `function` is left out. (`defs`
   lists no function inside a function, so this leaves out what else it may list
   there.) A definition whose container is not in the list is left out too.
5. The language does not call its name: its own name (the last part of its qualified
   name) and the new name are both names for which `DepsConfig::calls` is false. For
   Python, that is a name that starts and ends with `__`.

Addresses are taken without their ordinals (`#2`, `#3`), as `rename` writes and finds
them: every definition with one address is one target. Each address is kept once.

## The two groups

- **Methods:** a kept definition of kind `function` whose container is a `class`.
- **The rest:** every other kept definition: a function or a constant at the top of its
  module, a constant inside a class (should `defs` list one), and every class. A class
  whose container is a class is in this group, not among the methods: a method here is a
  function.

Each group is sorted by address (byte order).

## The picks

From a group of `len` definitions, `n` are taken evenly spaced: the one at index
`floor(j * len / n)` for `j` in `0..n`. When `len` is less than `n`, all are taken.

| corpus | the rest | methods |
|--------|----------|---------|
| httpx  | 40       | 20      |
| Django | 14       | 6       |

`a_rename_twice_gives_the_same_bytes` takes the first five of httpx's rest, in that
order.

The new name is the old own name followed by `_renamed`.

## What is reported

One line per rename, tab-separated: group, address, status, places edited, the counts of
`not_settled`, `mentions` and `files_not_read`, the time of each check (from the line
`checks: ...` on the error stream; `-` for a check that did not run), whether the
project's tests passed (httpx), how many definitions `changed` reads as `body_changed`
beyond the read-back's two exceptions (httpx, observed, not asserted: design bar 5), and
the reason of a refusal, or `the command failed: ...`. The two exceptions are the
definitions in the rename's `read_as_changed` and the definitions that hold an edited
export entry: a definition whose lines (`start_line` to `end_line` in `defs --json` at
HEAD) hold the line of one of the rename's `exports` items in its file, the module
included. The file of each test (`renames.tsv` in its folder) also names the definitions
beyond the exceptions, keeps the refusal's message as written, and, when the project's
tests failed after a rename, gives the first failing test (from pytest's `FAILED ` or
`ERROR ` summary line) and the first line of the output that starts with `E ` (trimmed,
tabs replaced by spaces). The whole output of each failed run is kept beside it, in a
file named after the rename's address, every character but a letter, a digit, `.`, `-`
and `_` replaced by `_`, with `.log` added.

A dry run is refused when its status is 1 and the error stream has a line starting with
`leyline: `. Any other status that is not 0 or 3 (2, a panic, a kill), or 1 with no such
line, is **the command failed**: it is not a refusal, it is counted on its own row, and the
test fails at the end naming it.

Then the totals, for the rest and for the methods apart: how many were written (Django:
would be written) with the three lists empty; how many with a list not empty, and for
each list how many renames it was not empty in; how many were refused, counted by
reason; how many dry runs the command failed in; on httpx, how many passed both checks
and failed the tests, and of those how many had `not_settled` not empty and how many had
the three lists empty; and the median and the largest time of each check.

On httpx the totals are followed by one line for each rename that was written with a list
not empty and failed the tests: its address, the lists that were not empty with their
counts, the first failing test and its first `E ` line. Design bar 1 is that no rename
that ends with the three lists empty may fail the tests, and that a rename that ends with
a list not empty and fails them is reported, with whether a list names what failed. So
the httpx test fails at the end for a rename written with the three lists empty that
failed the tests, naming each; for a rename that differs from its dry run in its status or
its answer but for `written`; and for a dry run in which the command failed. A rename
written with a list not empty that failed the tests does not fail it, and the two totals
rows of renames that passed both checks and failed the tests still count it.

### How a reason is normalised

The reason is the first line of the error stream that starts with `leyline: `, that
prefix taken off.

- A failed check, `the rename fails the check NAME...`, counts as `check NAME`
  (`check read back`, `check indexed again`, `check resolved again`).
- Any other message is cut into words at spaces. A word, with the punctuation around it
  (`( ) , ; : " '` and a final `.`) set apart, is replaced by `…` unless it is made only
  of ASCII letters, `'` and `-`, is all lower case or all upper case, and is neither the
  old nor the new name. Paths, addresses, numbers and capitalised names go; the words of
  the message stay. Replaced words separated only by `, ` become one `…`. So two
  refusals that differ only by the definitions or files they name count as one reason.
  A name written all in lower case without `_`, `.` or a digit (a base `object`, say)
  stays, and may split one reason in two.
