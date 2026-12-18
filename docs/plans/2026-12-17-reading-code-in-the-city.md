# Reading code in the city, part A: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Choosing a changed definition on the city page shows its code in the panel, with
what it was and what it is, and with `--deps` a way to its direct users and back.

**Architecture:** The engine cuts each changed definition's text from the file's bytes,
compares the two ends line by line, marks what is folded, and writes all of it into the
description under a new key `code`. The page draws what it is given and compares
nothing. The cut, the comparison and the folds live in the city crate, which stays free
of git and the store; the command reads the bytes and enforces the limit.

**Tech Stack:** Rust (crates `sorcerer-leyline-city`, `sorcerer-leyline`), the crate
`similar` for the line comparison (already in `Cargo.lock`), one HTML page with its
script, `node` for the page-script test.

**Spec:** `docs/design/2026-12-17-reading-code-in-the-city.md` (part A; part B is not
built here). It builds on the page's polish (`docs/plans/2026-12-17-city-page-polish.md`),
which must be merged first.

## Global Constraints

- "Code on the page that is not the code at the revision named. The text is cut from the
  file at that revision by the definition's own bytes." must not happen.
- "The same two revisions giving two different pages." must not happen.
- "The text of a file the engine was told to leave out appearing on the page." must not
  happen.
- "A page for a large repository too heavy to open." must not happen: Django between two
  tags still opens and moves without stalling.
- "The page still needs no server, no network and nothing installed."
- "The page draws what the engine gives": it compares no text and decides no fold.
- The page sets text with `textContent` only, never `innerHTML`, and names no other
  origin. A line of code may hold `<`, `>`, `&`, quotes or the text that closes a
  `script` element, and is shown as text.
- The description's `version` stays 1. Keys are added; none is removed, renamed or
  reordered.
- No language name in any file under `crates/*/src` except the lang crate's
  `registry.rs`, and no literal there that stands for one language's convention
  (`scripts/check-language-neutral.sh`).
- The engine installs and fetches nothing. No test runs an installer or the real indexer.
- No new function is longer than 100 lines. `describe` (`describe.rs`) and `check`
  (`tests/page_script.rs`) are already longer: each grows only by the calls it needs.
  `run` in `crates/leyline-cli/src/city.rs` ends at 100 lines or fewer.
- No new `mod.rs` holds code.
- Every commit is signed off (`git commit -s`).
- Gates, all four before each commit: `cargo fmt --all --check`;
  `cargo clippy --offline --workspace --all-targets -- -D warnings`;
  `scripts/check-language-neutral.sh`;
  `LEYLINE_REQUIRE_TOOLS=1 cargo test --offline --workspace --no-fail-fast`.
- No behaviour changes but what this plan names.

## The plan's calls

Decisions the design leaves open, made here. Each is the owner's to overturn.

1. **The first line keeps its indentation.** A definition's bytes begin after the
   whitespace of its line. When only spaces and tabs stand before it on that line, they
   are carried with the first line, so that every line reads as in the file. Nothing
   else outside the definition's bytes is carried.
2. **A held definition is cut by whole lines.** Of a holder's lines, those after the
   first line of a directly held definition, up to that definition's last line, are left
   out, unless such a line is the first line of another directly held definition.
3. **The code is a list beside `changes`**: `code[i]` is the code of `changes[i]`. Every
   item of `changed` has an entry.
4. **The comparison is the crate `similar`, algorithm Myers**, as a dependency of the
   city crate. It is in `Cargo.lock` today through a test dependency.
5. **The numbers.** A definition of more than 60 lines is folded. With one text, its
   first 40 and last 10 lines stay. With two texts, a kept line stays when it is within
   3 lines of a removed or added line or is one of the first 3 lines; a run of kept
   lines that do not stay is folded when it is 5 lines or more. The limit on the code
   carried is 2,000,000 bytes of line text; `--code-limit BYTES` sets another. Task 7
   measures real changes against these and reports.
6. **A cause is listed when its only users are direct users that are not drawn.** Today
   a cause with nothing drawn under it is left out; the design asks for a count of the
   direct users outside `PATH`, which needs the cause.
