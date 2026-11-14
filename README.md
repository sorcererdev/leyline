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

List the definitions at a revision (`--at`, default `HEAD`), optionally under a path:

```console
$ montjoie defs src/shop.py
src/shop.py             module    3f9a1c0b27de
src/shop.py:Shop        class     8c41d70e55a9
src/shop.py:Shop.open   function  b02e6f1d9c34
```

Show one definition by address, by name, or by a hex prefix (six or more characters) of
its shape or skeleton:

```console
$ montjoie show src/shop.py:Shop.open
address   src/shop.py:Shop.open
kind      function
language  python
lines     13-15
shape     b02e6f1d9c34...
skeleton  5d7a0e92c1f8...
flags     none
normalised
  ...
```

Both take `--json`, documented in [`docs/json.md`](docs/json.md), and `-C DIR` to find the
repository from another directory. Each run first indexes the commit and reports it on
stderr.

The store is a cache, safe to delete. It lives at `montjoie/store.db` inside the git
common directory (`.git/montjoie/store.db`, shared by linked worktrees); `--store PATH`
moves it.

- [`docs/PLAN.md`](docs/PLAN.md): the plan, version 2 (2026-10-08). It is the starting
  point for discussion, not a settled spec. Open questions include whether Montjoie is a
  standalone app or an add-on to VS Code, Neovim and other editors.
