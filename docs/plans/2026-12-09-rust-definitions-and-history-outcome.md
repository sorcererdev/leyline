# Rust, step one: outcome

What was built from `2026-12-09-rust-definitions-and-history.md`, and how it was
checked. Branch `rust-step-one`, 9 and 10 December 2026; the code measured is the tag
`frozen-rust-step-one`. The design is
`docs/design/2026-12-08-rust-definitions-and-history.md`.

**The bar was missed by one fact: 29 of 33 right, where 30 were asked for. No link was
wrong, marked as a guess or not.** The four misses are one kind of change, described
below. The matcher was not changed; whether it should be is the owner's decision.

## What is built

Rust is the third language the engine reads. `defs`, `find`, `dupes`, `diff`, `history`,
`origin`, `changed` and `changes` answer for a Rust repository. `users`, `uses` and
`reach` say the language has no indexer, as they do for Haskell; that is step two.

- **Language data** in `languages/rust/`, a grammar crate (`tree-sitter-rust` 0.24.2)
  and one registry entry. Kinds: function, struct, enum, union, trait, type, constant,
  static, macro, module, impl. Free functions, methods and a trait's method signatures
  are one kind, `function`.
- **An `impl` block is a container named by its header as written**, less `impl`, a
  leading `unsafe` and the block's own parameter list, with single spaces:
  `src/a.rs:impl fmt::Display for Foo.fmt`. A second block of one name is
  `impl Foo#2`.
- **One new key of language data, `join_next`**, and the code for it in the shared
  extractor: a node kind that joins the definition that follows it. Rust lists
  `attribute_item`, so an item begins at its first attribute and two functions that
  differ only by `#[cfg(unix)]` and `#[cfg(windows)]` have different hashes. The key is
  empty for Python and Haskell and the code does nothing when it is empty.
- **Normalisation is comments and layout only**, with one rule that keeps a string
  literal's text as written (see "Rulings that stood", R5).
- **A corpus and a key**: this repository's own history at commit `5b83f47` (288
  commits), cloned from the checkout with no network, and 33 labelled facts, all held
  out. A formatter test with `rustfmt` at line widths 50 and 140.

Nothing under `crates/montjoie-history/src/matching/`, `params.rs`, `languages/python`
or `languages/haskell` changed. No pinned hash of Python or Haskell moved.
`EVENTS_VERSION` is still 7.

**A new language makes every existing store compute its history again, once.** The
store's fingerprint covers each language's data, so adding a language changes it. A
store of httpx written before this change was opened with the frozen binary: all 1,499
commits were computed again (14.9 s) and the 15,685 events were the same.

## How it was checked

Four tasks, each built by a fresh builder and reviewed before the next began; then a
review of the whole branch on the most capable model, one fix wave of fourteen items,
and one re-review of that wave, which approved it. The whole suite passed on the fix
wave: 1,400 tests, none failed, 49 ignored.

The branch review found no critical fault. It confirmed that nothing frozen was
touched, that `join_next` does nothing when empty, and that an old store recomputes once
and answers the same. Its two important findings were fixed in the wave: Rust's data
ignored every directory named `target` (now nothing is ignored, see R12), and no user
document mentioned Rust.

### The key, on frozen code

| | Facts | Right | Missed | Wrong, marked a guess | Wrong, unmarked |
|---|---|---|---|---|---|
| All | 33 | 29 | 4 | 0 | 0 |
| Continues, edited | 17 | 13 | 4 | 0 | 0 |
| Continues, not edited | 1 | 1 | 0 | 0 | 0 |
| Created | 8 | 8 | 0 | 0 | 0 |
| Deleted | 6 | 6 | 0 | 0 | 0 |

29 of 33 is 88 percent. The first half of the bar (at least 90 percent, so 30) is
missed by one fact. The second half (no incorrect link without the guess label) is met:
there is no incorrect link at all.

**The four misses.** Each is a definition renamed and rewritten in one commit. The
engine reports the old one deleted and the new one created. The likeness is what the
matcher's similarity pass computes for the pair; it links at 0.55 or more.