7. **The page's fixed labels**: `Code is on this page only for definitions that
   changed.`; `used directly by`; `back to ` and an address; a number and
   ` lines not shown`; a number and ` more are not drawn`.
8. **At the working folder the text is the bytes the engine read**, which it keeps, and
   not a second read of the disk. The design's check against the blob id is then met by
   construction.
9. **Choosing one fold line opens every fold of that definition.**

## Review Focus

1. A file with `\r\n` line ends, or whose last definition has no final newline: the
   lines joined by a line feed are the text, byte for byte. (Task 1)
2. Bytes that are not valid UTF-8 inside a changed definition: each becomes U+FFFD and
   the command does not fail. (Task 3)
3. Two held definitions on one line, or a held definition on its holder's first line:
   no first line is lost and no line is given twice. (Task 1)
4. A line of code that holds the text that closes a `script` element, or `<b>`: it
   reaches the panel as text. (Task 5)
5. A file edited in the working folder and a file that is held: the first gives the
   edited text, the second the last commit's. (Task 3)

---

### Task 1: The description carries the code of what changed

**Files:**
- Modify: `crates/leyline-city/Cargo.toml` (dependency `similar = "2"`)
- Modify: `crates/leyline-city/src/lib.rs` (`Def`, `Input`, `Sources`, `CodePaths`)
- Create: `crates/leyline-city/src/code.rs`, `crates/leyline-city/src/compare.rs`
- Modify: `crates/leyline-city/src/describe.rs` (`Description.code`)
- Modify: `crates/leyline-cli/src/city.rs` (`defs_of` fills the four places; `sources: None`)
- Modify: `crates/leyline-city/tests/common/mod.rs`; Create: `crates/leyline-city/tests/code.rs`
- Modify: `docs/json.md` (the key `code` and a part "The code" in the `city` section)

**Interfaces:**
- Produces, in `lib.rs`:
  - `Def` gains `pub start_byte: u32`, `pub end_byte: u32` (exclusive), `pub start_line: u32`,
    `pub end_line: u32` (1-based, inclusive), as `Definition` has them.
  - `pub struct Sources { pub a: BTreeMap<String, Vec<u8>>, pub b: BTreeMap<String, Vec<u8>> }`:
    a file's bytes by its path, at each end.
  - `Input` gains `pub sources: Option<Sources>`, last. `None`: no code is carried.
  - `pub struct CodePaths { pub a: BTreeSet<String>, pub b: BTreeSet<String> }` and
    `pub fn code_paths(input: &Input) -> CodePaths`: the files whose bytes the code of
    `input.items` needs, at each end.
- Produces, in `code.rs`, re-exported from `lib.rs`:
  - `pub enum Mark { Kept, Removed, Added }`, written `kept`, `removed`, `added`.
  - `pub struct Line { pub mark: Option<Mark>, pub a: Option<u32>, pub b: Option<u32>, pub text: String }`;
    `mark`, `a` and `b` are left out of the JSON when `None`.
  - `pub struct Code { pub lines: Vec<Line>, pub folds: Vec<[u32; 2]> }`; `folds` is
    empty in this task.
  - `pub(crate) fn code(input: &Input, sources: &Sources) -> Vec<Code>`.
- Produces, in `compare.rs`: `pub(crate) fn compare(a: &[String], b: &[String]) -> Vec<(Mark, Option<usize>, Option<usize>)>`:
  each step with the index of its line in `a`, in `b`, or both.
- Produces, in `describe.rs`: `Description.code: Option<Vec<Code>>`, after `changes`,
  left out of the JSON when `None`.

**The rules** (the tests below pin them):
- *A definition's text* is the file's bytes from `start_byte` to `end_byte`, turned to
  text with `String::from_utf8_lossy`, with the whitespace of call 1 before it.
- *Its lines* are that text split at every line feed; a carriage return stays in its
  line. The first has the number `start_line`, and each next one more.
- *Its own lines* are its lines less those call 2 leaves out. A directly held definition
  is one whose `parent` is this definition's address.
- *Which text:* `added`, `moved`, `reordered`, and any change not named here: at `B`, at
  `address`. `removed`: at `A`, at `address`. `body_changed`, `identifiers_changed`,
  `references_updated`: at `A` at `from` (at `address` when `from` is none) and at `B`
  at `address`, compared.
- *One text:* each own line with `b` (or `a` for `removed`) its number, and no `mark`.
- *Two texts:* the own lines of the two ends compared; a kept line has `a` and `b`, a
  removed line `a`, an added line `b`. Where lines were replaced, the removed come
  before the added.
- A path that `code_paths` names and `sources` lacks, or a definition whose bytes lie
  outside its file, is the caller's fault: treat it as the crate treats such a fault in
  `layout`, never as an entry left empty.

- [ ] **Step 1: Write the failing tests** in `tests/code.rs`. Add to `tests/common/mod.rs`
  a helper that makes a `Def` with its four places from a source text and the text its
  first and last line hold; `def` and `module` there give the four places as 0. The
  fixture, named `SHOP` in the test file:

```text
import os

