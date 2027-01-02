# Leyline

A code navigator for the editor. The codebase is read into a graph of symbols and edges,
drawn as a zoomable 2.5D city, and kept live as you type. Zoomed all the way out you see
the stack; zoomed all the way in you are in the editor. The same graph feeds a continuous
AI reviewer, team plans drawn as ghost buildings, and conventions the city can check.

The name: a ley line is a line of power under the land that other things draw on. Leyline is the layer the other tools read from. Its command is `leyline`; its crates are `sorcerer-leyline` and `sorcerer-leyline-*`. Until December 2026 it was called Montjoie.

## Status

The syntactic layer is built: `leyline` reads a commit's tree, finds every definition in
each source file, and gives each one an identity based on its content. Seventeen commands exist
so far (`defs`, `show`, `index`, `lineage`, `diff`, `dupes`, `users`, `uses`, `reach`,
`changed`, `city`, `changes`, `origin`, `copies`, `rename`, `doctor`, `setup`); the plan below is the longer road.

Build:

```sh
cargo build --release    # the binary is target/release/leyline
```

It builds and runs on Linux, macOS and Windows; on Windows, all but the dependency half
for Python, which waits on its indexer (see below). No grammar is compiled in: a grammar
not yet on the machine is fetched the first time a file of its language is read (see
"Grammars" below).

**Checks.** CI's `check` job runs these on Linux, macOS and Windows:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `scripts/test-grammars.sh`, then
  `LEYLINE_REQUIRE_TOOLS=1 cargo test --workspace --no-fail-fast`

and these on Linux only:

- `scripts/check-language-neutral.sh`: no language's name in the crates' code outside
  the language registry.
- `scripts/check-mod-rs.sh`: a `mod.rs` holds only declarations.
- `scripts/check-platform.sh`: no code that asks which system it runs on outside
  `crates/leyline-platform/`.
- `scripts/check-layers-test.sh`: the layer check refuses what it should and passes
  clean code.
- `scripts/check-layers.sh`: in a crate sorted into layers, no code uses a layer
  outside its own, and the domain and the use cases reach nothing outside the program.
  Every crate is sorted into layers but `leyline-platform` and `leyline-testkit`. The
  layers and the rule are in [docs/layers.md](docs/layers.md).

Run `scripts/test-grammars.sh` once before the first `cargo test`. It builds the grammars
the tests load into `target/test-grammars`, or into `$CARGO_TARGET_DIR/test-grammars`
when `CARGO_TARGET_DIR` is set: the core fetches each grammar's source at the commit it
pins, with `git`, and compiles it with a C compiler, so the script needs `git`, a C
compiler and the network. It does nothing for a grammar already built; run it again when
the core's version changes. `.cargo/config.toml` sets `LEYLINE_GRAMMARS` for cargo to
`target/test-grammars` in the repository, and only to that, so no test fetches anything.
With `CARGO_TARGET_DIR` set, set `LEYLINE_GRAMMARS` yourself to
`$CARGO_TARGET_DIR/test-grammars`; a variable already set wins over the config. Without
the folder, the tests fail and name the script.

With `LEYLINE_REQUIRE_TOOLS=1`, a test that lacks a tool fails instead of saying it did
not run. The tools are ruff 0.15.4 and ormolu 0.9.0.0. A test that cannot run on a
system at all, such as one that checks a file's mode on Windows, says so and passes.

On Windows, the tests that make a symbolic link need the right to make one (Developer
Mode, or an administrator). Without it they say they did not run, and fail when
`LEYLINE_REQUIRE_TOOLS=1` is set. GitHub's hosted Windows runners have the right.

The dependency half, what each definition uses and what changed through a dependency
(`diff`, `index --deps`, `show --deps`, `users`, `uses`, `reach`), needs the language's indexer: for Python,
`scip-python`, which runs on [Node.js](https://nodejs.org). Install Node.js, then run
`leyline setup` once:

```console
$ leyline setup
installing scip-python 0.6.8 into /home/me/.cache/leyline/indexers/python/scip-python-0.6.8
running npm ci --ignore-scripts --no-audit --no-fund (/usr/bin/npm) in a new folder beside it: npm fetches what its files list, from where its own configuration says
checking scip-python 0.6.8 on a one-file tree
scip-python 0.6.8: installed in /home/me/.cache/leyline/indexers/python/scip-python-0.6.8
```

`setup` installs each language's indexer at the version the engine was measured with
into the user's folder, under `indexers/<language>/<indexer>-<version>/`. The user's
folder is `$LEYLINE_HOME` when it is set; else, on Windows, `%LOCALAPPDATA%\leyline`; on
macOS, Linux and other systems, `$XDG_CACHE_HOME/leyline` when that variable is an
absolute path, else `~/.cache/leyline`. A Mac that ran `setup` before should run it once
more: the old folder `~/Library/Caches/leyline` is not read, and can be removed by hand.
A value of `XDG_CACHE_HOME`, `HOME` or `%LOCALAPPDATA%` that is not UTF-8 is not used;
`LEYLINE_HOME` takes any path.
It fetches from npm, with
your own npm configuration, and only when you run it: `npm ci` on a lockfile the binary
carries, which pins every package with its hash, with no package's scripts run (`npm`
is found through `LEYLINE_NPM`, then `PATH`; `node` through `LEYLINE_NODE`, then
`PATH`). It keeps the copy only once it gives the pinned version and, run isolated as
any other command runs it, indexes a one-file tree into an index that holds that file.
It needs no repository; run again, it says `already installed` and fetches
nothing. Deleting the `indexers` folder undoes it. When it cannot install, it says why on one line
and exits 1; for a missing program, a second line says what to install or which
variable to set (`Install node or set LEYLINE_NODE.`), and for a variable that names
something that cannot be run, to correct or unset it (`Correct or unset
LEYLINE_NODE.`). On Windows, `npm` and the indexer are the command files npm makes
(`npm.cmd`, `scip-python.cmd`), and they are run as Windows runs them.

