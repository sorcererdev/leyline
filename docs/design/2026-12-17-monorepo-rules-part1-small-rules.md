# Meeting the monorepo's rules, part 1: the small rules

Status: approved by the owner, 17 December 2026. The plan is
`docs/plans/2026-12-17-monorepo-rules-part1-small-rules.md`.

## Why

The engine moves into the monorepo (`sorcererdev/sorcerer`), whose owner has agreed to
take it. The owner of Leyline decided on 17 December 2026 that the engine meets the
monorepo's rules first, in its own repository, and moves after. That work is five parts,
taken in this order: the small rules; three operating systems; layers; languages from
the monorepo's core; the books and the move. This is the first.

It is first because it is quick, changes no behaviour, and shows whether a part of this
kind can be proven by the tests the engine already has.

## What is measured today

Measured again on 17 December 2026, after reading code in the city was merged.

- **46 functions are longer than 100 lines:** 26 in code, 20 in tests. The longest are
  `descendant` (235 lines, the lineage of a commit), `link_by_class` (194, matching),
  the dependency graph's `build` (190), the page-script test's `check` (185) and
  `rename`'s `run` (183).
- **Six `mod.rs` files hold code:** `matching/mod.rs` and `lineage/mod.rs` in the
  history crate, and `tests/common/mod.rs` in four crates.
- **No licence.** The repository is public and says nothing of its terms.
- **No commit before 17 December 2026 is signed off:** 408 commits. Those made since
  are.

## Goals

1. No function is longer than 100 lines, and the gate refuses one that is.
2. A `mod.rs` holds only `mod` and `use` lines, and the gate refuses one that holds
   more.
3. The repository is under Apache-2.0, with the monorepo's notice.
4. Every commit from this part on carries the owner's sign-off.

## Not in this part

Layers, operating-system code, grammars and language data, the books, what a crate
needs to be published (its description, its version), and the monorepo's ten rules of
how code reads, except where a split made here is exactly what those rules describe.
The 408 earlier commits are left as they are; what becomes of them is decided in the
last part.

## What would make this a failure

- An answer of the engine that differs by one byte.
- A test that asserts less than it did.
- A rule met in the letter only: a long function kept whole under an exception because
  splitting it was work.
- The engine made slower by the splits and nobody having looked.

## Approaches

1. **All of it now, and enforced (chosen).** The lint is turned on at 100 lines for
   the whole workspace, as the monorepo has it; every function over the line is split;
   the gate holds the line from then on.
2. **Leave the long functions for the layers part,** since that part moves every file
   anyway. Not chosen: a long function split into named steps is what the layers part
   needs as its input, because it is the steps that go to different layers. And with
   the lint off, new long functions arrive in the meantime.
3. **Mark all 46 as exceptions.** Not chosen: the monorepo says the limit is a
   tripwire, and an exception needs a reason of its own.

## The design

**Function length.** The workspace's lints gain `too_many_lines`, a `clippy.toml` sets
the threshold to 100, and every crate takes the workspace's lints: the same three
settings the monorepo has. A long function is split the way the monorepo asks code to
read: the function keeps the list of its steps, each step becomes a private function
below it, named for what the step does. An exception (`#[expect]` with its reason) is
allowed only where the body is one table of data and nothing else; each one is listed
in the outcome with its reason.

**`mod.rs`.** The code of the six files moves into files named for what they hold. The
`mod.rs` keeps the `mod` lines and the `pub use` lines, so every path a caller writes
today still resolves and no caller changes. A script, `scripts/check-mod-rs.sh`, holds
the monorepo's rule and joins the gates and CI.

**Licence.** `LICENSE` is the Apache-2.0 text. `NOTICE` reads "Leyline" and "Copyright
2026 The sorcerer authors", then the grammars and queries the engine ships, from each
language's `SOURCES` file. The workspace's package table gains
`license = "Apache-2.0"` and every crate takes it. The README says so in one line.
Decided by the owner on 17 December 2026.

**Sign-off.** Every commit made from the first commit of this part carries the owner's
`Signed-off-by` line, beside the co-author line it already has. Decided by the owner
on 17 December 2026. No check for it is added here; the monorepo has its own.

## How it is proven

1. The four gates pass, with the two new checks among them, and the suite's counts are
   those of today (1,946 passed, 0 failed, 62 ignored) or differ only by tests split in
   two, each named in the outcome.
2. Every step of CI's corpus job passes when run locally: the facts on the three
   corpora, the invariants on the real histories, the dependency half with the real
   indexer, the folder's reach, the city. These compare the engine's answers on real
   history with what is recorded, so they are the proof that no answer moved.
3. Speed, before and after, from the reports the suite already prints: indexing the
   history of httpx and of Django, and the dependency half on httpx. A report more than
   one tenth slower goes back to the builder with the function that changed.
4. The monorepo's own lint settings, copied as they are, pass on Leyline.

## Left to the builder

- Where each long function is cut and what each step is called.
- The names of the files that take the code of each `mod.rs`.
- The order of the crates.
