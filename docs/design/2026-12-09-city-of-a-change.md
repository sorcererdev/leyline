# The city of a change

Draft, 9 December 2026, amended 14 and 15 December. The choices under Decisions 1 to 4
were made by the owner on 8 and 9 December; 5 and 6 were asked for by the owner on 15
December and their content is the designer's. Through a builder check on 15 December
(`target/builder-checks/`, not committed); decision 2 was corrected by the owner's
answer to it, and the check's own calls were accepted by the owner the same day (see
"After the builder check"). Approved by the owner on 15 December 2026, and
confirmed on 16 December once the step that gives the folder's answer was built. The plan
is `docs/plans/2026-12-16-city-of-a-change.md`.

## Why

The plan of October put a zoomable city at the centre of the project. Since then the
engine was built first, and it now knows things that plan could only hope for: a
definition keeps its identity through renames and moves, and the difference between two
commits is known definition by definition. Nothing draws any of it. A first city makes
what the engine knows visible, on the engine as it stands, without waiting for the editor
or for live text.

The question the first city answers is one asked every day, of a pull request or of what
an agent did: what did this change touch?

## Goals

- One command turns two commits into a map that opens in a browser.
- Every definition the engine says was added, removed, changed or moved between the two
  commits can be seen on the map from above, as what it is.
- A definition that moved or was renamed is drawn as one thing in two places, joined, and
  not as a removal and an addition.
- The same two commits give the same map, byte for byte.
- What is drawn can later be fed by the editor in place of a file, and shown as one of
  the editor's windows.

## Not goals

- Editing. The map is read-only.
- Roads. What a change reaches is shown by lighting buildings (decision 5), and no line
  is drawn between a definition and what uses it.
- The other lenses: history, copies, dependencies as a map of their own.
- Text that is not saved. The working folder is read through the step built before this
  one (`docs/design/2026-12-08-live-text-and-authorship-records.md`, "The first step"):
  `leyline city HEAD WORKTREE` draws what `changed HEAD WORKTREE` reports, and this
  design adds nothing of its own for it.
- A layout that stays put from day to day as files are added. The October plan's
  reserved space is for later.
- Free flight and rotation.

## What must not happen

- The map showing a change the engine does not report, or hiding one it does.
- The page deciding where anything goes. Position is the engine's.
- The page needing a server, a network, or anything installed.
- A definition shown as reached by a change when the engine does not say so, or a file
  the engine knows nothing about shown as reached by nothing.
- A sentence on the page that says more than the counts under it, or that a model wrote.

## Approaches

| Question | Chosen | Set aside | Why |
|---|---|---|---|
| First version | A read-only map of commits | An editing surface where the map becomes the editor | The first can be built on the engine today; the second needs live text and a window |
| First lens | Change between two commits | History; copies; dependencies | It shows what only this engine knows, answers a daily question, and needs no indexer, so it works for every language |
| Where it is drawn | A page in the browser, fed by a file the engine writes | A native window; a map in the terminal | Soonest to something that can be opened and sent; the file is the lasting part and any later viewer draws it; a terminal has no height and little room |
| What a building is | A definition | A file, with definitions as floors | From above only a roof is seen, so a changed floor would be hidden; the engine reports change per definition; the definition is the unit everywhere else |

## Decisions

### 1. A read-only map of two commits

