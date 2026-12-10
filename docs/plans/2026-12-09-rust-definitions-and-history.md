# Rust, Step One: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The engine reads Rust: `defs`, `lineage`, `diff`, `dupes`, `changed`, `changes`, `origin` and `copies` work on a Rust repository as on a Python one, and how well it follows its own history is measured against a labelled key.

**Architecture:** A third language directory (`languages/rust/`), a grammar crate and a registry entry, as Haskell has. One addition to the shared extractor: a node kind that joins the definition that follows it, which is how an attribute gets into its item's hash. Nothing in the matcher changes.

**Tech Stack:** Rust, the existing crates, and `tree-sitter-rust` from crates.io (0.24.2 on 9 December 2026). `rustfmt`, already part of the toolchain, in one test.

**Spec:** `docs/design/2026-12-08-rust-definitions-and-history.md` ("the design"), approved 9 December 2026, with its section "After the builder check". Built after `docs/plans/2026-12-09-name-round-containers.md` is merged.

## Global Constraints

- Nothing under `crates/montjoie-history/src/matching/`, nothing in `params.rs`, and no file of `languages/python` or `languages/haskell` changes. `EVENTS_VERSION` stays as it is.
- No hash of a Python or Haskell definition moves: `crates/montjoie-lang/tests/pinned_hashes.rs`, the snapshot tests and every other pin of those two languages pass unchanged. A pin of theirs that moves stops the task.
- No language's name in any file under `crates/*/src` except `crates/montjoie-lang/src/registry.rs`. `scripts/check-language-neutral.sh` is extended to the new name (Task 1) and must pass. Tests may name languages.
- Two Rust definitions that can behave differently never hash the same. Every normalisation choice is guarded by a DIFFERENT row (Task 3).
- No test and no builder runs an indexer, `npm`, `npx` or any installer, or fetches anything but the one grammar crate through `cargo`.
- `users`, `uses` and `reach` on Rust answer as they do for a language with no indexer today (`no indexer for this language`). Nothing more is built for them.
- Each task ends with `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean, `scripts/check-language-neutral.sh` passing and `cargo test --workspace --no-fail-fast` passing, its whole output written to a file. The ignored corpus tests are the controller's.
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **An attribute that changes behaviour** (`#[cfg(unix)]` against `#[cfg(windows)]` on the same function; `#[derive(Debug)]` added to a struct): the item's hash moves and the module's does not. Tests in Task 2.
2. **Two `impl` blocks that differ only in bounds or in the trait** (`impl<T: Clone> Foo<T>` against `impl<T> Foo<T>`; `impl Display for Foo` against `impl Debug for Foo`): different hashes, and for the second pair different names. Tests in Tasks 1 and 3.
3. **Two definitions of one name in one file** (`#[cfg]` variants of a function; two `impl Foo` blocks): `f` and `f#2`, `impl Foo` and `impl Foo#2`, in source order, each with its own attributes. Tests in Tasks 1 and 2.
4. **An attribute with nothing to join** (before a macro call, at the end of a file, an inner `#![...]`): it stays in the module's own content, and a change to it is a change to the module. Test in Task 2.
5. **A file the grammar cannot fully parse, and a file with no definitions:** handled as the other languages handle them (the file is still a module; nothing panics). Test in Task 1.

---

### Before Task 1: the key (the controller's, done before any language data is written)

The key was drafted on 9 December from `git log` and `git show` alone: 33 facts (19 continues, 8 created, 6 deleted) from the history up to `5b83f47`, in `target/rust-key/montjoie-lineage-facts-draft.toml`. The owner reviewed the list and approved it as drafted on 9 December 2026.

### Task 1: The language, its definitions and their addresses

**Files:**
- Create: `languages/rust/language.toml`, `languages/rust/tags.scm`, `languages/rust/tests.toml`, `languages/rust/SOURCES`
- Modify: `crates/montjoie-lang/Cargo.toml`, `crates/montjoie-lang/src/registry.rs`, `scripts/check-language-neutral.sh`
- Test: `crates/montjoie-lang/tests/extract_rust.rs` (new), `crates/montjoie-lang/tests/registry.rs`, and any test that assumed two languages

