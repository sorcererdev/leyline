# The city page, four points of polish: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The city page names its revisions as the command was given them, shows file names from afar, says what may be missing in plain words made by the engine, and keeps its sentences on screen.

**Architecture:** The description gains three keys (`from_given`, `to_given`, `notes`), made in the `sorcerer-leyline-city` crate beside the sentences. The page stops composing lines of its own: it prints the notes as they come. Two changes are the page's alone: a block's name at every zoom level, with a label at the pointer, and a panel whose head does not scroll.

**Tech stack:** Rust (`crates/leyline-city`, `crates/leyline-cli`), one HTML page with its script (`crates/leyline-city/src/page.html`), the page-script test under `node` (`crates/leyline-city/tests/page_script.{js,rs}`). Nothing new is installed.

**Spec:** `docs/design/2026-12-17-city-page-polish.md`, which amends `docs/design/2026-12-09-city-of-a-change.md`.

## Calls of this plan

Decided here where the design left room or where reading the code changed the picture. Each is the owner's to confirm.

1. **Three lines of the design's table are left out, not reworded.** The sentences already say them in plain words: `files not known` is the sentence "For K files the engine cannot tell what uses them."; `cannot speak for` is "For S definitions edited here the engine cannot tell what they now use."; the status line is the first two sentences (files not read, files with a syntax error). Rewording them would say each twice.
2. **The status line goes altogether,** `complete` and `not complete` alike, with its element.
3. **"What this change reaches was not asked for (--deps)." becomes a note,** the only one when the reach was not asked. Its wording is unchanged. The page then writes no line of its own.
4. **`from_given` and `to_given` are the two words the command's `run` is given,** so `city WORKTREE` reads `HEAD .. WORKTREE`.
5. **`version` stays 1.** The reference says keys may be added.
6. **A language whose half was had with nothing unsettled has no note.**

## Global constraints

- No behaviour changes but what this plan names. Every other key of the description, every sentence, every place and size is byte for byte what it was.
- The four gates pass after every task: `cargo fmt --all --check`; `cargo clippy --offline --workspace --all-targets -- -D warnings`; `scripts/check-language-neutral.sh`; `cargo test --offline --workspace --no-fail-fast` with `LEYLINE_REQUIRE_TOOLS=1`. Before this plan: 1,849 passed, 0 failed, 60 ignored.
- Cargo runs with `CARGO_TARGET_DIR` set to the main checkout's `target` directory. Nothing is built into the worktree's own `target/`.
- No language's name in any file under `crates/*/src` but the lang crate's `registry.rs`, and no literal there that stands for one language's convention. A note takes its language's name from the data.
- The page sets text with `textContent` only, never `innerHTML`, and names no other origin. A name, an address or a reason may hold `<`, `>`, `&`, quotes or the text that closes a `script` element, and is shown as text.
- No test and no builder runs `npm`, `npx`, an installer, `setup` or the real indexer. Nothing is fetched.
- Builders never use `git stash`, `git reset`, `git checkout` of another branch or `git clean`.
- Every commit is signed off (`git commit -s`) and keeps the co-author trailer its session gives.
- No personal name in any file. No path, name or commit id of a private project.
- Doc comments in plain words. No function longer than 100 lines is added.

## Review focus

Each is pinned by a test in the task named.

1. **A name that could break the page, in the two new places it is shown.** The pointer's label over a definition whose name holds `</script><script>`, and a note whose `reason` holds `<b>` and `&`: both shown as text. Task 3 (the label, on the page that tries to close its element) and Task 2 (the note).
2. **What was given is not always a tag.** `HEAD~1`, a full id of 40 characters, `WORKTREE`: the first shown whole, the second by its first 12 characters, the third as given. Tasks 1 and 2.
3. **A note with nothing to say.** A count of 0, a language with no numbers, a reach not asked, a reach with every language settled: the right notes and no others, and no heading over an empty list. Tasks 1 and 2.
4. **The label left showing.** After the pointer leaves the map, when a drag starts, on the wheel, and over empty ground, the label is hidden. Task 3.
5. **A far view crowded or slow.** Only a block at least 15 pixels tall whose name fits is named, and only when in view. Task 3 pins the rule; the measure on Django is the controller's in Task 4.

