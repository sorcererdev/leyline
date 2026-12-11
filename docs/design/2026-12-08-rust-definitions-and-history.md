# Rust, step one: definitions and history

Design, 8 December 2026. Status: **approved by the owner on 9 December 2026**, after a
builder check that day (see "After the builder check"). The choices under Decisions
were made by the owner on 8 December. It is built after the change to the name round
(`docs/design/2026-12-09-name-round-containers.md`). Built on 9 and 10 December: the plan
is `docs/plans/2026-12-09-rust-definitions-and-history.md` and the result, with what
the build amended here, is `docs/plans/2026-12-09-rust-definitions-and-history-outcome.md`
(see "After the build" at the end).

## Why

The engine reads Python and Haskell. It is written in Rust, and so are the tools and the
editor that are meant to stand on it, and the editor's first version is judged on Rust
repositories alone. Until the engine reads Rust it cannot be used on its own source or on
any of theirs.

## Goals

- `defs`, `lineage`, `diff`, `dupes`, `changed`, `changes`, `origin` and `copies` work on
  a Rust repository as they do on a Python one.
- The engine follows its own history, and how well it does is measured.
- No stored hash of a Python or Haskell definition changes.

## Not goals

- `users`, `uses` and `reach` on Rust. They need an indexer and are step two.
- Names that a macro or a derive generates.
- Seeing an inline `mod tests` as test code.
- Reading `Cargo.toml`: crate names, workspaces, features.

## What must not happen

- Two Rust definitions that can behave differently hash the same.
- The matcher, its parameters or `EVENTS_VERSION` changing to make Rust pass.
- A method of one trait's implementation taken for the same-named method of another's.

## How a language is added today

A language is a directory under `languages/` (`language.toml`, `tags.scm`,
`likeness.toml`, `tests.toml`), a grammar crate, and an entry in
`crates/leyline-lang/src/registry.rs`, the only source file that names a language.
Haskell has exactly this and no dependency half. Haskell's `instance` is already a
container that keeps its name in its hash, which is what a Rust `impl` needs.

## Approaches

| Question | Chosen | Set aside | Why |
|---|---|---|---|
| Order | Definitions and history first, the dependency half as a second step | Both halves together | The first half needs no new tool and is what live text and authorship records depend on; the second has open risks that need a spike |
| Address of a method | Through its `impl` block, a container named by its header | Directly under the type (`Foo.new`) | The header carries behaviour (bounds, the concrete type) and must be hashed; an `impl` is often in another file than its type; a move between blocks is a real edit |
| How it is judged | A labelled key from the engine's own history, at the bar the other languages met | Tests of the data files only | The matcher is frozen with thresholds tuned on two other languages; without a key, "follows Rust" rests on a sample |

## Decisions

### 1. Two steps

This document is step one. Step two gets its own design after a spike on the indexer.

### 2. An `impl` block is a container named by its header

- The name is the header without its generic parameter list: `impl Foo<T>`,
  `impl Display for Foo`. The whole header, parameters and bounds included, is in the
  block's hash, as an instance's is in Haskell.
- A method's address is `src/a.rs:impl Display for Foo.fmt`.
- Two blocks with one name in one file are `impl Foo` and `impl Foo#2`, as any two
  definitions with one name are today.
- The question commands already take a bare name and list the candidates, so `fmt` or
  `new` can still be typed.

### 3. Judged by a labelled key

- About thirty lineage facts drafted from this repository's own history (279 commits on
  8 December), each citing the commit that proves it: renames, moves between files, a
  function split in two, a method moved between `impl` blocks, a file renamed.
- The facts are drafted from `git log` and `git show` before the language's data files
  are written, and the owner reviews the list.
- The matcher is frozen, so no fact is used for tuning: all of them are held out.
- The bar is the one in the lineage design, section 11: at least 90 percent of the facts
  reported correctly, and no incorrect link reported without the guess label.
- If the bar is not met, the outcome reports each miss with its cause. The matcher is not
  changed without the owner's decision.

## The designer's calls

Each of these was put to the owner as a call to correct, and none was objected to.

- **Definitions:** functions, structs, enums, unions, traits, type aliases, consts,
  statics, `macro_rules!` macros and inline `mod` blocks. Traits, `impl` blocks and
  inline modules are containers. Enum variants and struct fields belong to their type.
- **Attributes** (`#[derive]`, `#[cfg]`, `#[test]`, ...) are attached to the item they
  sit on and are in its hash. In the grammar they are siblings of the item. The `attach`
  rule cannot do this (it joins a node to the definition it names, and an attribute names
  nothing), so this step adds a way to: see "After the builder check".
- **Doc comments** are dropped with other comments, as Python docstrings are.
- **A macro call at the top of a file** stays in the module's own content. A change
  inside it is a change to the module.
- **File modules:** `mod.rs`, `lib.rs` and `main.rs` name their directory's module.
- **Normalisation:** comments and layout only. A rule added later needs a new
  normalisation version and hashes everything again, so the strict start is the cheap
  direction.
- **Tests:** path patterns only (`tests/`, `benches/`).

## Constraints

- Nothing under `crates/leyline-history/src/matching/`, `params.rs` or `EVENTS_VERSION`
  changes. No file of `languages/python` or `languages/haskell` changes. The pinned
  hashes of both stay as they are.
