# Reading code in the city

Status: part A approved by the owner on 17 December 2026, after its builder check (see
"After the builder check"). The plan is `docs/plans/2026-12-17-reading-code-in-the-city.md`.
The owner asked for it after opening the first city on real changes, and chose the order:
the code beside the map first (part A), the code on the buildings after it (part B, a
sketch here, with a design of its own later). The owner also decided on 17 December the
four points under "Decided by the owner". It amends
`docs/design/2026-12-09-city-of-a-change.md`, which is built
(`docs/plans/2026-12-16-city-of-a-change-outcome.md`).

## Why

The city shows that a definition changed and says how. It does not show the definition.
Choosing a building gives its address and its kind of change, and the reader who wants
the lines has to leave the page and find them. The owner, opening real changes, wanted
to zoom in and read the code the buildings stand for. The first design left that to the
editor, which does not exist yet. A demo, and a review of a change, need it on the page.

## Goals

- A reader can read the code of any definition the change touched, on the page.
- For a definition whose text changed, the reader sees what it was and what it is.
- Later (part B): zoomed far in, a building shows its own lines.
- The page still needs no server, no network and nothing installed.

## Not goals

- Editing. The page stays read-only.
- Syntax colouring by a grammar in the page.
- A diff that the page computes. The page draws what the engine gives.
- In part A, the code of a definition the change did not touch.

## What must not happen

- Code on the page that is not the code at the revision named. The text is cut from the
  file at that revision by the definition's own bytes.
- A page for a large repository too heavy to open. Judgment 3 of the city (Django
  between two tags opens and moves without stalling) still holds.
- The same two revisions giving two different pages.
- The text of a file the engine was told to leave out appearing on the page.

## What the engine has today

- Every definition has its start and end byte in its file (`show --json`), at a commit
  and in the working folder, so its source text can be cut out exactly.
- The description lists each building with its address and `shape`, and each change
  with its kind and, for a move, where it was.
- The page carries the description inside itself, since a page opened from disk cannot
  fetch a file beside it.
- Sizes measured on 17 December: the description of httpx between `0.27.0` and `0.28.1`
  is 0.6 MB; all of httpx's Python source is 0.6 MB; all of Django's is 17 MB.

## Approaches

| Question | Proposed | Set aside | Why |
|---|---|---|---|
| Order | Code beside the map first, code on the buildings second | Both at once; on the buildings only | The owner's choice. The first is small and answers "let me read it" for every coloured building; the second needs its own answers on size and legibility |
| Whose text is carried (part A) | Definitions in a list of `changed` | Every definition | Every definition makes Django's page tens of megabytes; the changed ones are what a reader of a change came for |
| | | Also the direct users of what changed | The owner's decision: separate things are kept separate. The users are reached by going to them, not by carrying their code |
| Where the text comes from | Embedded in the page when it is written | Fetched when a building is chosen | The page has no server |
| Who makes the before and after | The engine, line by line, in the description | The page | The page decides nothing; a test can read the description |

## Part A: the code beside the map

1. **What is carried.** For each definition in a list of `changed`, the description
   carries its source text: at `B` for one that is added; at `A` for one that is
   removed; at both for one whose body or identifiers changed, or whose references were
   updated. One that only moved, was renamed or was reordered carries its text at `B`
   only, with its old address beside it as today; its bytes differ between the ends
   (its name, its indentation, the order of its members) and no before and after is
   made of that.
2. **Before and after.** For a definition with two texts, the description carries the
   lines marked as kept, removed or added, made by the engine with one fixed line
   comparison. The page draws the marks and compares nothing.
3. **Where it is shown.** Choosing a building or an entry of the list shows the code
   under the address in the panel, in a fixed-width face, with line numbers of the file
   at that revision. A definition that holds others has, as its code, its own lines with
   each directly held definition cut after its first line. That is what is carried and
   what is compared, so a member's change is never marked as its holder's.
4. **The sentences stay**, by the page's polish of 17 December
   (`docs/plans/2026-12-17-city-page-polish.md`), which fixes the heading and the
   sentences above the part that scrolls. This design adds nothing to it. The code
   scrolls: it does not push the list off the panel.
5. **A reached definition carries no text.** For it the panel says, by a fixed label,
   that the code is not on the page, and gives the address.
6. **Going to the direct users.** With `--deps`, choosing a changed definition lists in
   the panel the definitions that use it directly, by address. Choosing one goes to it
   on the map and selects it, and a way back returns to the changed definition. The
   users further off stay as they are today: lit on the map and counted. Direct users
   that are not drawn, being outside `PATH`, are given as a count.
7. **A long definition is shown cut and can be opened.** A definition longer than a
   fixed number of lines is shown with its middle folded and a line saying how many
   lines are folded; choosing that line shows all of it. Its whole text is in the
   description. Where a definition has a before and after, the fold keeps every changed
   line in view and folds only unchanged runs.
8. **A limit on the code carried.** The limit measures the code carried, not the page.
   When it is passed the command fails, with the size and the options (`--no-code`, or
   the option that allows it), and writes nothing; it does not quietly write less. It
   binds `--json` as it binds the page.