`leyline city A B [PATH]` (the name is the designer's call) writes a description of the
map and the page that draws it, side by side, and says where. It reads what `changed A B`
reads and indexes what that indexes.

### 2. The lens is change

Each definition is drawn by the list `changed` puts it in:

- the map draws exactly the lists `changed` gives, and each can be told from the others:
  added, removed, body changed, identifiers changed, references updated, moved,
  reordered, or none of these (corrected on 15 December after the builder check, by the
  owner's decision: an earlier wording drew "only its members were added or removed",
  which `changed` does not report, and left out `reordered`, which it does);
- a class or module that only gained or lost members is drawn plain, and its new or
  removed members are drawn as what they are;
- references updated means the text differs only by names renamed in the same change.
  It is drawn as the quietest kind, and reordered as a quiet one (references updated
  was added on 14 December at the owner's request, so that a rename can be read from
  the map as a rename and nothing else; which kinds are quiet and which loud is the
  designer's call);
- a removed definition is drawn where it stood at `A`, as an outline;
- a moved definition is drawn at its place at `B`, with an outline at its place at `A`
  and a line joining the two;
- a definition in no list is drawn plain.

What `changed` could not settle is shown on the page as it is in the answer: whether the
answer is complete, and what is in the remainder.

### 3. A page in the browser, and later a window of the editor

- The engine writes the description; the page draws it with the browser's own 2D canvas.
  No library, no build step, no server.
- The owner wants the city to be usable from the editor in time, perhaps as one of
  several windows. The editor design has one core and interfaces that read state and send
  commands; a city window is a second interface beside the terminal. Clicking a building
  would tell the editor to open that definition, and the editor would tell the city where
  the cursor is.
- So that this needs no new viewer: everything drawn carries its definition's address and
  `shape` hash, and the description carries a version.

### 4. A building is a definition

- A directory is a district, a file is a block, a definition is a building.
- A definition that holds others (a class, a trait, an `impl`, an inline module) is a
  walled lot inside its block, with its members as buildings in it.
- A building's footprint is its size, in steps, so a few lines more do not change it.
- Height is not used for meaning in this version: buildings are raised by one fixed
  amount, enough to read as buildings. Height is kept free for a later lens.
- The view is from above, with one fixed tilt.

### 5. What the change reaches

Asked for by the owner on 15 December, for the question "what could this change break".

- **What is lit.** The definitions that did not change themselves but use, directly or
  through others, a definition that did. For two commits the engine already gives this:
  the definitions "changed through a dependency" of `diff A B` (`docs/json.md`). The
  city draws that answer and computes nothing of its own.
- **How.** A reached building is lit in one colour kept for it, fainter than any kind of
  change. Choosing a changed building lights only what that one reaches; choosing
  nothing lights all of it. No line is drawn.
- **It is asked for.** It needs the dependency half, which can take minutes on a large
  repository, so it is an option of the command. Without it the map is drawn as before
  and the page says the option was not given. When the option is given and the
  dependency half cannot be had, the command fails as `diff` fails: the same message,
  nothing written, and advice to leave the option out. It does not quietly draw less.
- **What is not known is said.** Files of a language with no indexer are marked as not
  known, on the map and in the list, and never left looking untouched. The count of
  names the engine could not settle is shown with the answer.
- **The working folder.** `diff A WORKTREE` does not look for changes through a
  dependency today. This design needs that answer for `HEAD` and the folder: the
  definitions of `HEAD` that reach a definition edited in the folder, from `HEAD`'s
  dependency half, with the edited definitions listed as ones the answer cannot speak
  for, as the folder's dependency questions already do. It is the one thing in this
  decision the engine does not have. It is built as its own step before the city (the
  owner's decision of 15 December), with its own short design, so the city only draws
  it.

### 6. The change in a sentence

Asked for by the owner on 15 December, for a reader who does not program.

- **Above the list, a few sentences in plain words**, made by the engine from its own
  counts by fixed wording: how many definitions were added, removed, changed, and moved
  or renamed with nothing else changed; in how many files of how many; and where most of
  it is, as the two or three directories with the most. With decision 5: how many other
  definitions the change reaches.
- **No engine word appears in them.** `body_changed` is "changed"; `references_updated`
  is "only had names updated"; a remainder is "could not be read".
- **When the answer is not complete, a sentence says so**, before the others.
- **The sentences are in the description**, not made by the page, so a later viewer
  shows the same words and a test can read them.

## The designer's calls

- **One layout for both commits.** The layout is of the definitions of `B` together with
  those removed since `A`, and the place at `A` of everything `changed` lists with a
  `from` that was not carried there by its container. Nothing changes place between
  before and after. `changed` lists only the outermost thing that moved, so a renamed
  file is one outlined block at its old place joined to the new one, and a renamed
  directory is a district of outlined blocks: it takes its area twice.
- **Order by name**, directories first, as the October plan had it, so the layout is a
  function of the two trees alone.
- **Zoom levels.** Far away, a block is one flat shape coloured by whether anything in it
  changed and how much; nearer, its buildings are drawn. Without this a repository of
  tens of thousands of definitions is unreadable and slow.
- **A list beside the map** of what changed, in the order `changed` gives; choosing an
  entry goes to it on the map, and choosing a building shows its address, its kind of
  change and, for a renaming, the old and new names.
- **Files that are not of a language the engine reads** are not drawn.
- **Colours** are chosen to stay distinct without relying on red against green.
- **The list beside the map counts each kind apart**, so "one renamed, forty with
  references updated, none changed" is said in words as well as shown.

## How it is judged

1. On `encode/httpx` between two tags and on this repository between two commits, every
   definition in every list of `changed A B --json` is in the description with the same
   kind, and nothing is in the description as changed that `changed` does not list. A test
   compares the two.
2. Run twice, and with one thread and many, the description is byte for byte the same.
3. On Django between two tags, the page opens and can be moved around in without
   stalling. The time to write the description and the time to first draw are reported.
4. The owner opens three real changes and says whether each reads as what happened.
5. With the option of decision 5, on `encode/httpx` between two tags: the definitions
   lit as reached are exactly those `diff A B --json` lists as changed through a
   dependency. A test compares the two. On a repository with a language that has no
   indexer, its files are marked as not known.
6. Every number in the sentences equals the count of the matching list of
   `changed A B --json`. A test compares them.
7. Someone who does not program reads the sentences for one real change and says what
   they think happened; the owner judges whether that is what happened.

## After the builder check, 15 December 2026

A fresh reader planned from this draft against the repository. The sorted result and the
full report are in `target/builder-checks/` (not committed).

- **Decided by the owner (C1):** the map draws exactly the lists `changed` gives.
  Decision 2 is corrected.
- **The check's calls, accepted by the owner together:**
  - with the reach option, the command fails as `diff` fails when the dependency half
    cannot be had (decision 5 is amended). The other way, a map with that language
    marked as not known, was named as kinder in a demo and not chosen;
  - the layout also holds the place at `A` of what `changed` lists with a `from` (the
    designer's call on layout is amended);
  - the plan for this design is written after the step that gives the folder's answer
    is built (`docs/design/2026-12-15-what-a-folder-edit-reaches.md`), so that it reads
    that answer's fields as built.
- **Smaller points of the check, the builder's to carry:** the description is embedded
  in the page, since a page opened from disk cannot fetch a file beside it; files the
  indexer was not shown and definitions the folder's answer cannot speak for are marked
  as not known; `PATH` narrows the city as it narrows `changed`; "in how many files of
  how many" counts the files of languages the engine reads.

## Left to the builder

- The packing of blocks and buildings into rectangles.
- The description's fields and its documentation in `docs/json.md`.
- How the page is carried by the engine and written out.
- The steps of footprint size and the distances at which zoom levels switch.

## Later, not designed here

- The other lenses: history with a slider through time, copies, dependencies as roads
  drawn solid when known and dashed when not settled.
- A layout that holds its place across days.
- Text that is not saved, once an editor supplies it.
- The city as a window of the editor, fed by its core.

`docs/PLAN.md` still describes the city of October. It should be revised to say that the
engine came first and that the city arrives in this order, when this design is approved.