- A new language is part of the lineage parameters' hash, so existing stores clear their
  stored history once and compute it again. The store is a cache; the outcome says so.
- The grammar is a crate from crates.io. The builder checks it works with the
  `tree-sitter` version in use before anything else.
- The check that no source file but the registry names a language has to cover the new
  name without tripping on ordinary uses of the word.
- The language gets its own `likeness.toml`. The other two are not touched.

## Known limits, to be stated in the outcome

- A derive or a macro gives a type methods that have no definition.
- A file with `#[cfg]` variants of one function has two definitions of one name.
- Inline test modules are not marked as tests, so `dupes` and anything that leaves tests
  out will count them as product code.

## Left to the builder

- The node kinds of the grammar that each definition, container, comment and identifier
  list names.
- How an `impl` header's name is taken from the tree.
- The rows of test data that guard each choice, in the manner of
  `crates/leyline-lang/tests/rules_python.rs`.
- The values of `likeness.toml`, from the same measurement the other two used.

## Step two, not designed here

A spike has to answer three things before a design: whether the indexer can run without
the project's dependencies being fetched, whether it can run without executing the
project's build scripts and procedural macros and what that costs in unsettled names, and
how a call through a trait is tied to the implementations it may reach. The indexer would
be a new tool and needs the owner's go-ahead before it is used.

## After the builder check, 9 December 2026

A fresh reader planned from this document against the repository and came back with five
questions. The document was drafted before the two engine limits were merged
(`docs/design/2026-12-08-two-engine-limits.md`); what that changes is here too.

### Calls made after the check

Each is the designer's, and the owner's to reverse.

1. **This step changes `sorcerer-leyline-lang`, not language data alone.** Attributes need a
   new key of language data: a node kind that joins the definition that follows it. The
   code is shared with the other two languages, so the guard is the constraint already
   stated: no pinned hash of Python or Haskell moves. Without it, two functions that
   differ only by `#[cfg(unix)]` and `#[cfg(windows)]` would hash the same, which is the
   first thing that must not happen.
2. **A formatter test is part of acceptance,** as the lineage design's property tests
   ask of every language: `rustfmt` run with another line width over the corpus, and the
   definitions whose hash moves pinned as an exact list. With comments and layout only
   normalised, the list will hold trailing commas and reordered `use` lines. If one
   cause makes most of it, the outcome says so and the owner decides whether it becomes
   a normalisation rule.
3. **The corpus is this repository at a pinned commit,** cloned from the checkout
   itself into `target/corpora/`, with no network. The facts file is committed. No fact
   is used for tuning, so the guard that keeps a held-out half unread is not needed; if
   the harness insists on a tuning file, the builder changes the harness, not the facts.
4. **The key is judged on the matcher as it is on `main` since 9 December,** with the
   round that links by name (`EVENTS_VERSION` 6; 7 since the name round asks about
   containers, which is what was measured). The outcome says which links in the
   key were made by that round.
5. **The new keys of language data, for Rust:** `name_prefixes` is empty, so only
   equal names are evidence; `top_level_only` is empty; `transparent` holds what a
   file's and a container's items sit under and nothing else.

### Decided by the owner on 9 December

1. **Methods of two containers that are both unlinked are linked by name only when the
   containers have the same name.** Chosen over never linking them and over leaving the
   matcher as it is. It is a change to the matcher for every language, with its own
   short design (`docs/design/2026-12-09-name-round-containers.md`), built and measured
   before this step; this step still changes nothing in the matcher. With it, the `fmt`
   of a deleted `impl Display for Foo` is not linked to the `fmt` of a new
   `impl Debug for Foo`. What can still happen, and is a known limit: a guess between
   same-named methods of two blocks that have the same name (two types called `Foo` in
   two files), or where one of the blocks is itself linked.
2. **Renaming a file does not update the files that import it, in this step.** A path
   such as `crate::a::X` is not a name the engine can rewrite, so a function that
   imports from a renamed file is reported as edited. Stated in the outcome as a known
   limit; done in step two, where the indexer resolves paths.

## After the build, 10 December 2026

The result is `docs/plans/2026-12-09-rust-definitions-and-history-outcome.md`. What the
build changed in this document:

- **The bar of decision 3 was missed by one fact:** 29 of 33 right and no link wrong.
  The four misses are a definition renamed and rewritten in one commit, under the
  matcher's threshold. The matcher was not changed.
- **Call 2, the formatter:** no `use` line is reordered in a corpus that is already
  formatted. The list holds trailing commas (about four in five) and braces put around
  a match arm or a closure body, and it covers 59 percent of the corpus's definitions.
  No rule was built for either.
- **Call 3, the corpus:** the facts are committed as a held-out file with no tuning
  file, and the harness was changed to allow that.
- **Call 5:** the key that joins an attribute to its definition is `join_next`.
- **The owner's decision 2** said a function that imports from a renamed file is
  reported as edited. Measured: the importing file is reported under "references
  updated"; a function that only calls the imported name is not reported; only a
  function whose own body writes the path is reported as body changed.
- **Rulings that stood,** each the owner's to reverse: an inline `mod` is a definition
  of kind `module`; an `impl`'s name depends on spacing inside its brackets; a string
  literal's text is kept as written, so a string is not a value in `dupes`' frame;
  whitespace between a macro call's tokens is layout; Rust ignores no directory, where
  the plan said it ignores `target`.
- **Known limits added** to the three listed above are in the outcome.
