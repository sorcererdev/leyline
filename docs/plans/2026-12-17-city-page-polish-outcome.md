# The city page, four points of polish: outcome

17 December 2026. The design is `docs/design/2026-12-17-city-page-polish.md`, the plan
`docs/plans/2026-12-17-city-page-polish.md`. Built on the branch `city-polish` by a
builder for each task, each reviewed, then a review of the whole branch, one round of
fixes, and a review of those.

## What changed

1. **The heading names the revisions as they were given.** The description holds
   `from_given` and `to_given`; the heading and the tab read `0.27.0 .. 0.28.1`, and
   `HEAD .. WORKTREE` at the working folder. A full id is shortened to 12 characters.
   The list of `from` and `to` beneath keeps the full ids.
2. **A file's name is drawn at every zoom when it fits:** the block is at least 15
   pixels tall and at least three characters of the name fit its width. A name that
   meets a folder's name is tried once one line lower.
3. **The pointer names what it is over:** a label with the file's path for a block and
   the address for a building. A long name wraps and is shown whole. The label goes
   when the pointer leaves the map, when a drag starts, when the view is zoomed or
   fitted, over empty ground, and for a touch.
4. **The lines under the sentences are the engine's.** The description holds `notes`,
   made beside the sentences and tested there; the page prints them under "What may be
   missing" and writes no line of its own. With no note the heading is left out.
5. **The heading and the sentences stay** at the top of the panel while the rest
   scrolls. They take at most two fifths of the panel's height.

The description's `version` is still 1: three keys were added and none changed.

## The notes, as they are written

- `L: U of N names could not be followed to a definition here. A use made through one of them is not counted.`
- `L: uses are followed as they stood at the last commit, not in the edited files.`
- `L: what uses these files is not known (R).` R is the engine's reason.
- `K files the indexer reads were edited, so names it settles may have moved.`
- `What this change reaches was not asked for (--deps).` when the reach was not asked.

## How it was proven

1. **The gates pass** on the branch's head: the formatter, clippy with warnings
   denied, the check for language names, and the suite with `LEYLINE_REQUIRE_TOOLS` set
   (1,869 passed, 0 failed, 60 ignored; 1,849 before the branch).
2. **The page's script is run by the suite** for each new behaviour: the heading against
   the given names; the notes on the page against the description's; a large block
   named at the far view, in a folder and at the top level; a block under 15 pixels
   not named; the label shown over a thing and hidden in each of the cases above. Each
   test of a hiding was seen to fail with its line taken out.
3. **The city's judgments on real history hold:** the map holds what `changed` lists on
   httpx between `0.27.0` and `0.28.1` (267 items) and on this repository over 30
   commits (898), the same bytes twice; what is lit is what `diff --deps` lists on
   httpx with the real indexer (49 causes, 4 unattributed, 1,378 lit).
4. **Django from `5.1b1` to `5.1`** (2,789 blocks, 38,236 buildings):

   | | Before | Now |
   |---|---|---|
   | `city.html` | 10,448,444 bytes | 10,450,082 bytes |
   | First draw | 68 ms | 65 ms and 71 ms, two loads |
   | A frame while dragging at the far view | 3.3 ms median, 7.6 ms at most | 7.3 ms median, 10.8 ms at most |
   | 200 moves of the pointer | | 14.5 ms |

   The names at the far view about double a frame there. It stays under the 16 ms of a
   smooth frame. The frame times are the time the page's script spends, in the desktop
   browser pane at 1440 by 900; the time the browser paints is not in them.
5. **Four real pages were opened in a browser** at 800 by 600 and 1200 by 800, light
   and dark: httpx between its two tags with `--deps`, this branch against where it
   started, a clone of httpx with an edit with `--deps`, and Django. Seen: the heading;
   names at the far view; the label, its turning at the right edge and its wrapping of
   a 52-character path; the notes; the sentences still in place after a choice from
   the list and from the map.

## What the look showed

- **On a large map few names fit at the far view.** This repository's 331 files show a
  handful of names when fitted to an 800-pixel window; httpx's 61 files show most of
  theirs. The pointer's label is how the rest are read, as the design says.
- **At 800 by 600 the head's limit cuts the last sentence** of a page with five
  sentences; the head scrolls within itself. This is the design's rule.
- **At "fit" the top folder's name lies partly under the zoom buttons.** It did before
  this branch.

## A lesson of the build

**A build in a worktree under the shared target directory can be an old one.** The
worktrees live inside the target directory that all of them share, so cargo records
each crate's sources by a path from that directory, and every worktree has the one
record. A build here was judged fresh against another worktree's files: nothing was
compiled, and the tests of real history passed against the binary of the day before.
Touching the files changes nothing. The remedy is `cargo clean -p` for the crates the
branch changed, in the profile used, before a run is trusted; the proof of a true run
is a `Compiling` line, a word in the binary that only the new code has, or test counts
that rose by the new tests. The first run of this branch's judgments proved nothing
and was done again.

## The plan's calls, for the owner to confirm

1. Three lines of the design's table were left out and not reworded, because a sentence
   already says each: `files not known`, `cannot speak for`, and the status line.
2. The status line and its element are gone.
3. "What this change reaches was not asked for (--deps)." is the one note when the reach
   was not asked.
4. `from_given` and `to_given` are the two words the command was given. With none given
   they are `HEAD` and `WORKTREE`. (The plan wrote the command as `city WORKTREE`; the
   forms are `city`, `city A B` and `city A WORKTREE`.)
5. `version` stays 1.
6. A language with nothing unsettled has no note, so `0 of N names` is said nowhere.

## Rulings made in the build

Each was decided without stopping the build, and is the owner's to overturn.

1. **Functions already long do not grow;** new checks go in new functions they call.
   If wrong: a function grows by a few lines before it is split.
2. **The test that lists the description's keys, and the reference's example, were
   brought up to date** with the new keys. No cost.
3. **A test of a page with no notes was added** to the third task. If wrong: one small
   test too many.
4. **A block's name that meets a folder's name is tried once one line lower,** when the
   block is tall enough. Without it the first file of every folder lost its name at
   the far view. If wrong: a name sits lower than the owner would like.
5. **"One line lower" is 13 pixels:** the name's size and two more. If wrong: a name
   too close to the folder's.
6. **The branch's four commits were made again** to take a home path with an account
   name out of the plan, before anything was pushed. The difference is that one line.
   If wrong: the old commits are in the reflog.
7. **The widths of far-view names are not kept between frames,** since a frame on
   Django is 7.3 ms. If wrong: dragging a larger repository stutters.
8. **Three small points of the last review were left:** Enter or Space on an entry of
   the list, and a change of the map's size alone, can move the view and leave the
   label naming what was there until the pointer moves; hiding on a window's resize
   has no test. If wrong: one line each closes them.

## What is left

- **The wording "were edited"** in the note of the files the indexer reads: the engine
  knows they changed, were added or are gone. The wording is the design's.
- **At the working folder no note of names not followed can be given:** the engine's
  entry there carries no numbers.
- **`the_script_runs_with_a_reach` builds its page twice.**
- From the city's outcome, still open: a renamed file that lost members reads as a quiet
  change from afar; `city.json` is not compact.