| Commit | Pair | Likeness | What changed |
|---|---|---|---|
| `c92cd4a` | struct `NodeInfo` → `Record` (`extract.rs`) | 0.07 | renamed; every field's type changed; the lifetime parameter dropped. Only the three field names are shared. |
| `d0747c1` | `Store.defs_with_tree` → `Store.defs_like` (the trait's signature, `lib.rs`) | 0.29 | renamed; one parameter became four; another return type |
| `d0747c1` | `impl Store for SqliteStore.defs_with_tree` → `.defs_like` (`sqlite.rs`) | 0.16 | renamed; the body rewritten from one query to two |
| `2680a97` | `one_address_per_lineage` (`tests/lineage.rs`) → `one_address` (`tests/common/mod.rs`) | 0.31 | moved to another file, renamed, new parameters, panics replaced by a returned error |

The names differ, so the round that links by name does not apply. Two of the four
(0.29 and 0.31) are over the 0.25 at which the votes of a name's users may link a
pair; no vote linked them, and why was not looked into further. None of the four is
particular to Rust: a rename with a rewrite under the threshold is also what the pinned
misses of httpx and Olifant are.

No address in the key needed correcting. One field was added to it: the fact for
`lists.rs:without_ordinals` at `88b59f5` had no `edited` label, which the check on the
key's form refuses; it is now "yes" (the text changed from `fn` to `pub fn`, and the
engine reports the body changed). No claim of any fact changed. The four misses are
pinned in the corpus test, so a fact that starts passing or failing is named.

**Which pass made the right answers.** The corpus was indexed twice more with builds
made only for measuring, one with the round by name switched off and one with the votes
switched off.

- The round by name makes two links in the whole history, one of them a fact of the
  key: `impl Why.of` → `impl Kind<'_>.of` (`055ce3b`, 0.41). The other,
  `tests/history.rs:Out` → `tests/common/mod.rs:Out` (`70c4a7b`, 0.35), is not in the
  key and was not judged.
- The votes make four links, one of them a fact of the key:
  `runner.rs:locate` → `by_variable` (`0add160`, 0.38). The other three were not judged.
- The other 27 right answers do not depend on either.

### The formatter, on the corpus

`rustfmt` at widths 50 and 140 over the 141 Rust files under `crates/`, which hold
4,424 definitions. No name and no kind changes. The shape changes for 2,617
definitions (59 percent) at one width or both: 2,462 at width 50 and 764 at width 140.
The list is committed as `montjoie-formatter-differences.txt` (3,226 lines).

Counted token by token, between each file and its reformatted text:

| Cause | Width 50 | Width 140 |
|---|---|---|
| A trailing comma added or removed where a list is wrapped or joined | 5,149 | 976 |
| A block put around, or taken from, a match arm or a closure body | 2,324 | 270 |
| The same, with a semicolon added inside the new block | 31 | 0 |
| Not sorted by the counting script (commas and braces in one run) | 6 | 2 |

So about four differences in five are trailing commas and the rest are braces. No
`use` line was reordered, which the design expected: the corpus is already formatted.
The design leaves it to the owner whether a cause this large becomes a normalisation
rule; see "For the owner".

### Time, and the other languages

- The engine's own history, 288 commits, indexed from nothing in 6.6 s: 7,740 events.
  The pinned commit holds 4,424 Rust definitions under `crates/`, none partial.
- The ignored corpus tests of all three corpora pass. httpx: 36 of 40 held-out facts,
  as before. Olifant: 36 of 39, as before. Their formatter lists did not change.

## What the build changed in the plan

- **The registry loads the language's `likeness.toml`.** The plan's file list for the
  third task forgot the line (R7).
- **The key is committed as `montjoie-lineage-facts-heldout.toml`**, with a line in
  `heldout.sha256`, and the harness lets a corpus have no tuning file when its count of
  tuning facts is 0 (R8). For such a corpus two rules about a key's form print a note
  and do not fail: twelve facts sit on commits whose id starts with 0 to 7, and one
  commit carries three facts (R10).