class Shop:
    def open(self):
        return 1

    def close(self):
        return 2
```

  with the definitions `shop.py` (the module, lines 1 to 8), `shop.py:Shop` (3 to 8),
  `shop.py:Shop.open` (4 to 5), `shop.py:Shop.close` (7 to 8). The tests:

  - `a_definition_s_lines_keep_their_indentation`: `Shop.open` added; its entry is
    `[(b 4, "    def open(self):"), (b 5, "        return 1")]`, no `mark`, no `a`.
  - `a_holder_has_its_own_lines`: `Shop` added; its lines are numbers 3, 4, 6, 7 with the
    texts `class Shop:`, `    def open(self):`, the empty line, `    def close(self):`.
    The module added: numbers 1, 2, 3.
  - `a_removed_definition_has_its_text_at_a`: every line has `a` and no `b`.
  - `a_changed_body_is_compared`: `Shop.open` is `body_changed`, `return 1` at `A` and
    `return 7` at `B`; the lines are kept 4/4, removed `a` 5 `        return 1`, added
    `b` 5 `        return 7`.
  - `the_text_at_a_is_read_at_from`: an item with `from` `old.py:Shop.open`,
    `references_updated`; the removed and kept lines come from `old.py`.
  - `a_moved_definition_has_one_text`: `moved` with a `from`; lines have `b` only and no
    `mark`. The same for `reordered`.
  - `a_member_s_change_is_not_its_holder_s`: `Shop` is `body_changed` because a line of
    its own changed, and `Shop.open`'s body changed too; no line of `Shop`'s entry holds
    `return`.
  - `kept_and_added_give_b_kept_and_removed_give_a`: for every two-text entry of the
    fixtures above, the texts of the lines that have `b`, joined by a line feed, equal
    the own text at `B`; those that have `a`, the own text at `A`.
  - `carriage_returns_and_a_missing_last_line_feed_are_kept` (review focus 1): a source
    with `\r\n` and no final line feed; the lines joined by a line feed equal the text.
  - `held_definitions_on_one_line` (review focus 3): the source
    `struct S { fn a() {} fn b() {} }` on one line, and one where a held definition
    starts on its holder's first line and ends three lines on; each line is given once
    and no held definition's first line is missing.
  - `compare_is_fixed`: `compare(["x","y","z"], ["x","q","z"])` is kept (0,0), removed
    (1), added (1), kept (2,2); `compare(["a","a"], ["a"])` gives the same answer on two
    calls and keeps the first `a`.
  - `code_is_beside_changes`: `code.len() == changes.len()`, in the same order; with
    `sources: None` the description's JSON has no key `code`.
  - `code_paths_names_each_end`: for the fixtures above, the paths at `A` and at `B`.
  - In `tests/describe.rs`, `the_keys_in_their_order` gains a case with sources: `code`
    comes straight after `changes`.

- [ ] **Step 2: Run them and see them fail.**
  Run: `cargo test --offline -p sorcerer-leyline-city --test code`
  Expected: does not compile (`Sources` unknown).

- [ ] **Step 3: Make them pass.** `compare` uses `similar::capture_diff_slices` with
  `Algorithm::Myers` (check the names against the crate's source in the cargo registry).
  `describe` calls `code` when `input.sources` is `Some`. In the command, `defs_of`
  copies the four places from `d.def` and `Input` gets `sources: None`, so no output of
  the command changes in this task.

- [ ] **Step 4: Write `docs/json.md`.** In the list of keys, `code` after `changes`. A
  part "The code" after "The sentences": the rules above in the reference's own words,
  with one entry of one text and one of two as examples.

- [ ] **Step 5: Run the gates, then commit.**
  Subject: `city: the description carries the code of what changed`

### Task 2: Folds, and the size of the code

**Files:**
- Create: `crates/leyline-city/src/folds.rs`
- Modify: `crates/leyline-city/src/code.rs`, `crates/leyline-city/src/lib.rs`
- Modify: `crates/leyline-city/tests/code.rs`
- Modify: `docs/json.md`

**Interfaces:**
- Consumes: `Code`, `Line`, `Mark` of Task 1.
- Produces: `pub(crate) fn folds(lines: &[Line]) -> Vec<[u32; 2]>`: each fold as the
  index of its first line and the index after its last, in order, none touching another.
  `code` fills `Code.folds` with it.
- Produces, in `lib.rs`: `pub fn code_bytes(description: &Description) -> u64`: the
  bytes of every line's `text` in `code`, summed; 0 when there is no `code`.
- Constants in `folds.rs`: `LONG = 60`, `HEAD = 40`, `TAIL = 10`, `NEAR = 3`, `RUN = 5`.

- [ ] **Step 1: Write the failing tests** in `tests/code.rs`:
  - `sixty_lines_are_not_folded`: an entry of 60 lines has `folds == []`.
  - `a_long_text_keeps_its_head_and_tail`: one text of 61 lines: `folds == [[40, 51]]`;
    of 200 lines: `[[40, 190]]`.
  - `a_long_comparison_folds_only_kept_runs`: 100 lines at each end with line 50
    changed: no folded index is a removed or added line; the lines at indexes 0, 1, 2
    are not folded; each line within 3 of the changed lines is not folded; every fold is
    at least 5 long.
  - `a_short_kept_run_is_not_folded`: two changed lines with 10 kept lines between them
    (3 near each, 4 left): no fold between them.
  - `a_long_comparison_with_nothing_changed_folds_as_one_text`.
  - `code_bytes_counts_the_text`: the sum for the `SHOP` fixture, counted by hand in the
    test; a line of two-byte characters counts its bytes, not its characters.

- [ ] **Step 2: Run them and see them fail.**
  Run: `cargo test --offline -p sorcerer-leyline-city --test code`
  Expected: the new tests fail (`folds` is empty; `code_bytes` unknown).

- [ ] **Step 3: Make them pass**, by call 5.

- [ ] **Step 4: `docs/json.md`:** `folds` in "The code", with its rule and numbers.

- [ ] **Step 5: Run the gates, then commit.**
  Subject: `city: a long definition is folded, and the code is measured`

### Task 3: The command reads the code, leaves it out, and holds a limit

**Files:**
- Modify: `crates/leyline-cli/src/main.rs` (the `City` command and its call)
- Modify: `crates/leyline-cli/src/city.rs`
- Modify: `crates/leyline-city/src/notes.rs`, `crates/leyline-city/src/describe.rs`
- Modify: `crates/leyline-cli/tests/city.rs`, `crates/leyline-cli/tests/city_corpus.rs`,
  `crates/leyline-city/tests/describe.rs`
- Modify: `docs/json.md` (the command line, the two options, the note, the failure)

**Interfaces:**
- Consumes: `code_paths`, `Sources`, `code_bytes`.
- Produces, in `main.rs`: `--no-code` (a flag) and `--code-limit <BYTES>` (a whole
  number of 1 or more, default 2000000); the two conflict.
- Produces, in `city.rs`:
  `pub struct Wanted<'a> { pub path: Option<&'a str>, pub out: Option<&'a Path>, pub as_json: bool, pub deps: Option<&'a DepsArgs>, pub code_limit: Option<u64> }`
  (`code_limit` `None` for `--no-code`) and
  `pub fn run(env: &mut Env, a: &str, b: &str, wanted: &Wanted) -> Result<String, Failure>`.
- Produces, in `notes.rs`: `pub(crate) fn notes(reach: Option<&DescribedReach>, code: bool) -> Vec<String>`;
  with `code` false the last note is `The code was left out (--no-code).`

**The rules:**
- A file's bytes are `env.repo.read_blob(&blob)`, `blob` being that of a `DefAt` of the
  file at that end (`found.defs_a`, `found.defs_b`). This serves a commit, the working
  folder, and a held or broken file alike (call 8).
- After `describe`, when `code_bytes` is over the limit the command fails before
  anything is written, `--json` included, with
  `the code of this change is <N> bytes, over the limit of <LIMIT>: --code-limit BYTES allows more, --no-code leaves the code out`.

- [ ] **Step 1: Write the failing tests.** In `crates/leyline-cli/tests/city.rs`, on the
  history that file already makes:
  - `the_code_of_each_change_is_carried`: `code` is as long as `changes`; for one item
    of each kind the history holds, the lines with `b` joined equal the definition's
    text in the file the test committed at the second commit, and those with `a` at the
    first.
  - `no_code_leaves_the_code_out`: with `--no-code` the JSON has no key `code`, its
    `notes` end with `The code was left out (--no-code).`, and with `code` and that note
    taken out the two descriptions are equal. `city.html` written with `--no-code` holds
    no line of a body the history holds.
  - `over_the_limit_fails_and_writes_nothing`: `--code-limit 1` fails, stderr holds the
    message with the size and both options, and no `city` directory exists; with
    `--json` stdout is empty.
  - `no_code_and_a_limit_conflict`.
  - `the_folder_s_code_is_what_was_read` (review focus 5): an edited file gives the
    edited lines at `b`; a held file's definition gives the last commit's text.
  - `bytes_that_are_not_text_are_replaced` (review focus 2): a changed definition with
    the byte `0xff` in a string; the line holds U+FFFD and the command succeeds.
  - `the_folder_adds_its_three_keys`: its count of keys rises by one (`code`).
  In `crates/leyline-city/tests/describe.rs`: `the_note_of_code_left_out` (with and
  without a reach, the note is last; with sources there is none).
  In `crates/leyline-cli/tests/city_corpus.rs`, ignored as its neighbours are, on httpx
  between the two tags the file already uses:
  - `the_code_is_what_the_files_hold_on_httpx` (judgments 1 and 2): for every item, the
    expected own text is made in the test from `defs --json` at that revision (start and
    end byte, start and end line, parent) and the bytes `git show REV:PATH` gives, by
    the rules of Task 1; the lines with `b` joined equal it at `B`, those with `a` at
    `A`; an item that is `moved` or `reordered` has no line with `a`.
  - `no_code_holds_no_source_on_httpx` (judgment 4): as `no_code_leaves_the_code_out`.

- [ ] **Step 2: Run them and see them fail.**
  Run: `cargo test --offline -p sorcerer-leyline --test city`
  Expected: the new tests fail (no `code`; unknown options).

- [ ] **Step 3: Make them pass.** Keep `run` at 100 lines or fewer: the reading of the
  sources and the writing of the two files are functions of their own.

- [ ] **Step 4: Run the two corpus tests.**
  Run: `cargo test --offline --release -p sorcerer-leyline --test city_corpus -- --ignored on_httpx`
  Expected: PASS. A failure that shows the rules of Task 1 wrong on real code is
  reported, not worked around.

- [ ] **Step 5: `docs/json.md`:** the heading's command line, the two options, the
  failure, the note in "The notes".

- [ ] **Step 6: Run the gates, then commit.**
  Subject: `city: the code is read, can be left out, and has a limit`

### Task 4: The description says who uses a cause directly

**Files:**
- Modify: `crates/leyline-city/src/lib.rs`, `crates/leyline-city/src/describe.rs`
- Modify: `crates/leyline-cli/src/city.rs` (`reach_of`)
- Modify: `crates/leyline-city/tests/describe.rs`, `crates/leyline-city/tests/common/mod.rs`,
  `crates/leyline-cli/tests/city.rs`
- Modify: `docs/json.md` (part "Reach")

**Interfaces:**
- Produces, in `lib.rs`: `pub struct User { pub address: String, pub direct: bool }`;
  `Reach.causes` becomes `Vec<(String, Vec<User>)>`.
- Produces, in `describe.rs`: `ReachCause` gains, after `definitions`,
  `pub direct: Vec<String>` (those of `definitions` that use the cause themselves, in
  the same order) and `pub direct_elsewhere: u32` (the direct users that are not kept).
  A cause is listed when `definitions` is not empty or `direct_elsewhere` is over 0
  (call 6).
- `reach_of` keeps `Affected.direct` for each definition under a cause.

- [ ] **Step 1: Write the failing tests.** In `tests/describe.rs`:
  - `direct_users_are_named`: a cause with users `x` (direct), `y` (not), `z` (direct),
    all drawn: `definitions == [x, y, z]`, `direct == [x, z]`, `direct_elsewhere == 0`.
  - `direct_users_outside_the_path_are_counted`: with `within`, `z` not drawn:
    `direct == [x]`, `direct_elsewhere == 1`; `elsewhere` and `total` as before.
  - `a_cause_with_only_direct_users_elsewhere_is_listed`: `definitions == []`,
    `direct == []`, `direct_elsewhere == 2`; a cause whose only users are not direct and
    not drawn is still left out.
  - `the_sentences_do_not_move`: the sentences of that description equal those made
    before this task for the same input (they count `total` and `elsewhere`).
  In `crates/leyline-cli/tests/city.rs`, in the tests that run with the fake indexer:
  `direct_users_come_from_diff`: for each cause, `direct` equals the addresses `diff
  --json` marks `direct` under that cause.

- [ ] **Step 2: Run them and see them fail.**
  Run: `cargo test --offline -p sorcerer-leyline-city --test describe`
  Expected: does not compile (`User` unknown).

- [ ] **Step 3: Make them pass.**

- [ ] **Step 4: `docs/json.md`:** `direct` and `direct_elsewhere` under `causes`, and the
  sentence "A cause with none kept is left out" reworded to the rule above.

- [ ] **Step 5: Run the gates, then commit.**
  Subject: `city: the description names the direct users of a cause`

### Task 5: The page shows the code

**Files:**
- Modify: `crates/leyline-city/src/page.html`
- Modify: `crates/leyline-city/tests/page.rs`, `crates/leyline-city/tests/page_script.js`,
  `crates/leyline-city/tests/page_script.rs`

**Interfaces:**
- Consumes: `description.code` (Tasks 1 and 2).
- Produces, in the page: inside `#selection`, after its lines, `<div id="code">`: one
  `div.row` for each line shown, holding `span.no` (the line's `b`, else its `a`),
  `span.sign` (`+` for `added`, `-` for `removed`, else empty) and `span.text`; a row of
  an added line has the class `added`, of a removed line `removed`. In place of each
  fold, one `button.fold` whose text is the number of lines folded and ` lines not
  shown`. When the description has `code` and the thing chosen has none,
  `<p id="no-code">` with the label of call 7 and no `#code`.
- Produces, in the harness: the step `select` records for each thing `code` (each row as
  `[no, sign, text]`, a fold as `["fold", text]`) and `no_code` (the label or null); a
  new step `unfold` chooses the first thing whose code has a fold, clicks the fold, and
  records the rows before and after.

**The rules:**
- A thing's code is `code[i]` for its item `i`. An outline of where a definition was
  shows the code of the item it belongs to. A thing with no item has no code.
- Folds are closed each time a thing is chosen. Choosing a fold opens all of them
  (call 9).
- `#code` scrolls by itself, both ways, with a height limit, in the page's fixed-width
  face; a line is not wrapped. `#scroll` keeps a height of its own, so the list is
  never pushed off the panel. Added and removed rows use the colours the page already
  has for added and removed things, beside the sign.
- With no `code` in the description, the page is as it is today.

- [ ] **Step 1: Write the failing tests.** New functions that `check` calls, and new
  tests, in `page_script.rs`; fixtures with sources by the helper of Task 1:
  - `check_code`: for every present thing with an item, the rows are the entry's lines
    outside its folds, in order, with the number, sign and text above, and each fold's
    button says its count; for a thing without an item, `no_code` is the label.
  - `a_changed_building_shows_its_code`: on the `SHOP` fixture with a changed body, the
    rows of `shop.py:Shop.open` are `["4", "", "    def open(self):"]`,
    `["5", "-", "        return 1"]`, `["5", "+", "        return 7"]`.
  - `a_fold_opens_to_every_line`: a definition of 200 lines: before, 50 rows and one
    fold `150 lines not shown`; after the click, 200 rows and no fold.
  - `code_is_shown_as_text` (review focus 4): a line holding `<b>&"` and the text that
    closes a `script` element reaches its row character for character.
  - `no_code_no_label`: a page whose description has no `code` has no `#code` and no
    `#no-code` for any thing.
  In `page.rs`, on the template's text: `the_code_scrolls_by_itself` (the style gives
  `#code` an `overflow` of `auto` and a `max-height`, and `#scroll` a `min-height`);
  `the_label_of_no_code_is_the_page_s_only_new_sentence` (the label of call 7 is in the
  template once).

