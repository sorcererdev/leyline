# The city of a change: outcome

What was built from `2026-12-16-city-of-a-change.md`, how it was judged, what the build
decided on the owner's behalf, and what waits for the owner. Branch `city-of-a-change`,
16 December 2026; the code measured is commit `c6a8294`. The design is
`docs/design/2026-12-09-city-of-a-change.md`; judgment and decision numbers below are
its, and "call" numbers are the plan's.

**Judgments 1, 2, 3, 5 and 6 are met, and so is judgment 4:** on 17 December 2026 the
owner opened the three real changes and answered that each reads as what happened.
Judgment 7 is the owner's and is open: the sentences of one real change, to put before
someone who does not program.

**A test now runs the page's script, added after the build at the owner's word** (see
"The test that runs the page's script"). During the build there was none: the page's
tests read it as text, the drawing was checked by opening real pages in a browser, and
that look found the one serious defect of the build after every gate and a review of
the diff had passed it (see "What the build found"). The test proves the script runs
and answers; it does not prove what is drawn, which is still looked at in a browser.

## What is built

- **`leyline city [A B|WORKTREE [PATH]] [--deps] [--indexer-budget SECONDS] [--out DIR]
  [--json]`.** With no revision it reads from `HEAD` to the working folder. It writes
  `city.html` and `city.json` in the directory `city` beside the store (in an ordinary
  repository, `.git/leyline/city/`), or in `--out DIR`, and says so in two lines. With
  `--json` it writes the description on stdout and no file.
- **The description** holds what `changed A B` lists, and a map of it: every file of `B`
  under the path is a block, every other definition a building or a lot, each with its
  place, its size and the change it carries. What `A` had and `B` has not is drawn as
  an outline at its old place: removed, or moved and joined to where it is now. The
  description also holds the counts by kind and the change told in fixed sentences.
- **The page** carries the description and draws it on a canvas, with a panel beside
  it: the sentences, a legend with counts, what the change reaches, and the list of
  changes. It names no other origin and runs from its one file. Four levels of zoom
  (blocks; buildings; file names; definition names), a click selects the innermost
  thing, a click in the list centres it, light and dark follow the browser.
- **With `--deps`**, what uses what changed is asked as `diff` asks it and lit on the
  map: everything reached when nothing is chosen, and what one cause reaches when it is
  chosen. A file of which the engine cannot tell what uses it is hatched and counted.
  A half that cannot be had fails the command before anything is written.
- **A new crate, `crates/leyline-city`**, takes plain data and knows nothing of git or
  the store (call 1). `changed` and `diff` give the command their answers without
  printing; their own output, stderr and exit codes are as they were.
- **The reference** is the section of `leyline city` in `docs/json.md`.

## How it was judged

On the release build of `c6a8294`, on the machine the build ran on.

