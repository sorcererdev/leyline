# Montjoie

A code navigator for the editor. The codebase is read into a graph of symbols and edges,
drawn as a zoomable 2.5D city, and kept live as you type. Zoomed all the way out you see
the stack; zoomed all the way in you are in the editor. The same graph feeds a continuous
AI reviewer, team plans drawn as ghost buildings, and conventions the city can check.

The name follows [Durandal](https://github.com/sorcererdev/durandal-vscode) (Roland's
sword) and [Olifant](https://github.com/sorcererdev/olifant) (his horn): a *montjoie* is
the cairn of stones that marks the road and tells a traveller where they are. The horn
calls, the sword acts, the cairn shows the way.

## Status

The syntactic layer is built: `montjoie` reads a commit's tree, finds every definition in
each source file, and gives each one an identity based on its content. Two commands exist
so far; the plan below is the longer road.

Build:

```sh
cargo build --release    # the binary is target/release/montjoie
```

List the definitions at a revision (`--at`, default `HEAD`), optionally only those in a
file or under a directory. The path is read like git reads one: relative to the directory
you run from (or `-C DIR`), so `montjoie defs .` in `src/` lists `src/`. A path that
matches no indexed file prints no rows (with `--json`, an empty `definitions` list) and
says so on stderr.

For a repository whose `src/shop.py` holds a module constant, two top-level functions
named `top`, and a class with a static method and a nested class (the fixture of the CLI
tests), the first run indexes the commit:

```console
$ montjoie defs src/shop.py
indexed 1 files (1 parsed, 0 cached); skipped 0 large, 0 with non-UTF-8 paths, 0 symlinks, 0 submodules
src/shop.py                 module    97ac37aee339
src/shop.py:LIMIT           constant  9dd08388c23e
src/shop.py:top             function  ef674d8f0473
src/shop.py:Shop            class     78e8b3ea20cd
src/shop.py:Shop.open       function  f565509caeba
src/shop.py:Shop.Till       class     3272a093bd33
src/shop.py:Shop.Till.ring  function  a1874e87b38e
src/shop.py:top#2           function  3bdb01dd1ece
```

The first line is the stderr summary; each line after it is a definition's address, its
kind and the first 12 hex characters of its shape. The second `top` is `top#2`. A
function inside a function, or one defined under an `if`, is part of the definition
around it, so the fixture's `inner` and `windows_only` have no line of their own.

Show one definition by address, by name (`show top` lists both `top` and `top#2`), or by
a hex prefix (six or more characters) of its shape or skeleton; anything but exactly one
match exits with code 2 and lists the candidates:

```console
$ montjoie show src/shop.py:Shop.open
indexed 1 files (0 parsed, 1 cached); skipped 0 large, 0 with non-UTF-8 paths, 0 symlinks, 0 submodules
address   src/shop.py:Shop.open
kind      function
language  python
lines     13-15
shape     f565509caeba479b7567569b18cd23c0481fa2db36414e3f50d87b015f506a50
skeleton  43433ec9b76c68627947add28842d50b9b41a19ff6df3adfe02680a19c9d9a79
flags     none
normalised
  (decorated_definition (decorator "@" (identifier ="staticmethod")) (function_definition "def" $self (parameters (identifier ="x")) ":" (block (return_statement "return" (identifier ="x")))))
```

Both take `--json`, documented in [`docs/json.md`](docs/json.md), and `-C DIR` to find the
repository from another directory. Each run first indexes the commit and reports it on
stderr. In human output and in messages, control characters in paths, names and source
text are shown escaped (`\n`, `\t`, `\u{1b}`), so a file name cannot add a line or send
an escape sequence to the terminal; JSON carries every string exactly.

The store is a cache, safe to delete. It lives at `montjoie/store.db` inside the git
common directory (`.git/montjoie/store.db`, shared by linked worktrees); `--store PATH`
moves it.

### Known limits

Files over 1 MB (1,048,576 bytes) are skipped and counted. Within that limit, some
hostile inputs are slow, because time grows faster than linearly inside the parser
libraries (tree-sitter's query cursor, and the Haskell grammar's layout scanner):

- Python, deeply nested parentheses such as `x = ((((...`: 40,000 levels take 1.5 s and
  80,000 take 5.7 s, so 1 MB of them takes about a quarter of an hour.
- Haskell, a long chain of `do` blocks such as `f = do do do ... x`: 8,000 take 0.6 s and
  16,000 take 1.8 s, so 1 MB of them takes about a quarter of an hour.

Each file therefore has a time budget, 10 seconds unless `--file-budget SECONDS` says
otherwise (`0` is no limit). A file that takes longer fails the command, naming it:
`montjoie: PATH took longer than 10 s to analyse; add it to .montjoie/ignore, or raise
--file-budget`. A file is never skipped or half analysed for lack of time, so a run either
gives the same output as on any other machine or fails; files finished before the failure
stay in the store. The budget interrupts the parse and the tags query from tree-sitter's
progress callbacks. The query's callback comes after every thousand steps of its cursor,
and on the parentheses above one step can visit every sibling, so there the command
stops about half a second after the budget runs out (a release build, on 1 MB).

`.montjoie/ignore` at the root of the working tree, or the file `--ignore-file PATH`
names, lists paths to leave out, in gitignore syntax; they are counted as `ignored`.

Memory grows with nesting as well: a 1 MB file of nested brackets, `x = [[[[...`, needed
about 1.2 GB before the extractor's per-node records were made smaller, and about 0.9 GB
since.

- [`docs/PLAN.md`](docs/PLAN.md): the plan, version 2 (2026-10-08). It is the starting
  point for discussion, not a settled spec. Open questions include whether Montjoie is a
  standalone app or an add-on to VS Code, Neovim and other editors.