On Windows the dependency half for Python does not work today: the pinned indexer,
scip-python 0.6.8, dies as it starts there, in its own code (it makes a regular
expression of the path separator, which is a lone backslash on Windows; see
[sourcegraph/scip-python issue 210](https://github.com/sourcegraph/scip-python/issues/210)).
`leyline setup` installs it, finds that it cannot run, says `leyline: scip-python could
not be installed: scip-python failed: ...` and exits 1, leaving no copy in the user's
folder. The commands that need the half then fail as they do wherever the indexer is not
installed, and `doctor` says it is not installed. What the runs on Windows prove is this:
the whole test suite passes there, with a stand-in in the indexer's place, and `setup`
installs the indexer and reports its failure; no real indexer has run there. When one
does, through `LEYLINE_SCIP_PYTHON`, a tree with a file name Windows would change (one
ending in a dot or a space, one holding `:`, a device name such as `con`) is refused
with a message that names the file, and whether node would run a program the tree
holds under the name `python` is not proven.

The indexer is found in this order: the path its variable gives (for Python,
`LEYLINE_SCIP_PYTHON`), the explicit override; the copy `setup` installed; the first
on `PATH`. No other command installs an indexer: `diff`, `index`, `show`, the
questions and `doctor` never do, and a command that needs the half and cannot have it fails and says
to run `leyline setup`. The one other thing fetched is a grammar, at its first use (below).

**Grammars.** No grammar is compiled into Leyline. Each language's grammar is a shared
library, loaded at run time through `sorcerer-core` 0.17.1, the monorepo's core crate, at
the revision its `languages/<name>/SOURCES` names. Only the grammar comes from the core:
the rules a language is read with stay in `languages/<name>/`. By default the libraries
are in the user's cache, which the monorepo's other tools share: on Linux and macOS,
`$XDG_CACHE_HOME/sorcerer/grammars`, else `~/.cache/sorcerer/grammars` (on macOS too,
not `~/Library/Caches`); on Windows, `%LOCALAPPDATA%\sorcerer\grammars`. A grammar that
is not there is fetched the first time a file of its language is parsed, after one line
on stderr:

```text
leyline: fetching the python grammar (first use on this machine)
```

The core downloads the library built for the system from the monorepo's GitHub release
for its version, and keeps it only when its SHA-256 matches the one in the same release.
When that fails, it fetches the grammar's source at the pinned revision with `git` and
compiles it with the first of `cc`, `gcc` and `clang` on `PATH`. So the first run that
reads a language needs the network, and `git` and a C compiler where the download cannot
be had. A grammar already in the cache prints nothing and fetches nothing. A library in
the cache is trusted by its name, which holds the revision, the grammar format, the
system and the processor. A repository's own language files (`.sorcerer/languages`)
are never read, so a repository cannot choose a grammar. A relative `XDG_CACHE_HOME`,
`HOME` or `LOCALAPPDATA` is ignored, as if unset, so that the cache is never inside the
repository being read. When one of git's own repository variables is set, as git sets
`GIT_DIR` for a hook, the build from source is not tried, since the core's `git` would
act on that repository; only the download is.

When `LEYLINE_GRAMMARS` names a folder, grammars are loaded from that folder only, and
nothing is ever fetched or built. The folder has the cache's layout, so a copy of the
cache works: that is how to prepare a machine with no network. The copy must come from a
machine of the same system, processor and grammar format, since a library's name holds
all three. The path must be absolute: a relative one would be read from the directory
leyline runs in, normally the repository being read, so every command that parses
refuses it, saying so, and `doctor` says each grammar is not known. Empty, the variable
is as if unset. Inside this repository, `cargo run` is in folder mode, since
`.cargo/config.toml` sets the variable for it as for the tests.

A grammar that cannot be had stops the command: nothing on stdout, exit status 1, and on
stderr `leyline: the python grammar could not be had: ` and the reason, which says what
to install or set (with `LEYLINE_GRAMMARS`, `<folder> has no python grammar`). A command
never goes on without a file's definitions. A command that parses nothing, such as
`doctor`, needs no grammar. In `city --watch`, a failure the core remembers for the
process (a download that failed on a machine with no C compiler, a library that would not
load) lasts until the command is started again.

List the definitions at a revision (`--at`, default `HEAD`), optionally only those in a
file or under a directory. The path is read like git reads one: relative to the directory
you run from (or `-C DIR`), so `leyline defs .` in `src/` lists `src/`. A path that
matches no indexed file prints no rows (with `--json`, an empty `definitions` list) and
says so on stderr.

For a repository whose `src/shop.py` holds a module constant, two top-level functions
named `top`, a class with a static method and a nested class, and a function under an
`if`, beside a small
`src/util.py` (the fixture of the CLI tests), the first run indexes the commit:

```console
$ leyline defs src/shop.py
indexed 2 files (2 parsed, 0 cached); skipped 0 large, 0 with non-UTF-8 paths, 0 symlinks, 0 submodules, 0 ignored
src/shop.py                 module    5d5c633fe02b
src/shop.py:LIMIT           constant  9dd08388c23e
src/shop.py:top             function  ef674d8f0473
src/shop.py:Shop            class     78e8b3ea20cd
src/shop.py:Shop.open       function  f565509caeba
src/shop.py:Shop.Till       class     3272a093bd33
src/shop.py:Shop.Till.ring  function  a1874e87b38e
src/shop.py:windows_only    function  a56f2decde4e
src/shop.py:top#2           function  3bdb01dd1ece
```

The first line is the stderr summary; each line after it is a definition's address, its
kind and the first 12 hex characters of its shape. The second `top` is `top#2`. A
function inside a function is part of the definition around it, so the fixture's `inner`
has no line of its own; `windows_only`, under an `if` at module level, has one.

Nine languages are read: Python, Haskell, Rust, TypeScript, TSX, JavaScript, TOML, JSON and Markdown. Rust has definitions and history;
`users`, `uses` and `reach` have no indexer for it yet. A Rust method is addressed through
its `impl` block, a container named by its header: `src/a.rs:impl Display for Foo.fmt`.
The header is written without the block's own generic parameter list (`impl<T> Foo<T>` is
`impl Foo<T>`), and two blocks of one name in one file are `impl Foo` and `impl Foo#2`. A
bare name such as `fmt` lists the candidates. Such an address holds spaces, so quote it in
a shell; `Foo.fmt` and `Foo::fmt` are not addresses. An item with attributes starts at
its first attribute, and an inline `mod` is a definition of kind `module`.

TypeScript (`.ts`, `.mts`, `.cts`), TSX (`.tsx`) and JavaScript (`.js`, `.mjs`, `.cjs`,
`.jsx`) are three more, with definitions and history and no indexer yet. TSX is a
language of its own because it needs its own grammar; it shares TypeScript's data files.
A `const` bound to an arrow or a function is a `function`
(`app/refund.tsx:RefundSummary`); overload signatures are one definition with their
implementation; an anonymous default export is named `default`, and the methods of
`export default { ... }` are its members (`default.routes`). A comment on its own lines
directly above a definition is in its span, not its hash. What each captures, and the
known limits, are in `languages/typescript/SOURCES`.

TOML (`.toml`) is read as data: its definitions are its parts, each table (kind `table`,
named by its header's key: `config/default.toml:server.limits`) and each key at the top
of the file before the first table (kind `key`). `[server]` and `[server.limits]` are
siblings: one ends where the other begins. A table's keys are in its hash, not parts of
their own. See `languages/toml/SOURCES`.

JSON (`.json`) is read the same way: each key of the top-level object, with its value,
is a part of kind `key` named without its quotes (`fixtures/orders.json:orders`). The
comma after a value is the object's, not the part's. See `languages/json/SOURCES`.

Markdown (`.md`, `.markdown`) too: a section, a heading and everything up to the next
heading of the same or a higher level, is a part of kind `section`, named by its
heading's text and holding the sections below it, so its name is its heading path
(`docs/refunds.md:Refund rules.Restocking fee`). Text before the first heading is the
module's. A section's hash is its text, with the sections below it as holes. See
`languages/markdown/SOURCES`.

Show one definition by address, by name (`show top` lists both `top` and `top#2`), or by
a hex prefix (six or more characters) of its shape or skeleton; anything but exactly one
match exits with code 2 and lists the candidates:

```console
$ leyline show src/shop.py:Shop.open
indexed 2 files (2 parsed, 0 cached); skipped 0 large, 0 with non-UTF-8 paths, 0 symlinks, 0 submodules, 0 ignored
address   src/shop.py:Shop.open
lineage   -
kind      function
language  python
lines     13-15
shape     f565509caeba479b7567569b18cd23c0481fa2db36414e3f50d87b015f506a50
skeleton  43433ec9b76c68627947add28842d50b9b41a19ff6df3adfe02680a19c9d9a79
tree      3d0d9c61046ec24a6e05982ca476c50356e910d1df2aa2d379da0fe72074631d
size      8
flags     none
dependencies: scip-python is not installed
normalised
  (decorated_definition (decorator "@" (identifier ="staticmethod")) (function_definition "def" $self (parameters (identifier ="x")) ":" (block (return_statement "return" (identifier ="x")))))
Dependencies: python: scip-python is not installed.
```

`show` prints the definition's lineage on the line after its address: the first 12 hex
characters of its id, or `-` while the history has not been indexed. `show` and `defs`
never index history themselves, because that means walking every commit.

When what the language's indexer said about the commit is kept (after a `diff`, `index
--deps`, or `show --deps`, which runs it), `show` also prints the definition's `meaning`
(its text with each name written by what it refers to, its members and import
statements left out, a reference to a module writing none), what it `uses` (definitions,
then symbols from outside the repository), what it is `used by`, and how many of its
names (outside its import statements) the indexer did not resolve (`names     5, 1 not
resolved`). Otherwise the line
after `flags` says why not, as above: the indexer is not installed, or `dependencies: not
stored for this commit; run leyline show --deps, or leyline index --deps REV`. `show`
never runs the indexer unless `--deps` asks it to (`--indexer-budget SECONDS` as for
`diff`); with `--deps` it needs the dependency half, and when the half cannot be had it
fails as `diff` does (below), its advice ending `leave out --deps`. A definition the
half, once had, does not hold is an answer, not a failure: the line after `flags` is
`dependencies: the definition is not in the dependency half of its commit`. Its last line is the `Dependencies:` line `diff` ends with, for the
definition's language: which indexer said what is shown and how many names it did not
resolve, or why there is nothing. When the indexer was not shown some files of the commit
(below), the first line names them (`Not covered by the dependency half at HEAD:
tests/model_enums/tests.py. What their definitions use is not known, and uses of them
may be missing.`), and for a definition in one of them `uses` and `used by` begin
`incomplete: the file is not covered by the dependency half`, with what was found under
it.

`leyline index [REV...]` indexes the history reachable from the revisions (default
`HEAD`) and reports on stderr; a second run finds every commit done. With `--deps` it
also runs the dependency half (below) for each revision named, not its history, and
prints one `Dependencies:` line per revision and language, prefixed by the revision as
given (`HEAD: Dependencies: python by scip-python 0.6.8, isolated; 1,204 of 14,870
names not resolved.`); when the engine resolved names itself where the index was wrong,
`; 712 resolved by the engine where the index was wrong` comes before the full stop, and
after that, still before it, `; 2 files not covered` when the indexer was not shown some files, which a
line before the revision's lines names, as `show`'s first line does
([`docs/json.md`](docs/json.md)). After a
run of the indexer that failed or left a file out, stderr names the file beside the
dependency file that keeps the end of its error output (`errors-<tree id>.txt`). When
the half of a revision cannot be had, `index --deps` fails as `diff` does (below), at
the first revision and language that cannot, its advice ending `leave out --deps`; the
history it indexed stays. `--retry` (with `--deps`) forgets the failures remembered for
the trees of the revisions named and runs the indexer again. `leyline lineage
TARGET` (`--at REV`, `--all`) indexes the history of `REV` and then lists the events in
the life of one definition, oldest first: the author date in UTC, the commit, and what
happened. A guessed link, a rename with an edit for instance, ends with `(guess 0.82)`.
`references updated`, `members changed` (a class or file that only gained or lost
members: equal once those members are left out) and `moved with its container` events
are left out unless `--all` asks for them; one that rests on a guess is always shown.
For a repository where `void_invoice` was
created in `src/invoices/service.py`, edited, moved to `src/billing/commands.py` and
renamed in one commit, then had a local variable renamed (the fixture of the history
tests, whose clock puts every commit on the same day):

```console
$ leyline lineage cancel_invoice
indexed history: 4 commits (4 processed, 0 already done), 11 events
lineage cc4708d26927  src/billing/commands.py:cancel_invoice
2026-01-01  2a6c03b  created as src/invoices/service.py:void_invoice
2026-01-01  f229f50  body changed
2026-01-01  2f52a39  moved to src/billing/commands.py
2026-01-01  2f52a39  renamed void_invoice -> cancel_invoice
2026-01-01  a30de69  identifiers changed: total -> amount
```

`leyline diff A [B]` (`B` defaults to `HEAD`, `--all`) indexes the history reachable
from both revisions and says what differs between them, definition by definition.
Definitions that share a lineage are paired; what is left is matched between the two
trees, so a function deleted and later restored counts as unchanged. Each definition
lands in one section: added, removed, changed (its body, or only its identifiers),
reordered (a container whose members changed order), or moved or renamed with its
content identical. A changed or reordered definition that was somewhere else says where
(`, was ADDRESS`). A moved or renamed definition whose text differs only by renamed
names, its own rename included (a call to itself, or to anything else of that name, that
follows it), is marked `(references updated)`, since the syntax alone cannot show that a
name such as `x.run` still means the same thing. A definition that went with its class
or file and kept its own name is not listed as moved, the container is; a method renamed
in a file that moved is listed itself. Definitions that stayed where they were (or went
with their container) and whose only change is a reference to something renamed are
counted, and listed with `--all`; one whose pairing rests on a guess is always listed,
with its score. Files in which no definition is in any section are counted as
formatting, comments and docs. A guessed link is marked with its score, as in `lineage`.
A class or file that only gained or lost definitions (equal once those are left out) is
not listed as changed: the definitions themselves are; one whose other text changed too,
a statement moved across a definition for instance, is.

The diff also lists the definitions **changed through a dependency**: those whose own
text did not change (or changed only by renamed names) but which use, directly or
through others, a definition that changed or was added. Each is listed under the changed
definitions that caused it (`because a.py:f changed: 2 definitions, 1 of them direct`;
`--all` lists them), or counted under `no changed definition found` when what it used
was removed or a name in it now means something else; that line says how many of them
have a name the indexer resolved differently at the two ends. A rename or a module move
whose users follow it lists nothing here. A definition's members and its import
statements are left out of what is compared (a class that gains a method, or a module
whose import lines were rewritten, lists none of its users), and a reference to a module
carries nothing of the module: its own top-level code is reported for the module. To know what each name refers to, the diff runs the
language's indexer on each end's tree, found as said above (for Python, `scip-python`; its
helper `node` through `LEYLINE_NODE` or `PATH`), isolated in an exported copy of the source files (never the
project's own indexer configuration), and keeps what it said beside
the store, so a tree is indexed once. A line on stderr says when it runs; it may take
tens of seconds, at most `--indexer-budget SECONDS` (600 by default) for each run. When
the indexer names a file it cannot analyse, the engine leaves that file out and runs it
again, at most five times for a tree, a line on stderr saying so (`scip-python could not
analyse tests/model_enums/tests.py; running it again without that file…`); the file is
then **not covered**: the engine still reads its definitions, but what they use is not
known, and the JSON lists it under `files_not_covered`. So one tree may take up to six
runs of the budget each, and a `diff` may ask each revision up to twice more (below),
each ask as many runs again. A run that fails is remembered: the indexer is not run on
that tree again until `leyline index --deps --retry REV`, a larger `--indexer-budget`
after a run over its budget, a change to the ignore file that changes what is exported,
or a new version of the indexer. `--retry` does not try again the files already left out
of a stored result; only deleting the dependency file does. The other sections never
depend on it. The last lines say, for each language, which indexer was used and how many
names it did not resolve, or why there is no dependency half: no indexer for the
language, or `--no-deps`. A language with files at one end only runs the indexer on that
end alone.

A file not covered at one end and covered at the other would make every definition that
uses it differ between the two for no change in the code, so the diff runs the indexer
again on the end that covers it, without that file, a line on stderr saying so (`running
scip-python on 26d48e0634e6 again without tests/model_enums/tests.py, which is not
covered at 5.1…`); the JSON gives it the why `left out to match the other revision`.
Each end is asked again at most twice; when a file still differs then, or such a run
fails, the diff fails, naming the files not covered at either end (and the reason of the
run that failed), with the advice `Add them to .leyline/ignore, or pass --no-deps to
compare without it.`

The dependency half is needed for every language that has an indexer and a file at
either end. When it cannot be had (the indexer not installed, a variable that names
something that cannot be run, a helper not found, the indexer failed or ran past its
budget, a file over the file budget, or the dependency file damaged: it is a cache,
delete it), the diff fails at the first end that cannot, in the order asked: nothing on
stdout, exit status 1, and on stderr, after the lines that say what was done (the
history it indexed, any indexer it ran), two lines: what could not be had and why, then
what to do. For `leyline diff 0.27.0 0.28.1` with no indexer installed, they are:

```text
leyline: the dependency half cannot be had for python at 0.27.0: scip-python is not installed.
Run `leyline setup`, or pass --no-deps to compare without it.
```

The second line says what would supply the half: `Correct or unset
LEYLINE_SCIP_PYTHON` for a variable that names nothing usable, `Install node or set
LEYLINE_NODE` for a missing helper, `Raise --indexer-budget` for the budget, `Add them
to .leyline/ignore` for files the indexer could not analyse and that could not be left
out, ``Run `leyline index --deps --retry 0.27.0` to run it again`` for a failure
remembered from the last run on that tree; for any other reason it is only the way to go
without. What was done before the failure stays:
the indexed history, and the half of an end already kept. A repository with no file of
a language that has an indexer never fails for it.

`--no-deps` goes without the dependency half: the indexer is not run, and the output
begins with a line that says so. For a repository whose second commit adds a refunds
module, removes a function, edits three, swaps two, moves a file, renames a helper and
updates its caller, moves a function to a new file, and reformats a file (the fixture of
the history tests):

```console
$ leyline diff HEAD~1 --no-deps
indexed history: 2 commits (2 processed, 0 already done), 38 events
Without the dependency half (--no-deps): changes through a dependency are not looked for.
Added (5)
  src/billing/refunds.py
  src/billing/refunds.py:RefundPolicy
  src/billing/refunds.py:RefundPolicy.allows
  src/billing/refunds.py:refund_total
  src/billing/voids.py
Removed (1)
  src/billing/legacy.py:old_total
Changed (3)
  src/billing/commands.py:cancel_invoice       body changed
  src/billing/ports.py:InvoiceRepository.save  identifiers changed: row -> record
  src/billing/totals.py:net_total              body changed, was src/invoices/totals.py:total  (guess 0.88)
Reordered (1)
  src/billing/commands.py  members reordered
Moved or renamed, content identical (3)
  src/invoices/totals.py -> src/billing/totals.py  (guess 0.88)
  src/billing/util.py:fmt -> src/billing/util.py:format_amount
  src/invoices/service.py:void_invoice -> src/billing/voids.py:void_invoice
References updated only: 1
Formatting, comments and docs only: 1 file
Dependencies: python: --no-deps was given.
```

`leyline dupes [PATH]` (`--at REV`, `--level LEVEL`, `--data`) lists families of copies at a
revision: two or more definitions of the same kind, not modules, the largest at least 20
items long counting everything inside it. It indexes the history first, then parses the files
of the revision under the same ignore file and file budget; a file whose parse does not
give the definitions the store has, or that runs over the budget, stops it with the
file's path and no report. A family is at one of four levels, each line saying which:

- `identical`: the same code all the way down, members included;
- `same but for names`: identical once every identifier is numbered in order;
- `same but for names and values`: identical once literal values are blanked too (a
  definition that is mostly values, such as a table of constants, stops at names);
- `alike, P% or more`: definitions of at least 50 items whose runs of five blanked items
  are shared at a likeness of at least 0.8, every pair of the family at `P`% or more;
  `alike, 100%` when every pair shares all its runs. Definitions that are the same but
  for names and values are taken together, as one, when the largest of them is 50 items
  long, and a definition is never alike to one inside it.

A definition is in one family at most.

`--level` is the loosest level reported: `identical`, `names`, `values` or `alike`, the
default; it is applied before families are formed, so `--level identical` lists only
exact copies. In an alike family, the members that are also exact copies of one another
are listed together under their level, four spaces in; the others follow, two spaces in.

`dupes` leaves out the parts of data and prose languages (JSON, TOML and Markdown: those
whose `language.toml` says `data = true`) unless `--data` is given. They are left out
before families are formed, at every `--level`, and in `--json`; code languages are never
left out.

A family's line gives its copies, their lines (`7 lines`, or `32 to 35 lines` when they
differ) and its lines repeated. Two copied classes already say that the method in one is
a copy of the method in the other, so a family around others is trusted for one member
inside each of its members, and for nothing else: not for two members inside one class,
nor for members inside classes of different families. So the members of a family that
count are those inside no member of another family and, for each other family around some
of them, those inside the one member of it that holds the most of them (the first by
address on a tie). A family is listed when at least two of its members count, so an
identical class is one family, not one per method, while two methods that are copies
inside one class are listed even when the class has a copy; listed, it shows all its
members. Its lines repeated are the lines of the members that count less the longest of
them. Families come by lines repeated, largest first, then by first address. Test code, the files that a
language's `tests.toml` names (for Python, `tests/` and `test/` directories, `test_*.py`,
`*_test.py`, `tests.py`, `conftest.py`), is reported apart: a family whose every member is
test code is under `Tests`, any other under `Outside tests`. Both headings are always
printed, each with its families, definitions and lines repeated. `PATH` keeps the
families with a member under it, read as `defs` reads it, and the headings count what is
kept. For a repository with a function copied verbatim, one copied with its names
changed, one with a string changed, and a 30-statement function copied with three
statements added:

```console
$ leyline dupes
indexed history: 1 commits (1 processed, 0 already done), 16 events
Outside tests: 4 families, 8 definitions, 53 lines repeated
alike, 91% or more: 2 copies, 32 to 35 lines, 32 repeated
  importers/east.py:load_east
  importers/west.py:load_west
identical: 2 copies, 7 lines, 7 repeated
  src/east.py:merge_rows
  src/far.py:merge_rows
same but for names: 2 copies, 7 lines, 7 repeated
  src/north.py:parse_row
  src/south.py:read_row
same but for names and values: 2 copies, 7 lines, 7 repeated
  src/orders.py:describe
  src/sales.py:describe
Tests: 0 families, 0 definitions, 0 lines repeated
```

Three commands answer questions about dependencies, from the dependency half of a
revision (`--at REV`, default `HEAD`), which they need: the indexer runs when nothing is
stored, and a half that cannot be had fails the command.

- `leyline users TARGET [PATH]` lists the definitions that use `TARGET`; `PATH` keeps
  the files in it or under it, read as `defs` reads it.
- `leyline uses TARGET` lists the definitions `TARGET` uses.
- `leyline reach A B` says whether `A` reaches `B` through the definitions each uses,
  and by which chain.

In `uses` and `reach` a class stands for its members and a module for everything in it.
`users` also looks at the names an import alias gives the target, in every file.

A target is an address or a name, as for `show` (but not a hex prefix); a definition
written twice under one address, such as a property and its setter, is one target. An
answer says `complete` only when it is. Otherwise its last line says how many places
that might change it the engine could not settle, and `--remainder` lists them, 50
unless `--all` is given: a name the index says nothing about, one in a file the indexer
was not shown, and the like. For `reach` the last line counts the names not settled on
the way, and `--remainder` lists those that might name `B`. A file read with a syntax
error counts as a file not read. The places that write the target's name and resolved to
another definition of that name are counted on the same line. What a class's
constructor gets from a mention of the class alone is listed apart, under `implied:`.
The table of names these commands read is kept beside the dependency file, so a second
question on the same revision runs nothing; `--fresh` builds it again.

```console
$ leyline users src/billing/totals.py:net_total
src/billing/report.py:summary
src/billing/service.py:close_invoice
2 places not settled (--remainder lists them); 1 resolved to other definitions of that name
$ leyline users src/billing/totals.py:net_total --remainder
src/billing/report.py:summary
src/billing/service.py:close_invoice
tests/test_totals.py:test_rounding:12  net_total  unresolved
tests/test_totals.py:test_zero:20  net_total  unresolved
2 places not settled (--remainder lists them); 1 resolved to other definitions of that name
$ leyline reach src/billing/service.py:close_invoice src/billing/util.py:format_amount
yes
src/billing/service.py:close_invoice -> src/billing/totals.py:net_total -> src/billing/util.py:format_amount
complete
```

Four more answer questions about history, in the same shape, from what `diff`,
`lineage` and `defs` compute; they never need the dependency half. A target is resolved
as `lineage` resolves it.

- `leyline changed A B [PATH]` lists the definitions added, removed, changed, reordered
  or moved from `A` to `B`, each with what it is and how it changed; `PATH` keeps those
  whose file at either revision is in it or under it, and is written from the root.
- `leyline changes TARGET [--since REV]` lists the commits that changed `TARGET`, with
  the kinds of change of each; `--since` leaves out those already in `REV`'s history.
- `leyline origin TARGET` says where and as what `TARGET` was first created, and each
  rename and move since.
- `leyline copies TARGET` lists the definitions with the same code as `TARGET`, apart
  from formatting, comments, docstrings and their own names, however small.

A guess is shown with its score and does not make `changed` incomplete; a step of
`changes` or `origin` that rests on one does, and so does a shallow history. A file
left unread makes `changed` and `copies` incomplete (for `copies`, one of the target's
language).

```console
$ leyline changed HEAD~1 HEAD src/billing
indexed history: 3 commits (3 processed, 0 already done), 14 events
body_changed  src/billing/commands.py:cancel_invoice
moved  src/billing/util.py:format_amount (was src/billing/util.py:fmt)
complete
$ leyline origin cancel_invoice
indexed history: 3 commits (0 processed, 3 already done), 0 events
2026-01-01  0c1f9a2b3d4e  created at src/invoices/service.py:void_invoice
2026-01-03  7a8b9c0d1e2f  moved to src/billing/commands.py:cancel_invoice (was src/invoices/service.py:void_invoice)
2026-01-03  7a8b9c0d1e2f  renamed to src/billing/commands.py:cancel_invoice (was src/invoices/service.py:void_invoice)
complete
```

The working folder is asked about under the revision `WORKTREE`, as the commit it would
become if committed now; nothing is written to git or to the folder. `leyline changed`
with no revision is `leyline changed HEAD WORKTREE`: what has been edited and not yet
committed. A definition renamed, moved or edited there keeps its lineage, and `lineage`,
`changes` and `origin` end with that step, shown as `not committed`. A file that does not
parse is held as HEAD has it, or is not read when HEAD has no file there, and the answer
says so and is not complete. The files are read as their bytes are on disk, with no
line-ending conversion: on a checkout that converts line endings (as Git for Windows
does by default, with `core.autocrlf`), every converted file shows as changed in
formatting. `WORKTREE` is accepted by `--at` of `defs`, `show`, `lineage`,
`dupes`, `changes`, `origin` and `copies`, and as the second revision of `changed` and
`diff` (which, from another revision than HEAD, does not look for changes through a
dependency). `users`, `uses` and
`reach` take `--at WORKTREE` too: they answer from HEAD's dependency half, never running
the indexer on the folder, and list under `edited` the definitions edited since that the
answer cannot speak for. `leyline diff HEAD WORKTREE` lists what the folder's edits reach
by following HEAD's uses back from the definitions edited, without indexing the folder,
and its first line says so. It counts apart the definitions it cannot speak for, whose
names may be bound differently in the folder than at HEAD, and what is reached only
through them. Among them are every definition that writes the own name of a definition
the folder added, whatever that name was settled on at HEAD (so an added definition with
a common name makes a long list; a local name counts only in the added definition's
file), and the members of a class whose bases may have changed and of the classes that
use it. A name a file gets through another file's import line is not followed: when that
import line is edited, what uses the name in other files is in neither list.
`docs/json.md` says what each command does with it.

```console
$ leyline changed
indexed history: 1 commits (1 processed, 0 already done), 2 events
moved  src/billing/commands.py:void_invoice (was src/billing/commands.py:cancel_invoice)
complete
```

```console
$ leyline diff HEAD WORKTREE
indexed history: 1 commits (0 processed, 1 already done), 0 events
Changes through a dependency are followed along the uses of HEAD: the working folder is not indexed.
Changed (1)
  src/billing/totals.py:net_total  body changed
Changed through a dependency (3)
  because src/billing/totals.py:net_total changed: 2 definitions, 1 of them direct
  through a definition this answer cannot speak for: 1
Definitions this answer cannot speak for: 1
Moved or renamed, content identical (1)
  src/billing/commands.py:cancel_invoice -> src/billing/commands.py:void_invoice
References updated only: 0
Formatting, comments and docs only: 0 files
Dependencies: python: the working folder is not indexed: the uses of HEAD are followed.
```

`leyline city A B [PATH]` draws what `changed` lists as a map, and writes two files: a page,
`city.html`, that opens in a browser from the disk and needs no server and no network, and
the description it draws, `city.json`. They go in the directory `city` beside the store
file (in an ordinary repository, `.git/leyline/city/`), or in the directory `--out` names,
and each run replaces them. The map computes no change of its own: what it shows is what
`changed` lists. With `--json` the description is written on stdout and no file is written.
`--deps` also lights what uses what changed, as `diff` finds it, and may run the indexer.
By default the page carries the code of the definitions that changed, and shows it when
one is chosen. `--no-code` leaves the code out, for a repository whose code should not
travel with the page. `--code-limit BYTES` sets the most code the page may carry
(2,000,000 bytes by default); past it the command fails and writes nothing.
`docs/json.md` says what the description holds.

```console
$ leyline city HEAD~1 HEAD src/billing
wrote /home/me/billing/.git/leyline/city/city.html
wrote /home/me/billing/.git/leyline/city/city.json
```

`leyline city --watch [PATH]` keeps running instead. It prints an address on this machine,
`http://127.0.0.1:PORT/?t=TOKEN`, and the page opened there follows the working folder
against HEAD: after each save, commit or checkout it is given the description `leyline
city --json` would print then, and draws it in place, keeping what is chosen, and its zoom
once the reader has moved or zoomed the view (until then each answer is fitted to the
window). A line at its top says whether it is following the folder, working out a newer
answer, or could not make the last one, and so never shows an answer as current when it is
not (a command that is suspended, not ended, says nothing: `docs/json.md` has that case).
The command listens on the loopback address only, serves nothing without the token in
the address, and writes no page and no description. With `--deps` the answers come without
what the edits reach until the reach is in for HEAD's commit. `--port PORT` names the
port. The page that `leyline city` writes to a file shows and does what it did: it still
needs no server and no network. `docs/json.md` says under "Watching" what is watched, when
an answer is made, and what the server and the page say.

`leyline rename TARGET NEW` renames a definition and every reference to it that
`HEAD`'s index settled, or that the engine itself settled on it (a name brought by a
star import, which the index says nothing of). **It writes in the working folder**, the
one command that does; `--dry-run` says what it would do and writes nothing. A
function, a class, a constant or a method can be renamed, a method with what it
overrides and what overrides it. The edits are taken from `HEAD`'s dependency half, so
a file to be edited that differs from `HEAD` stops the command. So does a clash the
engine can name before any edit: the new name already the own name of another
definition beside the target, already bound at the top of its module, or imported by a
file to be edited. Before anything is written, the edited text is read back by the
engine and indexed again, and both must say what `HEAD` said, carried through the
edits; a check that fails writes nothing. Then each file that holds an edit is written,
all or none, keeping its mode, never through a symbolic link, and no temporary file is
left. It never touches the index of git (nothing is staged), commits, or any file that
holds no edit, so `git restore` of the files it wrote undoes it.

The checks see what the engine and the indexer read as code, and no more: a rename that
passes them can still break the code. A name used as text when the program runs (a
class's name compared with a string, a name looked up with `getattr`) is in no index;
a place the first list names still writes the old name; and a call on a value that may
be of several unrelated classes is edited as the indexer attributes it, so another
class's method of the old name keeps it. The lists name what the engine can see of
these: the lines that hold the old name as a word in text, the places not settled, and
each method of the old name outside the family in the files it reads. They do not name
every case (a name built while the program runs, a class of a library, a class defined
inside a function), so a rename that ends with every list empty can still break the
code. Read the lists, then run the tests.

What was not updated is listed: places that write the old name and were not settled,
mentions of it in strings, comments and other files, and files that were not read. The
command exits with 0 when the three lists are empty, with 3 when the files were written
and a list is not, and with 1, writing nothing, when it refused, a check failed or the
write did not happen; `--dry-run` exits as the run would. On a small tree:

```console
$ leyline rename net_total total_due
running scip-python on 0175c5ea2dcc…
checks: read back 0.002 s, indexed again 0.032 s
billing/report.py  1
billing/report.py:summary  1
billing/service.py:close_invoice  1
billing/totals.py:net_total  1
files:
  billing/report.py  2
  billing/service.py  1
  billing/totals.py  1
not settled: 1
  billing/service.py:5  net_total  billing/service.py:close_invoice  unresolved
mentions: 1
  docs/billing.md:3
files not read: 0
read as changed: 1
  billing/service.py:close_invoice
renamed billing/totals.py:net_total to total_due, 4 places in 3 files
$ echo $?
3
$ git status --short
 M billing/report.py
 M billing/service.py
 M billing/totals.py
$ leyline changed
indexed history: 1 commits (1 processed, 0 already done), 6 events
references_updated  billing/report.py (module)
references_updated  billing/report.py:summary
body_changed  billing/service.py:close_invoice
moved  billing/totals.py:total_due (was billing/totals.py:net_total)
complete
```

`billing/service.py` calls `invoice.net_total()` on a value the index could not settle:
that place is listed and left as it was, so its definition reads as changed.

A rename that is interrupted, by a signal or a crash, between its first move and its
last leaves some files renamed and, beside each of the rest, its temporary file, named
`<name>.leyline-rename-<pid>-<n>`; nothing is lost, since every file it touched was as
`HEAD` has it, and `git status` shows both. A file made read-only is replaced all the
same, as the move needs only the directory's permission; a file keeps its mode, but not
its owner, its group or its extended attributes. A save made by another program in the
instant between the last comparison with `HEAD`'s bytes and the move is overwritten.

`leyline doctor` says what leyline finds, and creates and changes nothing: the
repository's git directory, the store and the dependency file beside it (each
`absent`, `schema N`, or `not a Leyline store`), and for each language whether it has
an indexer, where it was found and which way (`by LEYLINE_SCIP_PYTHON`, `installed by
setup`, `on PATH`) and the version it gives, with `(setup installs V)` when that is not
the pinned version, or why it was not found; then, indented, whether `setup`'s copy is
installed and its folder, and each helper, found or not; and last, for every language,
where its grammar's library is and whether it is there: `there (PATH)`, `not on this
machine (fetched at first use)`, `not in FOLDER` when `LEYLINE_GRAMMARS` names a folder,
or `not known (WHY)` when where it would be cannot be told, as when no cache folder is
named (no `XDG_CACHE_HOME` or `HOME`; on Windows, no `LOCALAPPDATA`). `doctor` fetches
no grammar. In the library's name, `<key>` stands for 16 hex digits made from the
revision, the grammar format, the system and the processor:

```console
$ leyline doctor
repository: /home/me/shop/.git
store: schema 6 (/home/me/shop/.git/leyline/store.db)
dependency file: absent (/home/me/shop/.git/leyline/store.deps.db)
haskell: no indexer
  grammar: not on this machine (fetched at first use)
javascript: no indexer
  grammar: not on this machine (fetched at first use)
json: no indexer
  grammar: not on this machine (fetched at first use)
markdown: no indexer
  grammar: not on this machine (fetched at first use)
python: scip-python found at /home/me/.cache/leyline/indexers/python/scip-python-0.6.8/node_modules/.bin/scip-python (installed by setup), version 0.6.8
  setup's copy: installed in /home/me/.cache/leyline/indexers/python/scip-python-0.6.8
  node: found at /usr/bin/node
  grammar: there (/home/me/.cache/sorcerer/grammars/python-<key>.so)
rust: no indexer
  grammar: not on this machine (fetched at first use)
toml: no indexer
  grammar: not on this machine (fetched at first use)
tsx: no indexer
  grammar: not on this machine (fetched at first use)
typescript: no indexer
  grammar: not on this machine (fetched at first use)
```

All but `setup` take `--json`, documented in [`docs/json.md`](docs/json.md), and `-C DIR`
to find the repository from another directory (`setup` needs none). `--store PATH` and `--ignore-file PATH` are
relative to the current directory, not to `-C DIR`. `defs` and `show` first index the
commit and report it on stderr; `index`, `lineage`, `diff`, `dupes` and the four history
questions report the history they indexed. In human output and in messages, control characters in paths,
names and source text are shown escaped (`\n`, `\t`, `\u{1b}`), so a file name cannot
add a line or send an escape sequence to the terminal; JSON carries every string
exactly.

The store is a cache, safe to delete. It lives at `leyline/store.db` inside the git
common directory (`.git/leyline/store.db`, shared by linked worktrees); `--store PATH`
moves it. [`docs/store.md`](docs/store.md) says what it holds and what makes it rebuild.

### Known limits

Files over 1 MB (1,048,576 bytes) are skipped and counted. The history commands treat
such a file as absent: when a file grows past the limit its definitions read as deleted
(`lineage`) or removed (`diff`), and as created again if it shrinks back.

Renames are matched by name, not by language. In a commit that renames something in one
language, the same change of name in a file of another language reads as "references
updated".

`lineage`, `diff` and `dupes` do not show the `partial` flag of a definition some of
whose source failed to parse; `defs` and `show` do.

The pass that links renamed and edited definitions by similarity keeps the 64 best
candidates of each definition. Where more than 64 definitions on each side of a commit
all resemble one another (generated code, say), some of them are left as created and
deleted where a longer search would have guessed a link, some are linked with a lower
score than their likeness deserves, and a file that held them may itself read as deleted
and created. Every link made is still marked as a guess.

A merge can repeat a `reordered` event. When one side of a merge reordered a class's or
file's members and another side added a member to it, no parent has the merge's order
whole, so the merge records `reordered` again. The event is left out at a merge only
when the order differs from no parent's, or one parent has it whole.

Within the size limit, some
hostile inputs are slow, because time grows faster than linearly inside the parser
libraries (tree-sitter's query cursor, and the Haskell grammar's layout scanner):

- Python, deeply nested parentheses such as `x = ((((...`: 40,000 levels take 1.5 s and
  80,000 take 5.7 s, so 1 MB of them takes about a quarter of an hour.
- Haskell, a long chain of `do` blocks such as `f = do do do ... x`: 8,000 take 0.6 s and
  16,000 take 1.8 s, so 1 MB of them takes about a quarter of an hour.

Each file therefore has a time budget, 10 seconds unless `--file-budget SECONDS` says
otherwise (`0` is no limit). A file that takes longer fails the command, naming it:
`leyline: PATH took longer than 10 s to analyse; add it to .leyline/ignore, or raise
--file-budget`. A file is never skipped or half analysed for lack of time, so a run either
gives the same output as on any other machine or fails; files finished before the failure
stay in the store. The budget interrupts the parse and the tags query from tree-sitter's
progress callbacks. The query's callback comes after every thousand steps of its cursor,
and on the parentheses above one step can visit every sibling, so there the command
stops about half a second after the budget runs out (a release build, on 1 MB).

`.leyline/ignore` at the root of the working tree, or the file `--ignore-file PATH`
names, lists paths to leave out, in gitignore syntax; they are counted as `ignored`.
`.leyline/ignore` is read only when it is a regular file (a symbolic link there fails
the command; it is never followed), and no ignore file larger than 1 MB is read. An
ignored file is not shown to the indexer either, so the dependency half resolves nothing
through it; changing the ignore file runs the indexer again for the trees where it
changes what is exported, and only for those.

Memory grows with nesting as well: a 1 MB file of nested brackets, `x = [[[[...`, needed
about 1.2 GB before the extractor's per-node records were made smaller, and about 0.9 GB
since.

- [`docs/PLAN.md`](docs/PLAN.md): the plan, version 2 (2026-10-08). It is the starting
  point for discussion, not a settled spec. Open questions include whether Leyline is a
  standalone app or an add-on to VS Code, Neovim and other editors.

The code is under the Apache License 2.0: see [`LICENSE`](LICENSE), and [`NOTICE`](NOTICE) for the language queries it takes from other projects.
