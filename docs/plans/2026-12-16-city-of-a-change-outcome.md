# The city of a change: outcome

What was built from `2026-12-16-city-of-a-change.md`, how it was judged, what the build
decided on the owner's behalf, and what waits for the owner. Branch `city-of-a-change`,
16 December 2026; the code measured is commit `c6a8294`. The design is
`docs/design/2026-12-09-city-of-a-change.md`; judgment and decision numbers below are
its, and "call" numbers are the plan's.

**Judgments 1, 2, 3, 5 and 6 are met.** Judgments 4 and 7 are the owner's and are open:
three real changes to open, and the sentences of one of them to put before someone who
does not program.

**No automated test runs the page's script.** Its tests read the page as text. The
drawing was checked by opening real pages in a browser, and that look found the one
serious defect of the build after every gate and a review of the diff had passed it
(see "What the build found").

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
   wrong: see "For the owner".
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
15. No test that runs the page's script is added on this branch.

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

- **Judgment 4.** Three pages to open: httpx from `0.27.0` to `0.28.1` with `--deps`;
  this branch against the commit it started from; a clone of httpx with an edit in its
  working folder, with `--deps`. Does each read as what happened?
- **Judgment 7.** The sentences of one real change, for someone who does not program.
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
- **A test that runs the page.** The whole-branch review recommends, as the first
  follow-up, an ignored test that runs the page's script under `node` with stand-ins
  for the browser and skips where `node` is absent, as the indexer tests skip. It
  installs nothing. Without it the next change to the page can throw at its first
  frame and pass every gate, as one did here.
- **`city WORKTREE HEAD`** fails with the message `changed` gives, which names
  "changed and diff" and not `city`. Changing it changes an existing command's stderr.