- [ ] **Step 2: Run them and see them fail.**
  Run: `cargo test --offline -p sorcerer-leyline-city --test page --test page_script`
  Expected: the new tests fail (no `code` in the report).

- [ ] **Step 3: Make them pass.**

- [ ] **Step 4: Run the gates, then commit.** Say in the report what of the layout could
  not be checked without a browser.
  Subject: `city: choosing a changed definition shows its code`

### Task 6: The page goes to a direct user and back

**Files:**
- Modify: `crates/leyline-city/src/page.html`
- Modify: `crates/leyline-city/tests/page_script.js`, `crates/leyline-city/tests/page_script.rs`

**Interfaces:**
- Consumes: `reach.causes[].direct`, `direct_elsewhere` (Task 4); `choose`,
  `bringToMiddle`, `presentAt` of the page.
- Produces, in the page: in `#selection`, for a present thing that is a cause with
  direct users: `<h3 id="users-title">used directly by</h3>`, `<ul id="users">` with one
  `button.user` for each address of `direct`, and, when `direct_elsewhere` is over 0, a
  line `span#users-elsewhere` with the number and ` more are not drawn`. After a user
  was chosen from that list, `#selection` of the user starts with `button#back`, whose
  text is `back to ` and the address it came from.
- Produces, in the harness: a step `users` that, for the first cause with a direct user,
  chooses the cause, records the list, clicks the first user, records what is selected,
  the middle of the view and the back button, clicks back, and records what is selected.