---

### Task 1: The description holds the given names and the notes

**Files:**
- Modify: `crates/leyline-city/src/lib.rs` (`Input`), `crates/leyline-city/src/describe.rs` (`Description`, `describe`)
- Create: `crates/leyline-city/src/notes.rs`
- Modify: `crates/leyline-cli/src/city.rs` (where `city::Input` is built)
- Modify: `docs/json.md` (the section of `leyline city`)
- Test: `crates/leyline-city/tests/describe.rs`, `crates/leyline-city/tests/common/mod.rs` (the `input` helper), `crates/leyline-cli/tests/city.rs`

**Interfaces:**
- Produces, in `Input`, after `to`: `pub from_given: String`, `pub to_given: String` ("the two revisions as the command was given them").
- Produces, in `Description`: `pub from_given: String` and `pub to_given: String` after `to`; `pub notes: Vec<String>` after `sentences`. The keys are written in that order.
- Produces: `pub(crate) fn notes(reach: Option<&DescribedReach>) -> Vec<String>` in `notes.rs`.

**The notes, in this order, each only when it applies. Where a count is 1 the wording in brackets is used.**

1. With no reach (`None`): the one note `What this change reaches was not asked for (--deps).` and nothing else.
2. For each entry of `reach.languages`, in its order, `L` its `language`:
   - `status` is `ok`, and `names` is `N` and `unresolved` is `U` above 0: `L: U of N names could not be followed to a definition here. A use made through one of them is not counted.` With `U` of 0, or either number absent: no note.
   - `status` is `head`: `L: uses are followed as they stood at the last commit, not in the edited files.`
   - any other `status`: `L: what uses these files is not known (R).`, `R` the `reason`, or the `status` when there is no reason.
3. When `reach.inputs_changed` has `K` paths above 0: `K files the indexer reads were edited, so names it settles may have moved.` (`1 file the indexer reads was edited, so names it settles may have moved.`)

- [ ] **Step 1: Write the failing tests** in `crates/leyline-city/tests/describe.rs`. The `input` helper of `tests/common/mod.rs` sets `from_given` to `"a-name"` and `to_given` to `"b-name"`.
  - `the_given_names_are_carried`: `describe` of an input whose given names are `v1` and `HEAD~1` has `from_given == "v1"`, `to_given == "HEAD~1"`, and `from`, `to` unchanged.
  - `the_keys_are_in_their_order`: in the serialized description, `from_given` and `to_given` come after `to` and before `within`; `notes` comes after `sentences` and before `counts`.
  - `no_reach_one_note`: `notes == ["What this change reaches was not asked for (--deps)."]`.
  - `the_notes_of_a_reach`: languages `py` (`ok`, 24744 names, 4996 unresolved), `hs` (`none`, reason `no indexer for this language`), and 2 paths in `inputs_changed`. `notes` equals exactly, in order: `py: 4996 of 24744 names could not be followed to a definition here. A use made through one of them is not counted.`; `hs: what uses these files is not known (no indexer for this language).`; `2 files the indexer reads were edited, so names it settles may have moved.`
  - `one_file_the_indexer_reads`: with 1 path, the note in its singular wording.
  - `a_language_at_head`: `status` `head` gives `py: uses are followed as they stood at the last commit, not in the edited files.`
  - `a_status_with_no_reason_is_named`: `status` `failed`, no reason: `py: what uses these files is not known (failed).`
  - `nothing_to_say_no_note`: a reach whose one language is `ok` with 0 unresolved, a second `ok` with no numbers, `not_known` of 3 paths, `cannot_speak_for` of 2, `inputs_changed` empty: `notes` is empty.
  - `every_number_in_a_note_is_a_count`: with the helper `numbers` already in the file, each number of each note of `the_notes_of_a_reach` is `unresolved`, `names` or the length of `inputs_changed`.
  - `a_reason_is_kept_as_it_is`: a reason of `<b>no & "half"</b>` appears in its note character for character.