9. **Code is on unless left out.** `--no-code` writes the page as it is today, for a
   repository whose code should not travel with the page. The engine says so in a note
   of the description, since the page writes no line of its own.

## Part B: the code on the buildings (sketch, designed after part A is built)

- Past a zoom level, a building's roof is drawn as its lines of code, in the colour of
  its kind of change, with changed lines marked.
- This needs the text of every definition drawn, which part A does not carry. The open
  choice is between carrying everything (simple, heavy), carrying text only for files
  the change touched, and writing the text in pieces beside the page for a local viewer.
- Below a size on screen, lines are drawn as bars and not letters, so the building
  reads as code before it can be read.
- It gets its own design once part A shows what the page can hold.

## Decided by the owner, 17 December 2026

- **A long definition is cut and can be expanded** (step 7). The designer had proposed
  carrying it cut.
- **The direct users of a changed definition do not carry their code.** There is an
  easy way to see them and go to them instead (step 6), so that separate things stay
  separate. The designer had proposed carrying their text.
- **Code is on by default, with `--no-code`** (step 9).
- **Part A is in the first demo.** `docs/demo.md` is revised when it is built.

## The designer's calls

- **The text is the file's bytes**, with its comments and layout, and not the
  normalised text the hashes are made from. A reader wants the code as written.
- **Leading comments and decorators** are shown when the definition's own bytes hold
  them, and not otherwise. Nothing is added to what the engine reads as the definition.
- **No colouring of syntax** in part A. Marks of added and removed lines use the page's
  existing colours for added and removed, and a sign beside the line so that colour is
  not the only signal.
- **The ignore file applies.** A file the engine leaves out has no buildings, so it has
  no text.

## How it is judged

1. On `encode/httpx` between two tags: for every definition in a list of `changed`, the
   text in the description equals the text `show` gives for the file at that revision
   from the definition's start to its end, with each directly held definition cut after
   its first line. For one that only moved, was renamed or was reordered, this holds at
   `B`. A test compares them.
2. For every definition with two texts, the kept and added lines in order give the text
   at `B`, and the kept and removed lines give the text at `A`. A test checks it.
3. Run twice, the description is byte for byte the same.
4. With `--no-code` the description holds no source text. A test checks it.
5. On Django between two tags the page's size and its time to first draw are reported,
   and the page opens and moves without stalling.
6. The page-script test chooses a changed building and finds its code in the panel, and
   finds the sentences outside the element that scrolls; opens a folded definition and finds all its
   lines; and, on a page made with `--deps`, goes from a changed definition to one of
   its direct users and back.
7. The owner opens the three changes of the first city again and says whether the code
   reads as what changed.

## Left to the builder

- The fields of the description and their place in `docs/json.md`.
- The line comparison, so long as it is fixed and judgment 2 holds.
- The numbers of the limits in steps 7 and 8 of part A, with the measurements behind
  them.
- How the panel is laid out so that sentences, code and list fit.

## After the builder check, 17 December 2026

A fresh reader planned from this draft against the repository; the main session sorted
the result and checked four points against the code.

### What the code answers

- **The bytes are had cheaply.** The store keeps each definition's start and end byte
  and its lines for every blob. The city drops them today, so its definitions gain
  them. The cost is one read of a blob for each file that holds a listed definition.
- **Direct users are known and dropped.** `diff` marks which definitions under a cause
  are direct; the city keeps addresses only. The description gains the mark (step 6).
- **Django is not where code weighs.** Its page between two near tags is 10.4 MB with
  no code and 142 items. This repository over 30 commits has 898 items; the code is
  measured there too (judgment 5).

### The designer's calls after the check

- **Text is as `show` gives it:** bytes that are not valid UTF-8 are replaced as `show`
  replaces them. Judgment 1 compares with the text `show` gives, not with raw bytes.
- **In the working folder,** a file that is held or broken has the text of the last
  commit, as it is drawn. A folder file's text is read from disk and checked against
  the blob id the engine read; if the file moved on in between, the command fails.
- **Judgment 6 is pinned by markup:** the test has no layout, so "the sentences still in
  view" reads "the sentences are outside the element that scrolls".
- **A definition whose only edit is a comment or layout has no code on the page.** It
  is in no list of `changed`. This follows from the not-goals and is not a defect.
- **The description's version stays 1,** by the reference's rule that keys may be
  added, as the polish does. The earlier call to raise it is withdrawn.

### Decided by the owner, 17 December 2026

The check's three questions on what is built were put to the owner with a proposal
each, and the owner accepted all three.

1. **A definition that holds others** has as its code its own lines, with each directly
   held definition cut after its first line (step 3, judgment 1). The other way carried
   a whole file for a module.
2. **A moved, renamed or reordered definition** carries its text at `B` only, with the
   old address beside it (step 1). The other way showed a before and after whenever the
   bytes differ.
3. **The limit measures the code carried,** and passing it fails the command (step 8).

### The order, decided by the owner on 17 December 2026

Part A is built straight after the page's polish and before the work of meeting the
monorepo's rules.
