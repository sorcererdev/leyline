# The engine is renamed Leyline

Design, 10 December 2026. Status: **approved by the owner on 10 December 2026**. Short,
because the change is mechanical; what needed deciding is where the old name stays. The
plan is `docs/plans/2026-12-10-rename-to-leyline.md`; the result, with what the build
added to the list of what keeps the old name, is
`docs/plans/2026-12-10-rename-to-leyline-outcome.md`.

## Why

The owner decided on 10 December that the engine is called Leyline, everywhere, and
that the rename follows Rust, step one (merged that day). The company's tools take
names from one theme; Leyline is the layer the others draw on.

## Goal

After the change nothing a user types, reads or sets says Montjoie: the command, its
messages, the folders it reads and writes, its environment variables, the crates, the
documents.

## Not goals

- No behaviour changes. No answer of any command changes but for the name in it.
- The move into the shared repository of tools is its own later step, and so is what
  the crates are called when they are published.
- The folder on disk is not renamed here (see call 6).

## What must not happen

- A pinned hash moving.
- A fact of a key, or a line of an expected file, being rewritten by the rename.
- A fallback that quietly reads the old folder or an old variable.

## Approaches

1. **Rename everything a user or a builder sees; leave what is data.** Chosen.
2. Rename the visible surface only (command, messages, documents) and keep the crate
   names. Half the code would still carry the old name, and the move would have to do
   the rest.
3. Rename everything, hash tags and corpus data included. Every pinned hash and every
   key would change in the same commit as 5,000 other lines, with nothing to prove the
   engine still answers the same.

## What is renamed

| What | From | To |
|---|---|---|
| The command and the name in every message | `montjoie` | `leyline` |
| The seven crates | `montjoie-lang`, `-store`, `-history`, `-deps`, `-dupes`, `-testkit`, `montjoie-cli` | `sorcerer-leyline-lang` … `-testkit`, `sorcerer-leyline` |
| Their folders | `crates/montjoie-*` | `crates/leyline-*` |
| The folder in a working tree (the ignore file) | `.montjoie/` | `.leyline/` |
| The store in the git directory | `montjoie/store.db` | `leyline/store.db` |
| The cache folder `setup` installs into | `…/montjoie` | `…/leyline` |
| The 29 environment variables | `MONTJOIE_…` | `LEYLINE_…` |
| Documents, scripts, CI, the spikes, comments | Montjoie | Leyline |

About 5,000 lines in 207 of the 460 files.

## The designer's calls

Each is the owner's to reverse.

1. **The eight hash tags keep the old name** (`b"montjoie\0shingle\0"` and the like, in
   `leyline-lang`, `-history` and `-deps`). They are bytes mixed into hashes, not text
   anyone reads. Changing them moves every pinned hash for no gain. Each gets a comment
   saying why it says what it says.
2. **The corpus of the engine's own history keeps its name and its paths.** It is this
   repository at commit `5b83f47`, when the crates were `crates/montjoie-*`. Its key,
   its list of formatter differences and its line in `heldout.sha256` are not touched,
   and the corpus is still called `montjoie` in the test harness.
3. **The three hashed sample files that mention the name are not touched**
   (`tests/corpus/python/collections.py`, `tests/corpus/rust/defs.rs` and `exact.rs`).
4. **No fallback.** An existing `.montjoie/ignore` has to be moved by hand, and an old
   store is not found, so history is computed again once. Language data changes too (a
   variable's name in Python's), so the dependency half is computed again as well.
5. **The crates are `sorcerer-leyline-*`; the command is `leyline`.** The owner's
   choice on 10 December ("sorcerer-leyline crates and leyline command"), made in
   another conversation and relayed. On crates.io `leyline` and `leyline-cli` belong to
   another project, and the shared repository names its own crates `sorcerer-…`. So:
   `sorcerer-leyline-lang`, `-store`, `-history`, `-deps`, `-dupes`, `-testkit`, and
   the command's crate `sorcerer-leyline` (today `montjoie-cli`). In code the paths are
   `sorcerer_leyline_lang::` and so on. The folders are `crates/leyline-lang` and so
   on: the designer's call, to keep paths short; the shared repository may place them
   otherwise at the move. Nothing is published and no name is reserved on crates.io: a
   reservation is a permanent published crate and is the owner's to make.
6. **The hosted repository is already renamed** (`sorcererdev/leyline`, on the owner's
   instruction, 10 December). The old address still answers by redirect, and no file
   in the repository writes it. This change points the checkout's `origin` at the new
   address. The folder on disk keeps its name until the move.
7. **Dated documents are renamed too**, designs, plans and outcomes included, so that
   the paths and commands in them still match the code. Commit ids do not change.

## How it is checked

- The whole suite, the language-neutral check, the linter.
- No pinned hash differs; `corpus-expected/` differs by nothing but the lines that name
  a renamed variable or command.
- On frozen code: the three corpora indexed from nothing give the same events as
  before the rename, event for event, and the ignored corpus tests pass.
- A search for the old name finds only: the eight tags, the corpus of call 2, the
  three files of call 3, and a line in the readme saying what the engine used to be
  called.

## Left to the builder

The order of the edits and how the lock file is regenerated.