1. **The map holds what `changed` lists: met.** `the_map_holds_what_changed_lists`
   (in CI's corpus job). Every item is carried by exactly one thing at its address,
   with the same kind, and nothing else carries a change.

   | | Items | Blocks | Buildings |
   |---|---|---|---|
   | httpx, `0.27.0` to `0.28.1` | 267 | 61 | 1,317 |
   | this repository, the 30 commits before the pinned one | 898 | 277 | 4,867 |

   The same test checks that no two things that stand in the same thing overlap.
2. **The same bytes: met.** The same test: the description is byte for byte the same
   run twice and with one thread, on both histories.
3. **Django, `5.1b1` to `5.1`: met.** 142 items in 2,789 files; 2,789 blocks and 38,236
   buildings.

   | | |
   |---|---|
   | `city 5.1b1 5.1 --out`, the history already indexed | 2.9 s (`changed` alone: 3.6 s) |
   | `city.html` | 10.4 MB |
   | `city.json` | 15.4 MB |
   | First draw | 68 ms |
   | A frame at the far view (2,789 blocks) | 3.3 ms median, 7.6 ms at most |
   | A frame at building level (up to 1,107 buildings in view) | 1 ms median, 2 ms at most |
   | A frame at file-name level | 0.9 ms median, 3.1 ms at most |

   Dragging and zooming did not stall at any level. How the frames were timed: the
   time the page's script spends in each frame, in the desktop browser pane at
   1440 by 900, the page served from this machine (the pane does not open a file
   directly). The time the browser takes to paint is not in these numbers. The level
   of definition names was looked at on httpx, not timed on Django. Indexing Django's
   history into an empty store, which the first run on a repository pays once, is not
   part of the number above; it took several minutes.
4. **Three real changes, read by the owner: open.**
5. **What is lit is what `diff` lists: met.** `what_is_lit_is_what_diff_lists_on_httpx`
   with the real indexer (not in CI: it needs two indexer runs). On httpx `0.27.0` to
   `0.28.1`: 49 causes, 4 unattributed, 583 definitions reached, each a present thing
   of the map; the lists equal `diff --deps`'s. In a scratch clone of httpx with one
   file added in a language that has no indexer: its block is hatched, its entry in the
   list reads "reach not known", the panel says "no indexer for this language" and
   "files not known: 1", and the sentences say "For 1 file the engine cannot tell what
   uses it."
6. **Every number in the sentences is counted again from `changed`: met, with one
   number taken on trust.** The test states the wording on its own and compares. The T
   of "in F of T files" cannot be counted again from `changed`, which states no count
   of files read; the test checks only that it is no smaller than F.
7. **The sentences, read by someone who does not program: open.**

Also run at `c6a8294`, all passing: the four gates (the suite: 1,843 passed, 0 failed,
60 ignored), and every step of CI's corpus job locally, with the real indexer where
the job uses it.

## What the build found

- **A page that threw on its first frame passed the gates and a review.** A fix round
  added a function with the name of a variable the script already had. `node --check`,
  the text tests and a reviewer reading the diff all passed it; opening the page showed
  an empty list and no map labels. The builder then ran the script under `node` with
  stand-ins for the browser, in a scratch directory, to prove the fix.
- **An escape was lost three times in transit.** The page writes a less-than sign
  inside the description as six characters (a backslash, `u`, `003c`). Those six
  characters are decoded to a bare less-than sign when they pass through a tool's
  arguments, so the plan, a code comment and the reference each came to say "written
  as `<`". All three are corrected, and checked by their bytes.
- **The whole-branch review found one thing to fix before merge.** With `--deps` on a
  repository where no language has an indexer, the sentences said "The engine found no
  other definition that uses what changed." though the engine had not looked. The plan's
  wording had not considered the case. Fixed with no new wording (see the rulings).

## Rulings made in the build

Decisions taken on the owner's behalf, in the order they were made, each with what it
costs if wrong.

1. A block's `language` is looked up when the description is made; the layout's types
   are not widened. If wrong: one field.
2. The description is carried in the page as the text of
   `<script type="application/json" id="city-description">`, which the plan left
   unnamed. If wrong: one id.
3. The design and the plan were committed on the branch from copies; the untracked
   copies in the main checkout are moved aside at merge.
4. The escape for a less-than sign is the six characters above; the plan's text was a
   slip. If wrong: one function.
5. **The page's tests are text-only.** A test of its behaviour needs a browser or a
   script runner, which the suite and CI do not have and the plan does not add. If
   wrong: see "For the owner". Superseded after the build by the test below.
6. **At the far view, a block that holds something lit takes the lit colour,** when
   nothing in it changed. Without this the far view showed nothing of 242 reached
   definitions. This adds to call 11. If wrong: one branch of the drawing.
7. **A join is drawn in the second ink,** and in the text ink only for the selected
   thing. Twenty-six joins already tangled at middle zoom on httpx. This departs from
   call 12's table. If wrong: one colour.
8. The chips of the list are drawn by CSS, and the removed chip has its cross.
9. For one fix round a builder ran the page's script under `node`; nothing of that
   harness is in the repository.
10. The T of "in F of T files" is taken on trust in the corpus test (judgment 6).
11. The reference's smaller false statements were corrected in the same round as its
    larger ones, because the reference is a contract.
12. **The first sentence of the reach is written only when the dependency half was had
    for some language.** When it was had for none, that sentence and the one about what
    lies outside the path are left out; "For N files the engine cannot tell what uses
    them" is still said. If wrong: the owner wants a sentence of its own for "the
    engine could not look", and its wording is the owner's.
13. The fix wave after the whole-branch review carried that fix and four small ones
    (a lookup in the layout, a carriage return before the page's marker line, the
    command's help, line wrapping in the reference).
14. Left as they are, real and small: the two files are written one after the other,
    so a failure of the second can leave a new page beside an old description (the
    page carries its own description, so only `city.json` can be stale); the page's
    status line gives counts and names no file that could not be read; a definition
    the answer cannot speak for at the working folder has no mark of its own in the
    list, only on the map; and the smaller findings of the task reviews, each of which
    the whole-branch review read and let stand.
15. No test that runs the page's script is added on this branch. Superseded: the
    owner asked for it after the build, and it is on this branch.

## The test that runs the page's script

Added after the build, on the same branch (commits `22ef429` and `7622a94`), reviewed
as the tasks were, with one small round after the review.

- **What it is.** `crates/leyline-city/tests/page_script.js` is run by `node` with
  nothing installed. It takes a page on standard input, reads the description and the
  script out of it by the rule a browser ends a `script` element with, runs the script
  with stand-ins for the window, the document, the elements the markup names and the
  canvas, and writes what it saw. `crates/leyline-city/tests/page_script.rs` makes
  pages from inputs and compares what was seen with the description.
- **What it does to a page.** The first run and every timer and frame after it; a
  click on each zoom button through all four levels, and fit; `select` of every
  present thing; a click on every entry of the list, and a click on the map after
  each; Escape; a drag, a wheel, the dark setting, a resize. Anything thrown anywhere
  fails the test with the step, the message and the stack.
- **What it compares.** The hook's version; the sentences and the entries of the list
  against the description's; the counts drawn at fit against the description's blocks
  and buildings; what is lit for each cause and with nothing chosen against the reach;
  what a click in the list selects; that Escape clears a selection; that every colour
  the script asks of the style sheet is declared there, light and dark; that the page
  writes nothing to the console.
- **The pages.** The twelve inputs the layout's tests share; a reach between two
  revisions; a reach at the working folder; names that hold the text that would close
  the description's element.
- **It can fail.** Two tests plant a throw, in the first run and in a timer, and
  require the report to name it. Run on the httpx page made by the build that had the
  defect (`010abed`), it reports the first frame's error, "fitted is not a function";
  on four real pages of `c6a8294` it reports none.
- **When it runs.** With the rest of the suite, wherever `node` is on the `PATH`.
  Without `node` it says why and returns; with `LEYLINE_REQUIRE_TOOLS` set, as in CI's
  check job, it fails instead. This is the rule of the formatter tests. The proposal
  had said an ignored test; an ignored test would not run in the gates, which is where
  the defect passed. CI is not changed: its check job already runs the suite with that
  variable, on a runner that has `node`. That last is not yet seen on a runner.
- **What it does not prove.** Nothing is drawn: calls to the canvas are counted, not
  looked at, so a wrong colour, place or label passes. The style sheet is not applied.
  The width of text is a stand-in. Events do not bubble. The drag, the wheel, the dark
  setting and the resize are proved only not to throw. The wording of the panel's
  reach lines is not compared. A page is still opened in a browser before it is called
  done.
- **Rulings.** The test is not ignored, and it is on this branch (above). The
  builder's departures from its brief stand: the levels are checked going down and
  then going up, because the brief's rule could not hold over both; `DOMMatrix`, the
  console and the calls that cancel a timer or a frame are given as a browser gives
  them. Left as they are: the click on the map is held only to select nothing or a
  thing of the description; the stand-in for `ResizeObserver` gives no first
  observation.

After it, on the head of the branch: the four gates pass, the suite with
`LEYLINE_REQUIRE_TOOLS` set (1,849 passed, 0 failed, 60 ignored).

## What is left

- **A renamed file that lost members reads as a quiet change from afar.** At the far
  view the old place is a bare dashed outline whatever was removed in it. Zoomed in,
  and in the list, it is right.
- **The page's own lines are not in the description:** the head line, the status line,
  and "What this change reaches was not asked for". A later viewer fed by the
  description would not show them.
- **`city.json` is not compact:** 15 MB on Django, because it holds the bytes `--json`
  gives.
- **Not designed here,** as the design says: the map kept live as files are edited, the
  window of the editor, more than one change at a time.

## For the owner

- **Judgment 4: answered, yes to all three** (17 December 2026). The three pages
  opened: httpx from `0.27.0` to `0.28.1` with `--deps`; this branch against the commit
  it started from; a clone of httpx with an edit in its working folder, with `--deps`.
  The owner was asked whether each reads as what happened: the sentences, where the
  colour lies on the map, and what a click on an entry of the list goes to and lights.
- **Judgment 7: open.** The sentences of one real change, for someone who does not program.
  For httpx from `0.27.0` to `0.28.1`:

  > 267 definitions (functions, classes and the like) differ, in 45 of 61 files.
  > 54 were added, 42 were removed and 146 were changed.
  > 14 were moved or renamed with nothing else changed, 10 only had names updated and
  > 1 had its parts put in another order.
  > The folders with the most are httpx (152), tests (38) and tests/client (30).
  > 583 other definitions use what changed, directly or through others.

- **Two points of the plan's wording, found by the whole-branch review.** The T of "in
  F of T files" counts the paths at both revisions, so a renamed file counts twice.
  And one file gives "in 1 of 1 files".
- **Rulings 6, 7 and 12** change what a reader sees and are the owner's to confirm.
- **The test that runs the page** is done (above). Two things of it are the owner's
  to confirm: that it runs with the suite and is not ignored, and that CI's check job
  may now fail for want of `node` on its runner.
- **`city WORKTREE HEAD`** fails with the message `changed` gives, which names
  "changed and diff" and not `city`. Changing it changes an existing command's stderr.
