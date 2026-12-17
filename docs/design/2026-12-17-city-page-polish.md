# The city page, four points of polish

Status: approved by the owner on 17 December 2026. The plan,
`docs/plans/2026-12-17-city-page-polish.md`, amends the table of change 3: three of its
lines are left out and not reworded, because the sentences above them already say the
same in plain words (the plan's calls 1 and 2).

## Why

A run-through of the five demo beats on httpx worked, and showed four places where the
page speaks to the engine's builder and not to its audience. The owner asked for them
to be put right before the work of meeting the monorepo's rules, since both touch the
city's code. This amends `2026-12-09-city-of-a-change.md`; nothing else of that design
changes.

## Goals

1. The heading names the two revisions as the command was given them.
2. A file's name can be read without zooming in.
3. Every line of the panel under the sentences is in plain words, and says nothing
   when there is nothing to say.
4. The sentences stay on screen when something is chosen.

## Not here

New lenses, new kinds of change, the layout, the colours, the list's wording, and the
sentences themselves.

## What would make this a failure

- A page of Django that draws slower than a reader notices.
- A map cluttered with names at the far view.
- A plain line that says more than the engine knows.

## The four changes

### 1. The names as given

Today the heading and the browser tab read `326b9431c761 .. 26d48e0634e6`, because the
description holds only the ids the names resolved to.

The description gains `from_given` and `to_given`: the two words of the command line,
as typed. The heading and the tab read `0.27.0 .. 0.28.1`. The list of `from` and `to`
beneath keeps the full ids, so nothing is lost. A given word that is itself a full id
is shortened to twelve characters, as today. At the working folder the heading reads
as the command was given.

### 2. File names from afar

Today a block's name is drawn only from the third zoom level, so the far view is
coloured boxes with names on the folders alone.

- **A block shows its name at every zoom level when the name fits:** the block is at
  least 15 pixels tall on screen and at least three characters of the name fit its
  width, by the rule the page already uses for names. A name that does not fit is not
  drawn; nothing is shrunk to fit.
- **The pointer names what it is over,** at every zoom level: a small label beside the
  pointer with the file's path for a block and the address for a building. This is how
  a block too small for its name is read.

### 3. The lines under the sentences

Today the page composes these lines itself, in the engine's words. They move into the
description as `notes`: made by the engine beside the sentences, tested there, and
printed by the page as they come. A later viewer fed by the description shows the same
lines. The heading over them changes from "reach" to "What may be missing".

| Today | Proposed |
|---|---|
| `reached: 583` | Left out: the sentences already say it. |
| `python: 4996 of 24744 names not settled` | `python: 4996 of 24744 names could not be followed to a definition here. A use made through one of them is not counted.` |
| `python: the working folder is not indexed: the uses of HEAD are followed` | `python: uses are followed as they stood at the last commit, not in the edited files.` |
| `haskell: no indexer for this language` | `haskell: what uses these files is not known (no indexer for this language).` |
| `files not known: 3` | `What uses 3 files is not known; they are marked on the map.` Left out at zero. |
| `cannot speak for: 2` | `2 definitions may mean something else after these edits; what uses them now is not known.` Left out at zero. |
| `inputs changed: 1` | `1 file the indexer reads was edited, so names it settles may have moved.` Left out at zero. |
| `complete` | Left out. |
| `not complete: 3 files not read, 1 held` | `Not everything was read: 3 files not read, 1 held.` |

With nothing to say, the heading "What may be missing" is left out too. The line
"What this change reaches was not asked for (--deps)." stays as it is.

Every number in a note is a count of a list of the description, as for the sentences.

### 4. The sentences stay

Today the panel scrolls as one piece, so choosing anything carries the sentences off
the screen.

The heading and the sentences are fixed at the top of the panel; what is below them
scrolls. On a short window they take at most two fifths of the panel's height and
scroll within themselves beyond that.

## How it is proven

1. The gates pass. The test that runs the page's script is extended: the heading
   equals the given names; the notes on the page equal the description's `notes`, which
   closes the gap that test left (it did not compare those lines); at the far view a
   block large enough shows its name; moving the pointer over a thing shows its name.
2. The engine's tests hold each note's wording and its number against the lists.
3. The city's judgments on real history are run again: the map holds what `changed`
   lists, the same bytes twice, what is lit equals `diff`.
4. Django between two tags is drawn again and its first draw measured against the 68 ms
   of the build.
5. The three real pages are made again and opened in a browser at 800 by 600 and at
   1200 by 800, light and dark, and sent to the owner.

## Approaches

For the lines under the sentences there were two ways. **Reword them in the page**
is the smaller change, but leaves wording in a script that no test of the engine reads.
**Make them in the engine (chosen)** costs one more key in the description and puts
the wording where the sentences already are. For the other three points there is one
sensible way each.

## Left to the builder

- Where exactly a block's name sits at the far view, and the look of the pointer's
  label.
- The order of the fixed parts of the panel when something is chosen.
- The names of the functions that make the notes.
