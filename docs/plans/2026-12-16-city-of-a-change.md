# The city of a change: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `leyline city A B [PATH]` turns two revisions into a map of what changed, definition by definition, that opens in a browser from one file, with what the change reaches lit when `--deps` is given.

**Architecture:** A new crate with no git and no store in it takes the definitions of both ends, the items of `changed` and, when asked, the answer of `diff` about what changed through a dependency, and gives a description: every rectangle placed, the counts, and the sentences. The command line crate gathers that input from the code `changed` and `diff` already run, and writes the description and one page that carries it. The page draws on the browser's 2D canvas and places nothing itself.

**Tech stack:** Rust, the workspace as it is, plus one new workspace crate that depends on `serde` and `serde_json` only (both already in `Cargo.lock`). The page is one HTML file with its style and script inside it: no library, no build step.

**Spec:** `docs/design/2026-12-09-city-of-a-change.md` (approved 15 December 2026, confirmed by the owner on 16 December). It draws the answers of `docs/design/2026-12-15-what-a-folder-edit-reaches.md` as built (`docs/json.md`, "From HEAD to the working folder").

## Global constraints

- No answer of any existing command changes by a byte. No expected file under `crates/*/tests/` is edited.
- The city computes no change and no reach of its own: every kind of change is an item of `changed`, and every definition lit is one `diff` lists.
- Position is the engine's. The page moves, scales and colours what the description places, and places nothing.
- The page needs no server, no network and nothing installed: no URL of another origin, no `fetch`, no import. It opens from `file://`.
- Every coordinate is an integer. No floating point takes part in the layout.
- The same two revisions give the same description, byte for byte, run twice and with one thread or many.
- No sentence is written by the page, and no number in a sentence is anything but a count of the lists under it.
- No language name in any file under `crates/*/src` except `crates/leyline-lang/src/registry.rs`, and no literal there that stands for one language's convention (`scripts/check-language-neutral.sh`). The new crate's tests therefore live under its `tests/` directory, not in `src`.
- The engine installs and fetches nothing. No test and no builder runs `npm`, `npx`, an installer, `leyline setup`, `scripts/fetch-corpora.sh` or the real indexer. Tests use `FakeIndex` and the fake indexer of `tests/common`. Tests marked `#[ignore]` are written by a builder and run by the controller only.
- No personal name in any file of the repository.
- Gates, all four, before a task is reported done: `cargo fmt --all --check`; `cargo clippy --offline --workspace --all-targets -- -D warnings`; `scripts/check-language-neutral.sh`; `cargo test --offline --workspace --no-fail-fast` (on `main` at `c29ac31`: 1768 passed, 0 failed, 57 ignored).

## Calls made in this plan

The design leaves these to the builder. They are the planner's, for the owner to check.