**The rules:**
- Choosing a user selects it and brings it to the middle, as choosing an entry of the
  list does. Back selects the cause again and brings it to the middle.
- Any other choice, on the map, in the list or by Escape, forgets where to go back to.
- The line `reaches N` is written only when N is over 0.
- Without a reach, and for a thing that is no cause, nothing of this is drawn.

- [ ] **Step 1: Write the failing tests** in `page_script.rs`, on a fixture with a reach
  whose cause has two direct users drawn, one user that is not direct, and
  `direct_elsewhere` 2:
  - `a_cause_lists_its_direct_users`: the list is the two addresses in the description's
    order; the line says `2 more are not drawn`; the user that is not direct is not in
    the list.
  - `to_a_user_and_back`: after the click the user is selected and the back button reads
    `back to ` and the cause's address; after back the cause is selected and no back
    button is shown.
  - `another_choice_forgets_the_way_back`: after going to a user, a click on another
    entry of the list shows no back button.
  - `a_cause_with_users_only_elsewhere`: no list, the line of the count, and no line
    `reaches 0`.
  - `check_users`, called from `check`: on every page run, each cause's list equals
    `direct`.

- [ ] **Step 2: Run them and see them fail.**
  Run: `cargo test --offline -p sorcerer-leyline-city --test page_script`
  Expected: the new tests fail (no `users` in the report).