- [ ] **Step 2: Run them; they fail to compile** (`from_given`, `notes` unknown).
- [ ] **Step 3: Implement.** The fields; `notes.rs` with `notes` and private helpers below it; `describe` fills `notes: notes(reach.as_ref())` and copies the given names. In `city.rs`, `from_given: a.to_string()`, `to_given: b.to_string()`.
- [ ] **Step 4: In `crates/leyline-cli/tests/city.rs`,** `the_description_says_what_was_given`: `city HEAD~1 HEAD --json` has `from_given` of `HEAD~1` and `to_given` of `HEAD`, and `from` and `to` the full ids as before; at the working folder `to_given` is `WORKTREE`. A test there that lists the description's keys is brought up to date.
- [ ] **Step 5: `docs/json.md`.** The three keys in the list of the description's keys, in their places. A part "The notes", after "The sentences", with the wording above and the sentence "No note is written by the page." The example description, if it shows these places, is brought up to date.
- [ ] **Step 6: The gates.** Commit: `city: the description holds what was given and the notes`

### Task 2: The page prints the heading, the notes and a head that stays

**Files:**
- Modify: `crates/leyline-city/src/page.html`
- Test: `crates/leyline-city/tests/page.rs`, `crates/leyline-city/tests/page_script.js`, `crates/leyline-city/tests/page_script.rs`

**Interfaces:**
- Consumes: `from_given`, `to_given`, `notes` of the description (Task 1).
- Produces, in the page's markup: `<header id="head">` holding `#title` and `#sentences`, the first thing in `#panel` and outside `#scroll`; `<h2 id="notes-title" hidden>What may be missing</h2>` and `<ul class="plain" id="notes">` where the heading "reach" and `#reach` were. `#status` and `#reach` are gone, with the script's `HEAD_LINE` and `NO_REACH`.
- Produces, in the harness's report under `boot`: `notes` (the text of each child of `notes`) and `notes_title_hidden`; `status` and `reach` are gone.

**What the page does:**
- The heading and the tab's title are `short(from_given) .. short(to_given)`, `short` being the rule the page has: 40 hexadecimal characters by their first 12, anything else whole.
- Each note is one `li` whose text is the note. `#notes-title` is shown only when there is at least one.
- `#head` does not scroll with the list: `flex: none`, at most two fifths of the panel's height, scrolling within itself beyond.

- [ ] **Step 1: Write the failing tests.**
  - `page_script.rs`, in `check`, for every page: `title` equals the given names by the rule above, worked out in the test from the description; `notes` equals the description's `notes`; `notes_title_hidden` is true exactly when `notes` is empty. The assertions on `reach` lines go.
  - `page_script.rs`, `the_heading_shortens_a_full_id`: a page whose `from_given` is 40 characters of `a` and whose `to_given` is `HEAD~1` has the title of 12 characters of `a`, ` .. `, `HEAD~1`.
  - `page_script.rs`, in `the_script_runs_with_a_reach`: the language with no indexer has the reason `<b>no & "half"</b>`; the page's note holds it character for character, and the run does not throw.
  - `page.rs`, `the_sentences_are_outside_what_scrolls`: in the template's text (the page before a description is put in), `id="head"` comes before `id="sentences"`, which comes before `id="scroll"`; the element `head` is closed before `id="scroll"`; the style sheet has a rule for `#head` with `flex: none`.
  - `page.rs`, `the_page_writes_no_line_of_its_own`: the template's text holds none of `not settled`, `files not known`, `cannot speak for`, `inputs changed`, `not complete`, `was not asked for`.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Change the page and the harness.**