1. **A new crate, `crates/leyline-city` (package `sorcerer-leyline-city`).** The design wants what is drawn to be fed later by the editor in place of a file. A crate that takes plain data and knows nothing of git or the store is that seam, and its layout can be tested without a repository.
2. **The option of decision 5 is `--deps`,** as `show` and `index` name it, so the advice of a failure is the one they give (`leave out --deps`).
3. **Where it writes.** Without `--json`, two files, `city.html` and `city.json`, in the directory `city` beside the store file (in an ordinary repository, `.git/leyline/city/`), or in `--out DIR`. Each run replaces them. Nothing is written in the working folder unless `--out` names a place there. Stdout is two lines, `wrote <path>` for each. With `--json` the description is written on stdout and no file is written, so that this command, like the others, gives one JSON object.
4. **With no revision it is `city HEAD WORKTREE`,** as `changed` is.
5. **At the working folder, `--deps` fails when HEAD's half cannot be had,** with the message a question at the folder fails with and the advice `leave out --deps`. `diff HEAD WORKTREE` goes on without it; the design says the city "does not quietly draw less". From another first revision than HEAD, `--deps` at the folder is refused: `leyline: --deps at the working folder is answered only from HEAD`, exit code 1.
6. **The module is its block.** A file's module is drawn as the block itself, and a change to the module's top-level code is shown on the block's ground. Every other definition is a building, or a lot when the map draws a definition inside it.
7. **The footprint.** A building is a square of side `s`, the smallest whole number of 1 or more with `16 × s × s ≥ size` (`size` as `defs` gives it), and at most 12. So sizes 1 to 16 are side 1, 17 to 64 side 2, 65 to 144 side 3.
8. **The packing** is rows filled in name order (Task 2). It is simple, a function of the two trees alone, and gives shapes near square.
9. **The place at `A`.** An item of `changed` with a `from` is drawn a second time, as an outline at `from`, unless it went with its container under its own name: then its container's outline stands for it. A definition at `A` that an outline needs as its container, and that is neither removed nor listed, is drawn as an outline too, with no joining line. The outline of a container takes the footprint its definition has at `B`, so a renamed file takes its area twice.
10. **`PATH`** keeps the items `changed A B PATH` keeps. The map draws the definitions of `B` in files under `PATH`, and besides them whatever a kept item names outside it (the other end of a move across the path's edge), each with the containers it stands in.
11. **Zoom levels** switch by how many pixels one unit of the layout takes on screen: under 3, blocks only; from 3, buildings; from 8, file names; from 16, definition names. The tilt is fixed at 0.8 of the height, and a building's roof is raised by half a unit.
12. **Colours.** Hue carries three kinds only, because on a map every colour can stand beside every other, and no fourth hue stays apart from these three for readers with a colour deficiency (measured with OKLab distances under simulated protanopia and deuteranopia: the worst pair of the three is 12.6 on the light surface and 12.8 on the dark, above the target of 8). The other kinds are told by form:

   | What | Drawn | Light | Dark |
   |---|---|---|---|
   | added | filled | `#257de0` | `#338ced` |
   | body changed | filled | `#f47230` | `#e76624` |
   | identifiers changed | filled | `#00b894` | `#00a888` |
   | removed | dashed outline, no fill, a cross through it | text ink | text ink |
   | moved | plain fill, solid outline in text ink; its outline at `A` dashed; a line between the two | text ink | text ink |
   | reordered (quiet) | plain fill with diagonal stripes | `#9c9c9c` stripes | `#666666` stripes |
   | references updated (quietest) | plain fill with one small dot | `#9c9c9c` dot | `#666666` dot |
   | plain | filled | `#d9d9d9` | `#3a3a3a` |
   | reached (lit) | filled, fainter than any change | `#f5dc8a` | `#6b5a1e` |
   | not known | plain fill under a cross-hatch | `#9c9c9c` hatch | `#666666` hatch |
   | surface, block ground | | `#ffffff`, `#f2f2f2` | `#191919`, `#242424` |
   | text ink, second ink | | `#191919`, `#666666` | `#efefef`, `#9c9c9c` |

   The legend beside the map names every kind in words with its count, and the list names the kind of every entry, so no kind is told by colour alone. The page follows the browser's light or dark setting.
13. **The sentences** are the fixed wording of Task 3. They say "definitions (functions, classes and the like)" once and "definitions" after, "folder" for a directory, and never an engine word.
14. **Judgment 3 uses Django's tags `5.1b1` and `5.1`,** both in the clone already under `target/corpora/django`. Nothing is fetched.
15. **The judgment on httpx and on this repository without `--deps` joins CI's corpus job.** It needs the clones and no indexer. The one with `--deps` does not join: it needs two indexer runs.
16. **`docs/PLAN.md`** gains a short note at its head and at its section on the city, saying that the engine came first and that the city arrives as this design has it. The rest of that document is left as it is.

## Review focus

1. **A name that could break the page.** An address holding `<`, `>`, `&`, a quote or `</script>` (a generic `impl` header, a file name) is embedded and shown as text, and the page still parses. Tests in Task 4.
2. **Two things at one address.** A definition removed while another is renamed onto its address: both are drawn, each once, and neither hides the other. Test in Task 2.
3. **A renamed directory.** Every file under it is one outlined block at its old place, joined to the new one; nothing overlaps; the old district takes the area the new one has. Test in Task 2.
4. **Nothing changed, and nothing there.** An empty change gives a map of plain buildings and the one sentence for it. A file with no definition but its module is a block of its own size. Tests in Tasks 2 and 3.
5. **`--deps` that fails writes nothing.** No file is created, and files of an earlier run are as they were. Test in Task 5.
6. **A move across the edge of `PATH`.** The item is kept, and both of its places are drawn. Test in Task 4.

---

### Task 1: What `changed` and `diff` find, apart from how they write it

No output changes. The city needs what these two commands compute, before they render it.

**Files:**
- Modify: `crates/leyline-cli/src/history_questions.rs` (`changed`, `ChangedItem`)
- Modify: `crates/leyline-cli/src/diff.rs` (`run`, `ends`)
- Modify: `crates/leyline-cli/src/question/through.rs` (`diff_at_folder`)

**Interfaces:**
- Consumes: what the two commands use today.
- Produces, in `history_questions.rs`:

```rust
/// What `changed A B [PATH]` found, before it is written.
pub(crate) struct Changed {
    pub(crate) from: CommitId,
    pub(crate) to: CommitId,
    /// Open, with both revisions indexed.
    pub(crate) store: SqliteStore,
    pub(crate) diff: SemanticDiff,
    pub(crate) defs_a: Vec<DefAt>,
    pub(crate) defs_b: Vec<DefAt>,
    /// The language files read at either revision, under the path: each path once.
    pub(crate) files: u32,
    /// The answer `changed --json` writes.
    pub(crate) answer: Answer<Vec<ChangedItem>, Item>,
    /// The lines `changed` writes in text, before the status line.
    pub(crate) body: String,
}

pub(crate) fn changed_between(
    env: &mut Env,
    a: &str,
    b: &str,
    path: Option<&str>,
) -> Result<Changed, Failure>
```

  `ChangedItem`'s fields become `pub(crate)`. `changed` calls `changed_between` and writes its answer.
- Produces, in `diff.rs`:

```rust
/// What a diff found about the dependency half, before it is written.
pub(crate) enum Found {
    /// Between two commits; or to the folder when the half is not asked there.
    Commit {
        languages: Vec<DepLanguageJson>,
        through: Option<Through>,
        /// The first lines of the text.
        first: String,
    },
    /// From HEAD to the working folder, along HEAD's uses.
    Folder(AtFolder),
}

pub(crate) fn found(
    env: &Env,
    store: &SqliteStore,
    (from, a): (&CommitId, &str),
    (to, b): (&CommitId, &str),
    d: &SemanticDiff,
    deps: Option<&DepsArgs>,
    without: Without,
    strict: bool,
) -> Result<Found, Failure>
```

  `run` calls `found` with `Without::NoDeps` and `strict` false, and renders what it gives. `ends` takes `without` in place of the `Without::NoDeps` it names today. `strict` says what happens from HEAD to the folder when HEAD's half cannot be had: false, the answer goes on without it, as today; true, the command fails as it does between two commits.
- Produces, in `question/through.rs`: `diff_at_folder` takes one more argument, `needed: Option<Without>`, which `found` gives as `strict.then_some(without)`. With `None` it does what it does today. With `Some(without)`, a half that cannot be had is passed through `deps::needed(language, "HEAD", without, …)`, so the reasons that fail a command fail this one, and nothing is printed on stderr for it first.

- [ ] **Step 1: Cut `changed` in two** as above. `changed_items` may take the diff by reference or a clone; the diff is kept in `Changed`.
- [ ] **Step 2: Cut `diff::run` in two** as above, and give `ends` and `diff_at_folder` their new arguments. `run` passes `strict` false.
- [ ] **Step 3: Run the gates.** Expected: 1768 passed, 0 failed, 57 ignored, and `git status` shows no test file changed. That the suite is unchanged and green is this task's test.
- [ ] **Step 4: Commit.** `cli: what changed and diff find is had apart from how it is written`

### Task 2: The layout

**Files:**
- Create: `crates/leyline-city/Cargo.toml` (package `sorcerer-leyline-city`; `version`, `edition` and `publish` from the workspace; dependencies `serde` with `derive`, and `serde_json`)
- Create: `crates/leyline-city/src/lib.rs` (the input types, re-exports)
- Create: `crates/leyline-city/src/tree.rs` (which things are drawn, and what holds what)
- Create: `crates/leyline-city/src/pack.rs` (the packing)
- Test: `crates/leyline-city/tests/layout.rs`

**Interfaces:**
- Consumes: nothing of the workspace.
- Produces:

```rust
/// One definition at one end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def {
    pub address: String,
    /// The address of the definition that holds it; `None` for a module.
    pub parent: Option<String>,
    /// Its own name within its container, ordinal kept; empty for a module.
    pub own: String,
    pub path: String,
    pub kind: String,
    pub language: String,
    /// 64 hex characters.
    pub shape: String,
    pub size: u32,
}

/// One item of `changed`.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub address: String,
    pub from: Option<String>,
    pub kind: String,
    pub change: String,
    pub guess: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    /// The two revisions as an answer names them.
    pub from: String,
    pub to: String,
    pub within: Option<String>,
    /// Every definition of each end, modules included.
    pub a: Vec<Def>,
    pub b: Vec<Def>,
    /// As `changed` gives them, in its order.
    pub items: Vec<Item>,
    /// Every definition whose address differs between the ends, listed or not: its
    /// address at `A`, then at `B`.
    pub carried: Vec<(String, String)>,
    pub files: u32,
    pub files_not_read: u32,
    pub folder: Option<Folder>,
    pub reach: Option<Reach>,
}

/// The keys an answer about the working folder adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub base: String,
    pub held: Vec<String>,
    pub broken: Vec<String>,
}

/// Left empty until Task 5.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reach {}

/// How a thing is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawn {
    /// A definition of `B`.
    Present,
    /// A definition of `A` that nothing continues: an outline at its place at `A`.
    Removed,
    /// The place at `A` of a definition listed with a `from`: an outline, joined to
    /// where it is now.
    Was,
    /// The place at `A` of a definition that went with its container: an outline that
    /// holds another, with no join.
    Carried,
}

/// One rectangle of the map: `[x, y, width, height]`, whole units, from the top left.
pub type At = [u32; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub size: [u32; 2],
    /// Every directory that holds something drawn, the root (`""`) first, in path order.
    pub districts: Vec<(String, At)>,
    /// Every module drawn, by path, a present one before another at the same path.
    pub blocks: Vec<Thing>,
    /// Every other definition drawn, by address, a present one first.
    pub buildings: Vec<Thing>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub address: String,
    pub drawn: Drawn,
    /// For `Was` and `Carried`: the address at `B` of the definition it was.
    pub now: Option<String>,
    pub at: At,
    /// A building that holds another thing drawn.
    pub lot: bool,
    /// The item of `changed` it is drawn for: of a present thing, the one at its
    /// address; of a removed one, its removal. `None` for the plain and the outlines.
    pub change: Option<String>,
    pub kind: String,
    pub shape: String,
}

pub fn layout(input: &Input) -> Placed
```

**Which things are drawn** (`tree.rs`):

1. A definition of `A` at address `X` is **continued in place** when `X` is an address of `B`, no item removes `X` or adds `X`, and `X` is on neither side of a pair of `carried`. Its address now is `X`. A definition of `A` on the first side of a pair of `carried` has the second side as its address now. Any other definition of `A` has none.
2. **Present:** every definition of `B` in a file that is `within` or under it (all of them when `within` is `None`); and, whatever its file, every definition of `B` that an item names as its `address`, with every definition that holds it.
3. **Removed:** the definition of `A` at the address of each item whose `change` is `removed`.
4. **Was:** for each item with a `from`, the definition of `A` at `from`, unless it went with its container: it is not a module, the definition that holds it at `A` has as its address now the address of the definition that holds the item's definition at `B`, and its `own` is the same at both ends. `now` is the item's `address`.
5. **What holds an outline.** A removed thing or a place at `A` stands in the definition that holds it at `A`. When that one is continued in place, it stands in the present thing, which is then drawn whatever its file, with every definition that holds it. When that one is itself removed or a place at `A`, it stands in that. Otherwise that definition is drawn as `Carried`, `now` its address now, and the rule is asked again for it. A module stands in the directory of its path.
6. Two things may have one address, one present and one an outline. They are two things.
7. A thing's `change` is as the doc comment says. A present thing whose address two items share takes the first in the order of `items`.

**The sizes and the places** (`pack.rs`):

1. The side of a building with nothing drawn inside it is call 7's.
2. `pack(sizes, gap)` places rectangles in the order given. `target` is the larger of the widest rectangle and the whole-number ceiling of the square root of the sum of `(w + gap) × (h + gap)`. Rectangles go left to right, `gap` apart; when the next would end past `target` and its row is not empty, a new row starts under the tallest of the row before, `gap` lower. The result is each rectangle's offset and the width of the widest row and the height of all rows.
3. A thing that holds others is `pack` of them plus a border on every side: a lot has border 1 and gap 1; a block border 1 and gap 1; a district border 2 and gap 2; the root border 0 and gap 2. A block that holds nothing is the square of its module's side plus its border.
4. The order: in a district, its directories by name, then its files by name; a present block before an outlined one at the same path. In a block or a lot, by `own`, a present thing before an outline of the same `own`. Names compare by bytes.
5. An outline (`Was` or `Carried`) is at least as wide and as high as the definition at its `now` is when only present things are placed (a first pass over `B` alone gives those sizes). A `Was` that holds nothing is exactly that size. A removed thing that holds nothing has the side of its `size` at `A`.
6. All arithmetic is in whole numbers; the square root is computed without floating point.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-city/tests/layout.rs`. A helper builds a `Def` from an address, a parent and a size, and an `Input` from two lists of them and the items. Every test also runs `check`, which asserts for the whole result: no two things that stand in the same thing overlap; every thing lies inside the thing it stands in, by at least that one's border; `size` covers everything; and two calls give equal results.

| Test | Given | Expected |
|---|---|---|
| `three_buildings_in_one_file` | `a.py` with `f` (size 10), `g` (size 100), `h` (size 20), no item | `size` `[7, 8]`; the block `a.py` at `[0, 0, 7, 8]`; `f` at `[1, 1, 1, 1]`, `g` at `[3, 1, 3, 3]`, `h` at `[1, 5, 2, 2]`; all present, `change` none |
| `the_steps_of_a_footprint` | sizes 1, 16, 17, 64, 65, 144, 145, 100 000 | sides 1, 1, 2, 2, 3, 3, 4, 12 |
| `a_class_is_a_lot_around_its_members` | `a.py` with `C` and `C.m`, `C.n` | `C` has `lot` true and contains both, 1 unit from its edge; a class with no member has `lot` false |
| `directories_first_then_files_by_name` | `b.py`, `a/x.py`, `a/y.py`, `c/z.py` | districts `""`, `a`, `c` in that order; left to right or top to bottom: `a`, `c`, then `b.py` |
| `a_file_with_only_its_module` | `a.py`, module size 40, no other definition | one block, `[0, 0, 4, 4]` (side 2 and its border) |
| `an_item_gives_its_thing_its_change` | `f` `body_changed`, the module `a.py` `body_changed` | the building and the block each carry it; the others none |
| `a_removed_definition_is_an_outline_where_it_stood` | `a.py:f` at `A` only, item `removed` | a `Removed` building at `a.py:f` inside the present block `a.py`, `change` `removed` |
| `a_removed_file_keeps_its_place` | `old.py` with `f` at `A` only, both removed | a `Removed` block `old.py` holding a `Removed` building |
| `a_renamed_definition_is_drawn_twice_and_joined` | `a.py:f` at `A`, `a.py:g` at `B`, item `moved` from `a.py:f` | present `a.py:g` with `change` `moved`; a `Was` at `a.py:f`, `now` `a.py:g`, the same size |
| `a_renamed_file_is_one_outlined_block` | `a.py` with `f`, `g` at `A`; `b.py` with `f`, `g` at `B`; item `moved` for the module only; `carried` holds all three | a `Was` block `a.py`, `now` `b.py`, with the width and height of the block `b.py`, holding nothing; no outline for `f` or `g` |
| `a_renamed_directory_takes_its_area_twice` | `old/x.py`, `old/y.py` renamed to `new/x.py`, `new/y.py` | districts `new` and `old`; `old` holds two `Was` blocks and has the size `new` has |
| `a_method_renamed_in_a_file_that_moved` | `a.py:C.f` at `A`, `b.py:C.g` at `B`; items: the module `moved` from `a.py`, `b.py:C.g` `moved` from `a.py:C.f` | a `Was` block `a.py`; in it a `Carried` lot `a.py:C`, `now` `b.py:C`; in that a `Was` at `a.py:C.f`, `now` `b.py:C.g` |
| `a_member_changed_in_a_file_that_moved_has_no_outline` | as above but `C.f` keeps its name, item `body_changed` with `from` `a.py:C.f` | present `b.py:C.f` with `change` `body_changed`; the only outline is the block `a.py` |
| `two_things_at_one_address` | `a.py:f` removed; `a.py:g` renamed to `a.py:f` | a present `a.py:f` (`moved`), a `Removed` `a.py:f`, a `Was` `a.py:g`; three buildings, none overlapping |
| `a_removed_member_of_a_class_that_stays` | `a.py:C.old` removed, `C` in no list | the `Removed` building stands inside the present lot `C` |
| `within_keeps_the_files_under_the_path` | `src/a.py`, `tests/t.py`; `within` `src`; no item | only `src/a.py` and its definitions are drawn |
| `a_move_across_the_edge_of_within` | `within` `src`; `tests/t.py` holds `f` and `g` at `A`; `f` moved to `src/a.py:f` | present `src/a.py:f` (`moved`); the block `tests/t.py` is drawn present and holds one thing, a `Was` at `tests/t.py:f`; `tests/t.py:g` is not drawn |
| `nothing_changed` | two equal ends | every thing present, no `change`, no outline |
| `the_same_input_gives_the_same_bytes` | the renamed directory | `format!("{:?}")` of two calls is equal |

- [ ] **Step 2: Run them and see them fail.** `cargo test --offline -p sorcerer-leyline-city --test layout`. Expected: does not compile, `layout` is not found.
- [ ] **Step 3: Implement `tree.rs`** by the seven rules.
- [ ] **Step 4: Implement `pack.rs` and `layout`** by the six rules.
- [ ] **Step 5: Run the tests and the gates.** Expected: the new tests pass, 0 failed.
- [ ] **Step 6: Commit.** `city: the layout of two revisions, a function of the two trees`

### Task 3: The description and the sentences

**Files:**
- Create: `crates/leyline-city/src/describe.rs`
- Create: `crates/leyline-city/src/sentences.rs`
- Modify: `crates/leyline-city/src/lib.rs` (re-exports)
- Test: `crates/leyline-city/tests/describe.rs`

**Interfaces:**
- Consumes: `layout`, `Placed`, `Thing`, `Input` of Task 2.
- Produces: `pub fn describe(input: &Input) -> Description`, where `Description` derives `Serialize` and writes these keys, in this order:

```json
{
  "version": 1,
  "from": "<A as an answer names it>",
  "to": "<B as an answer names it>",
  "within": null,
  "complete": true,
  "files": 212,
  "files_not_read": 0,
  "sentences": ["9 definitions (functions, classes and the like) differ, in 4 of 212 files."],
  "counts": {
    "added": 3, "removed": 1, "body_changed": 4, "identifiers_changed": 0,
    "references_updated": 0, "reordered": 0, "moved": 1
  },
  "changes": [
    {"address": "src/a.py:f", "from": null, "kind": "function", "change": "body_changed", "guess": null}
  ],
  "size": [640, 480],
  "districts": [
    {"path": "", "at": [0, 0, 640, 480], "files": 212, "definitions": 3050, "changes": 9}
  ],
  "blocks": [
    {"path": "src/a.py", "address": "src/a.py", "drawn": "present", "now": null, "at": [2, 2, 14, 9],
     "language": "<its language>", "shape": "<64 hex>", "change": null,
     "definitions": 12, "changes": 2, "loud": 1, "reach": null}
  ],
  "buildings": [
    {"address": "src/a.py:f", "drawn": "present", "now": null, "at": [3, 3, 2, 2],
     "lot": false, "kind": "function", "shape": "<64 hex>", "change": "body_changed"}
  ],
  "reach": null
}
```

- `drawn` is `present`, `removed`, `was` or `carried`. `changes` is `input.items`, unchanged. `counts` has the seven kinds always, in this order.
- A block's `definitions` is how many things drawn in it are present or removed, itself included (the outlines of places at `A` are not counted); `changes` how many of them carry a `change`; `loud` how many carry `added`, `removed`, `body_changed` or `identifiers_changed`. A district's `definitions` and `changes` sum the blocks at any depth under it, and its `files` counts the present and removed blocks there.
- `complete` is false when `files_not_read` is above 0 or, at the folder, `held` or `broken` is not empty.
- At the folder the keys `base`, `held` and `broken` follow `reach`, as in every answer about the folder. A description of two commits has none of the three.
- `reach` and a block's `reach` are `null` in this task.

**The sentences**, exact copy. `N` is `items.len()`. A file is touched when it holds the `address` of an item. A count of 1 takes the singular in brackets.

| When | Sentence |
|---|---|
| `files_not_read + broken.len()` is `k` > 0 | `k files could not be read, so what changed in them is not shown.` (`1 file could not be read, so what changed in it is not shown.`) |
| `held.len()` is `h` > 0 | `h files have a syntax error and are shown as they were at the last commit.` (`1 file has a syntax error and is shown as it was at the last commit.`) |
| `N` is 0 | `Nothing differs in the code.` and no sentence after it |
| `N` > 0 | `N definitions (functions, classes and the like) differ, in F of T files.` (`1 definition (a function, a class or the like) differs, in 1 of T files.`), `F` the files touched, `T` `input.files` |
| any of added, removed, body or identifiers changed | one sentence of the clauses whose count is not 0, in this order: `A were added` (`1 was added`), `R were removed` (`1 was removed`), `C were changed` (`1 was changed`), `C` the sum of `body_changed` and `identifiers_changed` |
| any of moved, references updated, reordered | likewise: `M were moved or renamed with nothing else changed` (`1 was …`), `U only had names updated`, `O had their parts put in another order` (`1 had its parts put in another order`) |
| the items lie in one folder | `All of it is in D.` |
| in two | `It is in two folders: D1 (n1) and D2 (n2).` |
| in three or more | `The folders with the most are D1 (n1), D2 (n2) and D3 (n3).` |

Clauses are joined with `, ` and the last with ` and `; a sentence starts with its first clause and ends with a full stop. An item's folder is the directory of its `address`'s file, written as its path, and `the top folder` for the root. Folders are ordered by count, most first, then by path.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-city/tests/describe.rs`:

| Test | Given | Expected |
|---|---|---|
| `the_keys_in_their_order` | a small change of two commits | the keys of the JSON object are exactly those above, in order; no `base` |
| `the_folder_adds_its_three_keys` | `folder` set, one path in `held` | the last three keys are `base`, `held`, `broken`; `complete` false |
| `the_counts_are_the_items_by_kind` | one item of each of the seven kinds, two of `added` | `counts` is `2, 1, 1, 1, 1, 1, 1` in order; `changes` equals the items |
| `a_block_counts_what_is_in_it` | `a.py` with four definitions, one `added`, one `references_updated` | `definitions` 5, `changes` 2, `loud` 1; the root district the same with `files` 1 |
| `every_item_is_drawn_with_its_change` | the fixtures of Task 2's tests, each | for every item, a block or building at its `address` carries its `change`; nothing else carries one |
| `the_sentences_of_a_change` | 3 added, 1 removed, 4 body changed, 1 moved, in `src` (6), `tests` (2) and the root (1), 4 files of 212 | exactly: `9 definitions (functions, classes and the like) differ, in 4 of 212 files.`; `3 were added, 1 was removed and 4 were changed.`; `1 was moved or renamed with nothing else changed.`; `The folders with the most are src (6), tests (2) and the top folder (1).` |
| `one_definition_is_singular` | one item, `references_updated` | `1 definition (a function, a class or the like) differs, in 1 of 3 files.`; `1 only had names updated.`; `All of it is in src.` |
| `two_folders` | items in two folders | `It is in two folders: a (2) and b (1).` |
| `nothing_differs` | no item | `sentences` is `["Nothing differs in the code."]` |
| `what_could_not_be_read_comes_first` | `files_not_read` 2, `held` 1 path | the first two sentences are those of the table, in its order |
| `no_engine_word_in_a_sentence` | one item of each kind | no sentence contains `_`, `body`, `identifiers`, `references` or `remainder` |
| `every_number_is_a_count` | the change of `the_sentences_of_a_change` | each number in the sentences, read back with a pattern, equals the count computed again from `items` |

- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement `describe.rs` and `sentences.rs`.**
- [ ] **Step 4: Run the tests and the gates.**
- [ ] **Step 5: Commit.** `city: the description of the map, with its counts and its sentences`

### Task 4: The command

**Files:**
- Create: `crates/leyline-cli/src/city.rs`
- Create: `crates/leyline-city/src/page.rs` and `crates/leyline-city/src/page.html`
- Modify: `crates/leyline-cli/src/main.rs` (`mod city;`, `Command::City`, the first line's list of commands)
- Modify: `crates/leyline-cli/Cargo.toml` (the new crate)
- Test: `crates/leyline-cli/tests/city.rs`, `crates/leyline-city/tests/page.rs`

**Interfaces:**
- Consumes: `changed_between` and `Changed` of Task 1; `describe` of Task 3; `render::json`.
- Produces, in the city crate: `pub fn page(description: &Description) -> String`. The page is `page.html` (`include_str!`) with the one line `/*DESCRIPTION*/` replaced by the description as compact JSON in which every `<` is written as the six characters `\u003c`. That line is the text of `<script type="application/json" id="city-description">`, which the page reads with `JSON.parse`. In this task `page.html` is a whole page that shows the sentences and the list of changes as text, each set with `textContent`; Task 6 gives it the map.
- Produces, in `city.rs`: `pub fn run(env: &mut Env, a: &str, b: &str, path: Option<&str>, out: Option<&Path>, as_json: bool) -> Result<String, Failure>`.

**The command:** `leyline city [A B|WORKTREE [PATH]] [--out DIR] [--json]`. Its arguments are read as `changed`'s (with no revision, `HEAD WORKTREE`; with one, an error), and `--out` conflicts with `--json`. Its help line: `Draw what changed between two revisions as a map: a page to open in a browser, and its description.`

**How `run` answers:**

1. `changed_between` gives the items, both lists of definitions and the diff. Its failures are the command's: a `PATH` outside the repository, one that matches no file (exit code 2, `changed`'s message), `WORKTREE` as the first revision.
2. Each `DefAt` becomes a `Def`: `parent` is the address of the definition at `def.parent` in its file; `own` is its name with its parent's name and the one character that joins the two taken off the front, or its whole name when its parent is the module (`crates/leyline-lang/src/extract.rs` builds the names). `carried` is every pair of the diff's `pairs` whose two addresses differ. `files` is `Changed::files`, and one more for each file that holds an item's `address` and is not under the path.
3. `describe`, then: with `--json`, the description through `render::json` on stdout and nothing written. Otherwise both files are made in memory first, then the directory is created and each file is written under a temporary name beside its place and renamed onto it. Stdout is `wrote <dir>/city.html` and `wrote <dir>/city.json`, each path through `render::clean`. `city.json` holds the bytes `--json` gives.
4. The default directory is `city` in the directory that holds the store file. `--out DIR` is relative to the current directory, not to `-C DIR`, as `--store` is.

- [ ] **Step 1: Write the failing tests.** In `crates/leyline-cli/tests/city.rs`, with the `History` of `tests/common`:

| Test | Given | Expected |
|---|---|---|
| `the_description_holds_every_item_of_changed` | a history of two commits that adds, removes, edits, renames and reorders definitions in two languages | `city A B --json`: `changes` equals `answer` of `changed A B --json`; every item is drawn with its change; nothing else carries one |
| `the_same_bytes_twice_and_with_one_thread` | the same | stdout equal across two runs and a run with `RAYON_NUM_THREADS=1` |
| `it_writes_two_files_beside_the_store` | the same, no `--json` | stdout is the two `wrote` lines; both files exist under `city` beside the store; `city.json` equals the stdout of `--json`; `git status --porcelain` of the repository is empty |
| `out_names_the_directory` | `--out` a temporary directory | the two files are there and nowhere else |
| `the_page_carries_the_description` | the same | the JSON read back from `city.html` (the text between the markers, parsed) equals `city.json` parsed; the page holds no `http:`, `https:`, `src=` or `fetch(` |
| `no_revision_is_the_working_folder` | a commit, then an edit not committed | `city --json` has `to` `WORKTREE`, the keys `base`, `held`, `broken`, and the edit among `changes` |
| `a_path_narrows_as_changed_does` | changes in `src` and in `tests` | `city A B src --json`: `changes` equals `answer` of `changed A B src --json`; `within` is `src`; no block of `tests` is drawn |
| `a_move_across_the_edge_of_the_path` | a function moved from `tests/t.py` to `src/a.py` | with `src`: the item is in `changes`, a present building at its address, an outline at its `from` |
| `a_path_that_matches_nothing` | `city A B nowhere` | exit code 2 and `changed`'s message; no file written |
| `a_name_that_could_break_the_page` | a file with a generic `impl` header, and a file named `a</script>.py` | both commands succeed; the page read back parses to the description; the raw page holds `</script>` only as its own closing tags |
| `worktree_first_is_refused` | `city WORKTREE HEAD` | exit code 1, the message `changed` gives |

  In `crates/leyline-city/tests/page.rs`: `the_description_is_read_back_whole` (a description with `<`, `>`, `&`, `"`, `'`, a line separator U+2028 and `</script>` in addresses survives the round trip) and `the_page_names_no_other_origin`.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: `page.rs` and the first `page.html`.**
- [ ] **Step 4: `city.rs` and `Command::City`.**
- [ ] **Step 5: Run the tests and the gates.**
- [ ] **Step 6: Commit.** `city: the command writes the description and a page that carries it`

### Task 5: What the change reaches

**Files:**
- Modify: `crates/leyline-city/src/lib.rs` (`Reach`), `describe.rs`, `sentences.rs`
- Modify: `crates/leyline-cli/src/city.rs`, `main.rs` (`--deps`, `--indexer-budget`)
- Test: `crates/leyline-city/tests/describe.rs`, `crates/leyline-cli/tests/city.rs`

**Interfaces:**
- Consumes: `found`, `Found`, `AtFolder`, `Through`, `FolderThrough`, `Without` of Task 1; `DepLanguageJson`.
- Produces, in the city crate:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reach {
    /// `meaning` between two commits, `uses_at_head` at the folder.
    pub basis: String,
    /// Each cause with the definitions under it, addresses at `B`, in `diff`'s order.
    pub causes: Vec<(String, Vec<String>)>,
    pub unattributed: Vec<String>,
    /// Empty between two commits.
    pub cannot_speak_for: Vec<String>,
    pub languages: Vec<ReachLanguage>,
    /// Empty between two commits.
    pub inputs_changed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReachLanguage {
    pub language: String,
    pub status: String,
    pub reason: Option<String>,
    pub names: Option<u64>,
    pub unresolved: Option<u64>,
    /// The paths of `B`'s files the indexer was not shown; at the folder, HEAD's.
    pub not_covered: Vec<String>,
}
```

- The description's `reach`, when asked, has these keys in this order: `basis`; `total`; `elsewhere`; `causes`, each `{"cause", "definitions"}`; `unattributed`; `cannot_speak_for`; `not_known`; `languages`, each with the six fields above; `inputs_changed`. A block's `reach` is `"known"` or `"not_known"`.

**The rules:**

1. An address is kept in `causes[].definitions`, `unattributed` and `cannot_speak_for` when a present thing is drawn at it. `elsewhere` counts, each once, the reached definitions not kept; it is 0 without a `PATH`. A cause with no definition kept is left out. `total` counts, each once, the definitions kept under a cause or in `unattributed`.
2. A file is **not known** when its language has no entry, or an entry whose status is neither `ok` nor `head`, or when its path is in that entry's `not_covered`. `not_known` lists the paths of the present blocks that are, sorted; each present block's `reach` says which it is. An outlined block's `reach` is `null`.
3. Sentences, after the others, when reach was asked and some item is listed: `T other definitions use what changed, directly or through others.` (`1 other definition uses what changed, directly or through others.`), or, when `T` is 0, `The engine found no other definition that uses what changed.`; then, when `elsewhere` is `E` > 0, `E more are outside W.` (`1 more is outside W.`), `W` the path of `within`; then, when `not_known` has `K` > 0 paths, `For K files the engine cannot tell what uses them.` (`For 1 file the engine cannot tell what uses it.`); then, when `cannot_speak_for` has `S` > 0, `For S definitions edited here the engine cannot tell what they now use.` (`For 1 definition edited here the engine cannot tell what it now uses.`).

**In the command:** `--deps` asks; `--indexer-budget SECONDS` is as `diff`'s. Without `--deps`, `reach` is `null` and no dependency half is asked. With it:

- `found` is called with `Without::LeaveOutDeps` and `strict` true. Between two commits a half that cannot be had fails the command as `diff` fails, the advice ending `leave out --deps`; from HEAD to the folder the same reasons fail it, naming `HEAD`;
- each entry of the languages becomes a `ReachLanguage`: `not_covered` is the paths of its `files_not_covered` between two commits, and of its `files_not_covered_from` at the folder;
- from another revision to the folder, the command is refused before anything is asked: `leyline: --deps at the working folder is answered only from HEAD`, exit code 1.

Every failure comes before any file is created or replaced.

- [ ] **Step 1: Write the failing tests.** In `describe.rs` of the city crate: `the_reach_keeps_what_is_drawn` (a cause with one definition under `within` and one outside: one kept, `elsewhere` 1, `total` 1); `a_cause_with_nothing_kept_is_left_out`; `a_language_with_no_entry_is_not_known` (its blocks `not_known`, the others `known`); `a_file_not_covered_is_not_known`; `the_sentences_of_a_reach` (each of the four, plural and singular, exact); `no_reach_no_sentence` (`reach` `None`: the sentences are those of Task 3). In `tests/city.rs`, with `FakeIndex` and the package of `tests/folder_reach.rs` (`a.py` `f`, `b.py` `g` calls `f`, `c.py` `h` calls `g`):

| Test | Given | Expected |
|---|---|---|
| `what_is_lit_is_what_diff_lists` | two commits, `f`'s body edited | `city A B --deps --json`: the addresses under each cause and in `unattributed` equal those of `through_dependency` of `diff A B --json`, cause by cause; `basis` `meaning`; `total` equal |
| `without_the_option_nothing_is_asked` | the same, no `--deps` | `reach` `null`; the fake indexer did not run |
| `a_language_with_no_indexer_is_not_known` | a file of a language with no indexer beside the package | its block's `reach` is `not_known` and its path is in `not_known`; `a.py`'s is `known` |
| `the_half_that_cannot_be_had_fails_and_writes_nothing` | a failing indexer; an earlier run's two files in place | exit code 1; stderr's first line is `diff`'s for the same failure and the advice ends `leave out --deps`; stdout empty; the two files have the bytes they had; with `--out` a new directory, it is not created |
| `at_the_folder_it_draws_the_folders_answer` | HEAD stored, `f`'s body edited in the folder and a second import line added to `b.py` | `city --deps --json`: `basis` `uses_at_head`; causes, `unattributed` and `cannot_speak_for` equal those of `diff HEAD WORKTREE --json`; `inputs_changed` present |
| `at_the_folder_a_missing_half_fails` | the folder edited, a failing indexer, nothing stored | exit code 1, the message names `HEAD`, nothing written |
| `from_another_revision_to_the_folder_is_refused` | `city HEAD~1 WORKTREE --deps` | exit code 1 and the message above |
| `the_sentence_counts_what_is_lit` | the first test's history | the number in the reach sentence equals `through_dependency.total` of `diff` |

- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: `Reach` and the three rules** in the city crate.
- [ ] **Step 4: The option in the command.**
- [ ] **Step 5: Run the tests and the gates.**
- [ ] **Step 6: Commit.** `city: with --deps, what the change reaches is in the description`

### Task 6: The page

**Files:**
- Modify: `crates/leyline-city/src/page.html`
- Test: `crates/leyline-city/tests/page.rs`

**Interfaces:**
- Consumes: the description of Tasks 3 and 5, embedded by `page` of Task 4.
- Produces: the page, and on it `window.leylineCity`, an object with `version` (the description's), `select(address)` (selects the present thing at that address, or nothing for `null`), `selected()` (its address or `null`), `lit()` (the addresses lit now, sorted), `drawn()` (`{"level", "blocks", "buildings"}`: the zoom level's name and how many of each were drawn in the last frame) and `firstDrawMs` (the time from the script's start to the end of the first frame).

**What the page shows:**

- The map on a canvas at the left, filling the window; a panel at the right, 360 pixels wide, that scrolls: the sentences; the two revisions and, when `within` is set, the path; one line of status (`complete`, or `not complete: ` and the counts of files not read, held and, at the folder, not read for a syntax error); the legend, every kind of call 12 with its swatch, its words and its count from `counts`; the reach; the list of `changes` in their order, each with its kind in words, its address and `was <from>` when it has one, and, when reach was asked and its file is not known, the words `reach not known`.
- The words of the kinds: `added`, `removed`, `changed`, `identifiers changed`, `references updated`, `reordered`, `moved`.
- The reach part: when `reach` is `null`, the line `What this change reaches was not asked for (--deps).` Otherwise the total, each language's line (`<language>: <unresolved> of <names> names not settled`, or its reason when its status is neither `ok` nor `head`, or `the working folder is not indexed: the uses of HEAD are followed`), the count of files not known, and at the folder the counts of `cannot_speak_for` and `inputs_changed`. These lines are not sentences of the description: they state the counts beside them and nothing more.
- The map: districts as ground with their names; blocks on it; inside, lots as walls and buildings as roofs raised over a darker wall, by call 11; outlines dashed; a line from the middle of each `was` thing to the middle of the thing at its `now`. The colours and forms are call 12's. A block whose `reach` is `not_known` carries the hatch, and so does a building whose address is in `cannot_speak_for`, and a held file's block (its path in `held`).
- Zoom levels by call 11. Under 3 pixels a unit, a block is one flat shape: plain when its `changes` is 0; otherwise shaded in three steps by `loud` over `definitions` (none loud: the quiet stripe; under a quarter; a quarter or more), in the colour of body changed.
- Lighting: with nothing selected, every address under a cause and in `unattributed` is lit. With a present thing selected that is a `cause`, only the definitions under it are lit. With any other thing selected, nothing is lit.
- Moving: drag to pan; the wheel zooms about the pointer; buttons `+`, `−` and `fit`; the first frame fits the whole map.
- Choosing: a click on a thing selects it (the innermost under the pointer; an outline can be chosen and shows where it is now); a click on an entry of the list selects its thing and brings it to the middle at building level; a click on empty ground, or Escape, selects nothing. The selected thing has a ring, and the panel shows its address, its kind of definition, its kind of change in words, `was <from>` and `now <now>` when it has them, and for an entry with a `guess` the score.
- Only what is in view is drawn, and a frame is drawn only when something changed.
- Every text from the description reaches the page through `textContent` or the canvas's `fillText`. Nothing is put in `innerHTML`.

- [ ] **Step 1: Write the failing tests** in `crates/leyline-city/tests/page.rs`, on the text of `page.html`: `the_page_has_its_hook` (the names `leylineCity`, `select`, `selected`, `lit`, `drawn`, `firstDrawMs`); `the_page_never_sets_inner_html` (no `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write` or `eval(`); `the_page_holds_every_colour_of_the_plan` (each hex value of call 12, light and dark); `the_page_says_every_kind_in_words` (the seven); `the_page_names_no_other_origin` still passes.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Write the page.** The builder may check its script's syntax with `node --check` on a copy of the script, and runs no other program on it. The builder cannot see the page: the controller opens it after this task, on the tests' history and on httpx, and what it finds comes back as findings of this task's review.
- [ ] **Step 4: Run the tests and the gates.**
- [ ] **Step 5: Commit.** `city: the page draws the map`

### Task 7: The reference, and the judgments on real history

**Files:**
- Modify: `docs/json.md` (a section for `city`, after the history questions), `README.md`
- Create: `crates/leyline-cli/tests/city_corpus.rs`
- Modify: `.github/workflows/ci.yml` (one step in the corpus job)

**Interfaces:**
- Consumes: the command as Tasks 4 to 6 leave it; `common::corpora::{HTTPX_COMMIT, MONTJOIE_COMMIT, corpus, corpus_home, under_target}`.
- Produces: three ignored tests.

**The tests.** Each runs the binary on a corpus read-only, with `--store` under `target/city-corpus/` and `LEYLINE_HOME` `corpus_home()`.

1. `the_map_holds_what_changed_lists`, for httpx from the tag `0.27.0` to `0.28.1` and for this repository from `MONTJOIE_COMMIT~30` to `MONTJOIE_COMMIT`: `changes` of `city A B --json` equals `answer` of `changed A B --json`; for every item a block or building at its address carries its change, and nothing else carries one (judgment 1); no two things that stand in the same thing overlap, read from the description alone; stdout is the same bytes twice and with `RAYON_NUM_THREADS=1` (judgment 2); every number in the sentences equals the count computed again from `changed`'s answer (judgment 6). It needs no indexer.
2. `what_is_lit_is_what_diff_lists_on_httpx`: with the program `LEYLINE_SCIP_PYTHON` names, as `tests/deps_corpus.rs` asks for it (it prints why and returns without it, or fails when `LEYLINE_REQUIRE_TOOLS` is set): the addresses under each cause and in `unattributed` of `city 0.27.0 0.28.1 --deps --json` equal those of `diff 0.27.0 0.28.1 --json`, and every one of them is a present thing of the map (judgment 5).
3. `the_time_and_the_size_on_the_largest_corpus_at_hand`: a report only. When `target/corpora/django` holds the tags `5.1b1` and `5.1`, it prints the time of `city 5.1b1 5.1 --out <dir under target>` with the history already indexed, the bytes of each file, and the counts of blocks and buildings; otherwise it prints why and returns.

**CI:** after the `folder_corpus` step, `cargo test --release -p sorcerer-leyline --test city_corpus -- --ignored --exact the_map_holds_what_changed_lists`, with a comment saying what it checks and that no indexer runs.

**`docs/json.md`:** the command line and its options; what is written and where (call 3); every key of the description in its order with what it holds; the rules of what is drawn (Task 2's seven) and of the places (its six) as a reader needs them, with the footprint's steps; the sentences' wording; `reach` and when the command fails; that `version` is 1 and that keys may be added. `README.md` gains a short part on the city with one example of the command and of its two lines.

- [ ] **Step 1: Write the three tests.**
- [ ] **Step 2: Check them without the tools.** With `LEYLINE_SCIP_PYTHON` unset, the second prints that it skips and passes; with `LEYLINE_REQUIRE_TOOLS=1` it fails naming what it needs. The builder runs the first only if the clones are under the target directory it builds into, and never the second with an indexer.
- [ ] **Step 3: Write the reference and the README.**
- [ ] **Step 4: Add the CI step. Run the gates.**
- [ ] **Step 5: Commit.** `city: the reference, and the map against changed and diff on real history`

### Task 8: Measured and looked at (the controller's)

No builder is dispatched for this task. On the branch as Task 7 leaves it, with a release build:

- [ ] **Judgments 1, 2 and 6.** Run `the_map_holds_what_changed_lists`. A difference is a defect, sent back to a builder with the case.
- [ ] **Judgment 5.** Run `what_is_lit_is_what_diff_lists_on_httpx` with the real indexer. On a clone under `target/` with a file of a language that has no indexer, its block is marked as not known, on the map and in the panel.
- [ ] **Judgment 3.** Run the report on Django from `5.1b1` to `5.1`. Open the page in the browser from its file: `firstDrawMs`, and whether dragging and zooming across the whole map stall, at each zoom level. The numbers go in the outcome.
- [ ] **The page, looked at.** On httpx `0.27.0..0.28.1`, on this repository, and on a folder with an edit: through `window.leylineCity`, the counts drawn against the description's at building level; a click on each kind of thing; the list; the lighting with nothing chosen and with a cause chosen; light and dark. What is wrong goes back to a builder.
- [ ] **CI's corpus steps** are run locally, each one, and pass.
- [ ] **`docs/PLAN.md`** gains the note of call 16.
- [ ] **The outcome** is written in `docs/plans/2026-12-16-city-of-a-change-outcome.md`: what is built, the numbers, the calls of this plan and every ruling made in the build, and what is left. `docs/decisions.md` gains its section.
- [ ] **Judgments 4 and 7 are the owner's.** The owner is given three real changes to open (a release of httpx, a change of this repository, a folder with an edit) and asked whether each reads as what happened; and is asked to have someone who does not program read the sentences of one real change. Their answers are recorded in the outcome.