**Interfaces:**
- Produces: the registered language `rust` (`montjoie_lang::by_name("rust")`), files `**/*.rs`, ignoring `target`. Definition kinds: `function` (free functions, methods, and a trait's method signatures), `struct`, `enum`, `union`, `trait`, `type`, `constant`, `static`, `macro`, `module` (an inline `mod`), `impl`. Containers: `trait`, `impl`, `module`.

- [ ] **Step 1: Check the grammar first.** Add `tree-sitter-rust` and confirm it loads with the `tree-sitter` in use and parses a small file with no error node. If it does not, stop and report; nothing else is built on a guess.

- [ ] **Step 2: Write the failing tests** in `extract_rust.rs`, in the manner of `extract_haskell.rs`. Each lists a source's definitions as `(address, kind)`:
  - `every_kind_of_item_is_a_definition`: one of each kind above at the top of a file.
  - `an_impl_is_named_by_its_header`: `impl Foo`, `impl<T> Foo<T>` (named `impl Foo<T>`), `impl Display for Foo`, `impl<T: Clone> From<Bar<T>> for Foo<T>` (named `impl From<Bar<T>> for Foo<T>`), `unsafe impl Send for Foo` (named `impl Send for Foo`), `impl<'a> Versions<'a>` (named `impl Versions<'a>`); a method is `impl Display for Foo.fmt`.
  - `two_blocks_of_one_name_are_numbered`: `impl Foo` and `impl Foo#2`, and their methods under each.
  - `a_trait_and_an_inline_module_hold_their_members`: `Shape.area` (a signature) and `Shape.describe` (a default body); `tests.helper`, `tests.impl Foo.new`; a module inside a module.
  - `an_associated_constant_and_type_are_members`: `impl Foo.MAX`, `Shape.Output`.
  - `what_is_not_a_definition`: a function inside a function, a closure, an enum's variants, a struct's fields, a `use`, an `extern crate`, a macro call.
  - `a_file_with_errors_and_an_empty_file_are_modules`.

- [ ] **Step 3: Run them.** Expected: FAIL, the language is not registered.

- [ ] **Step 4: The data and the entry.** `language.toml` with `name_prefixes = []`, `top_level_only = []`, `keep_name = ["impl"]` (the header stays in the block's hash, as an instance's does), `module_path = { separator = "::", drop_stems = ["mod", "lib", "main"] }` and no `qualified`; `transparent` holds what a file's and a container's items sit under and nothing else. `tests.toml`: `paths = ["tests/", "benches/"]`. `SOURCES` names the grammar's version and licence as the other two do. Comments, identifiers, rules and `likeness.toml` are Task 3's; give `comments` and `identifiers` their plain values here so the language loads.

- [ ] **Step 5: The neutral check** also refuses the new language's name as a whole word, in any case, outside the registry. Test it by hand with a scratch line and remove the line.

- [ ] **Step 6: What assumed two languages.** `crates/montjoie-lang/tests/registry.rs` lists three. Find the rest with `cargo test --workspace` and fix each test to what is now true; a product-code place that assumed two is reported, not patched around.

- [ ] **Step 7: Run everything, commit** (`lang: Rust is a language: its definitions and their addresses`).

### Task 2: A node that joins the definition after it

**Files:**
- Modify: `crates/montjoie-lang/src/config.rs`, `crates/montjoie-lang/src/extract.rs`, `crates/montjoie-lang/src/rules.rs` (the check of the new key), `languages/rust/language.toml`
- Test: `crates/montjoie-lang/tests/extract_rust.rs`, and a unit test of the key's check

**Interfaces:**
- Produces: `LanguageConfig::join_next: Vec<String>` (`#[serde(default)]`): node kinds that, among the members of a module or container, become nodes of the next definition under the same parent when only comments and other such nodes lie between. A node with no definition after it stays where it is. Checked at load like `attach`: the grammar has the kind, and it is neither transparent nor a comment.

- [ ] **Step 1: Write the failing tests:**
  - `an_attribute_is_in_its_item_s_hash`: `#[cfg(unix)] fn f() {}` and `#[cfg(windows)] fn f() {}` have different `shape`; the two modules' `shape` are equal.
  - `an_attribute_starts_its_item`: the definition's first line is the attribute's; a doc comment between attribute and item does not break the join; two attributes both join.
  - `a_derive_is_in_the_type_s_hash`, and an attribute on an `impl`, on an inline `mod` and on a method.
  - `cfg_variants_are_two_definitions`: `f` and `f#2`, each with its own attribute.
  - `an_attribute_with_nothing_after_it_stays_in_the_module`: before a macro call, at the end of a file, and an inner `#![allow(...)]`; changing it moves the module's `shape` and no definition's.
  - In `config.rs`/`rules.rs` tests: an unknown kind, a transparent kind and a comment kind in `join_next` each fail at load with the key named.

- [ ] **Step 2: Run them.** Expected: FAIL (unknown key; attributes in the module).

- [ ] **Step 3: Implement** the key, its check and the join in `extract`, beside `attach_adjacent`. Set `join_next` in Rust's data to the outer attribute's node kind.

- [ ] **Step 4: Run them, and the two other languages' pins.** Expected: all pass; no pin of Python or Haskell moves.

- [ ] **Step 5: Run everything, commit** (`lang: a node can join the definition after it; Rust attributes do`).

### Task 3: What is the same and what is different

**Files:**
- Modify: `languages/rust/language.toml` (`comments`, `identifiers`, `verbatim`, rules if any, `normalization_version = 1`)
- Create: `languages/rust/likeness.toml`
- Test: `crates/montjoie-lang/tests/rules_rust.rs`, `likeness_rust.rs`, `parsed_rust.rs` (new, each in the manner of its Haskell twin); `pinned_hashes.rs` gains a Rust source and its rows

- [ ] **Step 1: Write the rows** of `rules_rust.rs`. SAME: comments of every form (line, block, doc, inner doc) added, moved or removed; layout; blank lines. DIFFERENT, at least: an operator, a literal, a called name, a keyword (`pub`, `mut`, `unsafe`, `async`, `const`, `&` against `&mut`); a bound or a `where` clause on a function and on an `impl`; the trait of an `impl`; a lifetime; an attribute; a trailing comma that changes meaning (`(a,)` against `(a)`); the contents of a string and of a raw string, whitespace included; the tokens inside a macro call; a visibility (`pub(crate)` against `pub`); the order of a struct's fields, of a `match`'s arms and of `use` lines.
- [ ] **Step 2: Run them; make them pass** with comments and layout only: no rule that drops or reorders anything else. A SAME row that cannot pass without such a rule is reported, not forced.
- [ ] **Step 3: `likeness.toml`:** the literal node kinds (integer, float, string, raw string, char, boolean), each its own mark, tested as `likeness_haskell.rs` tests its own.
- [ ] **Step 4: Pin the hashes** of one small Rust file in `pinned_hashes.rs`, every definition written out.
- [ ] **Step 5: Run everything, commit** (`lang: what is the same and what differs in Rust; its pinned hashes`).

### Task 4: The commands, the formatter and the corpus

**Files:**
- Test: `crates/montjoie-lang/tests/formatter_rust.rs` and `tests/corpus/rust/` (new); `crates/montjoie-cli/tests/history.rs`, `questions.rs` (Rust cases); `crates/montjoie-cli/tests/corpus.rs` (the new corpus)
- Modify: `scripts/fetch-corpora.sh`, `.github/workflows/ci.yml` only as far as the new corpus needs
- Create: `crates/montjoie-cli/tests/corpus-expected/montjoie-lineage-facts.toml` (the reviewed key, moved in unchanged) and `montjoie-formatter-differences.txt` (written by the controller)

- [ ] **Step 1: The commands on a small Rust repository,** built in the test as the Python ones are: `defs`, `lineage` across a rename and across a method moved between `impl` blocks, `diff`, `changed`, `changes`, `origin`, `copies`, `dupes`; and `users` answering that the language has no indexer.
- [ ] **Step 2: The formatter test,** as `formatter_haskell.rs`: each file of `tests/corpus/rust/` formatted by `rustfmt` at two other line widths changes no definition's name or kind; the definitions whose `shape` moves are an exact expected list in the test. `rustfmt` missing is a notice, or an error under `MONTJOIE_REQUIRE_TOOLS`.
- [ ] **Step 3: The corpus.** `fetch-corpora.sh` makes `target/corpora/montjoie` by cloning the checkout it runs in, with no network, at `5b83f47b` (the full id in the script). The facts test and the formatter test of `corpus.rs` take the new corpus; where the harness requires a tuning file beside a held-out one, the harness is changed so a corpus may have held-out facts only. The facts keep `set = "held-out"`.
- [ ] **Step 4: Run everything, commit** (`cli: the commands on Rust; the engine's own history as a corpus`).

---

## After the tasks

The controller's:

1. The whole-branch review, on the most capable model.
2. The code is frozen and tagged `frozen-rust-step-one` (local; not pushed). Then, once:
   - **The key:** the 33 facts run on frozen code. The bar is the lineage design's: at least 90 percent right (30 of 33) and no incorrect link without the guess label. Each miss is reported with its cause, and each right answer that the round by name made is listed.
   - **The formatter on the corpus:** the list of differences, with a count by cause.
   - **Time:** the engine's own history indexed from nothing.
   - The ignored corpus tests of the other two languages, unchanged.
3. The outcome (`docs/plans/2026-12-09-rust-definitions-and-history-outcome.md`) with the known limits the design lists, an entry in `docs/decisions.md`, and the design amended by the rulings that stood. The outcome also says that a new language makes every existing store compute its history again once.

## Rulings made in this plan

Each is the planner's, and the owner's to reverse.

1. **The key of language data is `join_next`.** Cost if wrong: a rename.
2. **Free functions, methods and a trait's method signatures are one kind, `function`.** A function moved into an `impl` keeps its kind, so every pass may follow it. Cost if wrong: a method and a function are never told apart by kind.
3. **An `impl`'s name is its header as written, less `impl`, `unsafe` and the block's own parameter list, with single spaces.** Lifetimes in the type stay: `impl Versions<'a>` and `impl Versions<'_>` are two names. Cost if wrong: renaming a lifetime renames the block.
4. **An address in the key that is spelled otherwise than `defs` prints it may be corrected to name the same definition; a fact's claim is never changed,** and each correction is listed in the outcome. The key had to be drafted before `defs` could print a Rust address. Cost if wrong: a correction hides a real difference between what was meant and what the engine sees; the list is the check.
5. **The corpus is pinned at `5b83f47`,** the commit the key was read up to.
6. **No normalisation rule beyond comments and layout,** even where the formatter test's list is long. Cost if wrong: formatting noise in `changed`; the outcome counts it and the owner decides.
7. **`users`, `uses` and `reach` say the language has no indexer,** as for Haskell. Nothing is built for them in this step.