- [ ] **Step 4: The gates.** Commit: `city: the page shows what was given, the engine's notes, and a head that stays`

### Task 3: File names from afar, and a label at the pointer

**Files:**
- Modify: `crates/leyline-city/src/page.html`
- Test: `crates/leyline-city/tests/page_script.js`, `crates/leyline-city/tests/page_script.rs`, `crates/leyline-city/tests/page.rs`

**Interfaces:**
- Produces, in the markup: `<div id="hover" hidden></div>` inside `#map`.
- Produces, in the harness: the context's stand-in keeps the text of each `fillText`; each entry of `levels` gains `texts`, the texts drawn since the click before it; each entry of `list_clicks` gains `hover` (`hidden`, `text`), read after a `pointermove` with no button at the same middle point as `map_click`, and `hover_hidden_after_leave`, read after a `pointerleave` on the canvas.

**What the page does:**
- `blockLabel` is called at every zoom level. Its rule is unchanged: the block is at least 15 pixels tall, and `label` draws the name whole or shortened when at least three characters fit, and not over a label already drawn.
- With no drag under way, a `pointermove` over a thing shows `#hover` beside the pointer, its text the block's `path` or the building's `address`, kept inside the map's box. Over empty ground it is hidden. It is hidden on `pointerleave`, when a drag starts, and on `wheel`.

- [ ] **Step 1: Write the failing tests** in `page_script.rs`.
  - `a_large_block_is_named_at_the_far_view`: one file `src/big.py` of 400 definitions with one of them changed. Some entry of `levels` whose `drawn.level` is `blocks` has `big.py` among its `texts`.
  - In `check`, for every page: every text of every entry of `levels` whose level is `blocks` is the last part of a district's path or of a block's path, or a start of one of them of at least three characters followed by the page's ellipsis.
  - In `check`, for every entry of `list_clicks`: when `map_click` is the address `A`, `hover.hidden` is false and `hover.text` is the path of the block whose address is `A`, or `A` itself for a building; when `map_click` is null, `hover.hidden` is true. `hover_hidden_after_leave` is true.
  - `the_script_reads_a_description_that_tries_to_close_its_element` already runs `check`, so the label is held to those names.
  - `page.rs`, `the_label_is_text`: the page's text holds `id="hover"`, and `the_page_never_sets_inner_html` still passes.
- [ ] **Step 2: Run them; they fail** (no name at the far view, no `hover`).
- [ ] **Step 3: Change the page and the harness.**
- [ ] **Step 4: The gates.** Commit: `city: a block is named at every zoom, and the pointer names what it is over`

### Task 4: The judgments on real pages (the controller's)

No product code. What is wrong goes back to a builder with the case.

- [ ] **The city's judgments on real history,** each run locally as CI's corpus job runs it: `the_map_holds_what_changed_lists` (httpx and this repository; the same bytes twice), and `what_is_lit_is_what_diff_lists_on_httpx` with the real indexer.
- [ ] **Django from `5.1b1` to `5.1`:** the report `the_time_and_the_size_on_the_largest_corpus_at_hand`, and the page opened in a browser: `firstDrawMs` against the 68 ms of the build, and whether dragging and zooming stall at the far view now that it draws names.
- [ ] **The three real pages made again** (httpx `0.27.0` to `0.28.1` with `--deps`; this branch against where it started; a clone of httpx with an edit, with `--deps`) and opened in a browser at 800 by 600 and at 1200 by 800, light and dark: the heading; names at the far view; the label at the pointer and its going away; the notes against the description; the sentences still on screen after a choice from the list and from the map.
- [ ] **The pages are sent to the owner.**
- [ ] **The outcome** is written in `docs/plans/2026-12-17-city-page-polish-outcome.md`: what changed, the numbers, the calls of this plan and every ruling of the build. `docs/decisions.md` gains its lines, and the outcome of the city has its "What is left" brought up to date (the page's own lines are now the engine's).