- [ ] **Step 3: Make them pass.**

- [ ] **Step 4: Run the gates, then commit.**
  Subject: `city: from a changed definition to its direct users and back`

### Task 7: The judgments on real history (the controller's)

No builder. A fault found here goes back to a builder as a fix.

- [ ] Run the ignored corpus tests of the city, the two of Task 3 among them, and the
  real indexer once on httpx with `--deps`: each cause's `direct` equals what
  `diff --json` marks. (Judgments 1, 2, 4.)
- [ ] Run httpx twice and with one thread: the same bytes. (Judgment 3.)
- [ ] Measure, on httpx between its two tags, on this repository over 30 commits, and on
  Django between `5.1b1` and `5.1`: the items, the bytes of code carried, the lines of
  the longest and of the middle entry, the share of entries folded, the page's size, and
  on Django the time to first draw against the page with `--no-code`. Report them
  against the numbers of call 5. (Judgment 5.)
- [ ] Open the three pages of the first city in a browser at 800 by 600 and 1200 by 800,
  light and dark: the code, a fold, a long line, the list still in reach, a user and
  back. (Judgment 6 by eye.)
- [ ] Send the three pages to the owner. (Judgment 7 is theirs.)
- [ ] Revise `docs/demo.md` for the beat that reads code, and send it; it is committed
  only on the owner's word.
- [ ] Write `docs/plans/2026-12-17-reading-code-in-the-city-outcome.md`, with every
  ruling and each of the plan's calls for the owner to confirm, and the lines of
  `docs/decisions.md`.