- **Rust ignores nothing**, where the plan said it ignores `target` (R12).
- **A new variable for the tests**, `MONTJOIE_FACTS_CORPUS`, runs the facts of one
  corpus (R11).
- The plan's seven rulings stood.

## Rulings that stood

Each was made during the build and is the owner's to reverse.

- **R1. An inline `mod` is a definition of kind `module`.** `changed` marks it
  "(module)", and `dupes` leaves it out as a unit while still comparing its members.
- **R2. `impl !Sync for Foo` is named `impl ! Sync for Foo`.** An unstable feature.
- **R3. An `impl`'s name depends on how its header is written inside brackets.**
  `impl Foo<A,B>` and `impl Foo<A, B>` are two names with one shape, and a header that
  `rustfmt` rewraps inside its brackets gains a trailing comma and so another name.
  Pinned as a known limit, not fixed: the fix is a rule about commas and brackets in
  the shared extractor.
- **R5. A string literal's text is kept as written.** Without the rule `"a"`, `b"a"`
  and `c"a"` are one tree in the grammar and hash the same.
- **R6. With that rule a string is not a value in the frame**, so `dupes` never groups
  two Rust functions as "the same but for values" when they differ in a string, and
  likeness between them is lower than for the same pair in Python.
- **R12. Rust ignores no directory.** The engine reads committed files only, a build
  directory is not committed, and `target` is a plausible name for a source directory.
- **R13. Whitespace between the tokens of a macro call is layout**: `vec![1,2]` is
  `vec![1, 2]`. Only a procedural macro that reads spans could tell them apart.
- **R15 to R17, after the freeze:** the `edited` label added to one fact; the four
  misses pinned with the bar stated as one short; the formatter list committed whole.

The rulings about process (which task set which key, what one fix round took, what was
the controller's to write) are in the list given with this outcome and change nothing
a user sees.

## Known limits

From the design:

- A derive or a macro gives a type methods that have no definition.
- A file with `#[cfg]` variants of one function has two definitions of one name; they
  hash differently.
- Inline test modules are not marked as tests, so `dupes` and anything that leaves
  tests out counts them as product code.
- A guess by name is still possible between same-named methods of two blocks of one
  name, or where one of the blocks is itself linked.

Found in the build:

- **What renaming a file does to its importers** is narrower than the design said. The
  importing file is reported under "references updated". A function that only calls
  the imported name is not reported. A function whose own body writes the path
  (`crate::a::helper`) is reported as body changed. Pinned by a test.
- **Formatting moves hashes** for the two causes counted above, and an `impl`'s name
  for the cause in R3.
- **A visibility change is a body change**: `fn` to `pub fn` is reported as
  "body changed".
- **When an `impl Foo` block is added above an existing `impl Foo`**, the existing one
  becomes `impl Foo#2`, and the two blocks' histories swap. Their methods are followed
  rightly.
- **A method's hash is its own text**, so one method under two `impl` headers that
  differ only in bounds has one hash.
- **Names inside format strings are not renamed** with the names they mention.
- **`Self` is numbered as a name** like any other identifier.
- Read, not run: a `.` inside a const-generic argument in an `impl`'s name would be
  taken for the separator between a container and its member.

Left by the reviews and not done: three cases of attributes with no test of their own
(a container's hash moving when a member's attribute changes, an attribute added where
there was none, two attributes with a block comment between); two test rows about doc
comments on items that prove less than they say; no test through the commands of a
Rust rename with an edit; the `rustfmt` call written in two test files.

## For the owner

1. **The bar.** 29 of 33, with nothing wrong. The step can be accepted with the miss
   recorded, or held. The matcher is unchanged either way.
2. **Formatting noise.** 59 percent of the corpus's definitions change hash under
   another line width, from trailing commas and from braces around a match arm or a
   closure body. A rule that drops a trailing comma, and one that unwraps a block of
   one expression, would be the first rules of Rust's normalisation that change what
   is hashed. Neither is built.
3. **R6**, strings as values in `dupes`; **R13**, spacing inside macro calls; **R3**,
   `impl` names and spacing.
