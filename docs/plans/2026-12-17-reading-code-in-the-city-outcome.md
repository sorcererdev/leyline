# Reading code in the city, part A: outcome

17 December 2026. The design is `docs/design/2026-12-17-reading-code-in-the-city.md`, the
plan `docs/plans/2026-12-17-reading-code-in-the-city.md`. Built on the branch `city-code`
by a builder for each of six tasks, each reviewed, then a review of the whole branch, one
round of fixes, and a review of those. One more fix, the panel's width and two points of
the first sentence's wording followed on the owner's word, each reviewed.

## What changed

1. **The description carries the code of what changed.** A new key `code` sits after
   `changes`; `code[i]` is the code of `changes[i]`. An entry is a list of lines, each
   with its number at `A`, at `B` or both, and a mark (kept, removed, added) when the
   definition has two texts. A definition that only moved, was renamed or was reordered
   carries its text at `B`. `version` is still 1: keys were added and none changed.
2. **A definition that holds others shows its own lines.** Each directly held definition
   is cut after its first line.
3. **The engine folds, the page does not.** An entry of more than 60 lines names the
   runs of lines the page leaves closed. One click opens every fold of that entry.
4. **The page shows the code under what is chosen:** line numbers, a `+` or `-` beside a
   changed line, and a mark at the left edge. The numbers, signs and marks stay in place
   when the code is scrolled sideways. An unchanged thing reads `Code is on this page
   only for definitions that changed.`
5. **With `--deps`, a cause lists who uses it directly.** A click goes to that user on
   the map, and `back to <address>` returns. Users outside the map are counted.
6. **Two options.** `--no-code` reads no file and leaves the code out; the page then
   says `The code was left out (--no-code).` `--code-limit BYTES` (2,000,000 by default)
   is the most code a page may carry; past it the command fails and writes nothing.
7. **The comparison is bounded.** When more than 20,000 lines are left after the common
   head and tail, they are given as removed and added with no search.
8. **The panel's width can be changed.** Its left edge is a handle: a drag moves it, the
   arrow keys move it 16 pixels, a double click puts back 360 pixels. It is never under
   280 pixels and never leaves the map under 240. Nothing is stored: a page opened again
   starts at 360. The owner asked for it after seeing the pages.
9. **The first sentence counts a renamed file once, and one file reads `in the only
   file.`** Both were left open by the first city. A file is the same file under a new
   path when the engine carries the file's own definition from the old path to the
   new, the old path is no file at `B` and the new is no file at `A`: the pairs by
   which the map already joins a renamed file. Both numbers of `in F of T files`
   follow it, and so does the description's `files`.

## How it was proven

The design's judgments, in its order.

1. **The code is the code at the revision named.** On httpx between `0.27.0` and
   `0.28.1` the text of all 267 items equals what the files hold at their revisions, cut
   by the rule above. The test works out the expected text by its own means (`git show`,
   `defs --json`, and holders from byte containment).
2. **The marks give back both texts.** For the 156 items with two texts, kept and added
   lines give the text at `B`, kept and removed lines the text at `A`.
3. **The same input gives the same bytes:** httpx twice, and once with one thread, page
   and description.
4. **With `--no-code` the description holds no source.** It equals the description with
   code but for `code` and the one note. A second check looks for the source's lines:
   of the lines of 16 characters or more that the description holds nowhere outside
   `code`, 2,406 were looked for and none found; one line was set aside.
5. **Django from `5.1b1` to `5.1`** (2,789 blocks, 38,236 buildings, 142 items):

   | | With code | With `--no-code` |
   |---|---|---|
   | `city.html` | 10,727,704 bytes | 10,464,638 bytes |
   | The command | 2.8 to 4.0 s | 2.8 to 4.1 s |
   | First draw, two loads each | 77 ms and 69 ms | 65 ms and 76 ms |

   The code adds 2.5% to the page and nothing that can be measured to the first draw.
   Choosing the longest entry (536 lines, 414 of them folded) took 2 ms and opening its
   folds 8 ms.
6. **The page's script is run by the suite:** a changed building's code is found in the
   panel and the sentences outside what scrolls; a fold opens to every line; with a
   reach, a cause's user is gone to and come back from.
7. **The owner's look** is still to come. The three pages were sent.

Besides these:

- **The gates pass** on the branch's head: the formatter, clippy with warnings denied,
  the check for language names, and the suite with `LEYLINE_REQUIRE_TOOLS` set
  (1,946 passed, 0 failed, 62 ignored; 1,869 before the branch).
- **The city's judgments still hold:** the map holds what `changed` lists on httpx (267)
  and on this repository over 30 commits (898); what is lit is what `diff` lists on
  httpx with the real indexer (49 causes, 4 unattributed, 1,378 lit).
- **A cause's direct users are the ones `diff --json` marks direct:** on httpx, all 49
  causes, 699 direct users, in the same order.
- **The first sentence on real changes,** before and after its fix, on clones of httpx
  (60 files) and a repository of one file:

  | The change | Before | Now |
  |---|---|---|
  | One file renamed | `in 1 of 61 files.` | `in 1 of 60 files.` |
  | The same, and a function taken out of it | `in 2 of 61 files.` | `in 1 of 60 files.` |
  | A folder of 6 files renamed | `in 6 of 66 files.` | `in 6 of 60 files.` |
  | A file renamed, a new file put at the old path | `in 2 of 61 files.` | the same: 61 files exist |
  | One file, one change | `in 1 of 1 files.` | `in the only file.` |
  | That file renamed | `in 1 of 2 files.` | `in the only file.` |

  Of the four real pages only Django's sentence changed, from 2,789 files to 2,788;
  git names the one file whose path changed between those tags. httpx between its
  tags still reads `in 45 of 61 files`: its 61st path is a file that was removed.
- **Pages were opened in a browser** at 800 by 600 and 1200 by 800, light and dark:
  httpx between its tags with `--deps`, this repository over 30 commits, and a clone of
  httpx with an edit with `--deps`.

## The numbers of call 5, measured

| | httpx, two tags | This repository, 30 commits | Django, two tags |
|---|---|---|---|
| Items | 267 | 898 | 142 |
| With two texts | 156 | 151 | 71 |
| Code carried | 201,527 bytes | 759,799 bytes | 130,928 bytes |
| Lines | 6,439 | 21,127 | 3,448 |
| Longest entry | 200 lines | 357 lines | 536 lines |
| Middle entry | 14 lines | 13 lines | 12 lines |
| Entries folded | 22 (8.2%) | 68 (7.6%) | 9 (6.3%) |
| Longest line | 108 characters | 333 characters | 88 characters |
| `city.html` | 977,218 bytes | 2,831,226 bytes | 10,727,704 bytes |

The largest uses 38% of the limit of 2,000,000 bytes. On httpx the page was 474,952
bytes before the code. The numbers 60, 40, 10, 3 and 5 fold about one entry in thirteen;
nothing measured argues for changing them.

## What the look showed

- **A member with a decorator or an attribute is stood for by that line, not by its
  name.** A definition's bytes begin at its decorator or attribute, and a holder keeps
  each member's first line. On httpx the class `URL` reads `@property` six times in a
  row. On this repository 53 of the 77 entries of a module, impl, class or trait have
  such lines; in one module's entry they are 166 of 286 lines. The city crate cannot
  know which line names a definition; the engine would have to give it.
- **A change to a member's first line is marked in its holder too.** A new parameter, or
  a new name, shows as a removed and an added line in the class and again in the
  method. The design's sentence "a member's change is never marked as its holder's" is
  true only of a member's other lines. A test now pins both.
- **A removed line's number is its number at `A`, among numbers at `B`**: a reader sees
  1462, then `1496 -`, then 1463. This is the plan's rule.
- **Scrolled far sideways, a short line lost its number.** A row was as wide as its own
  text, and the number can stay only inside its row. The owner asked for the fix: every
  row is now as wide as the entry's widest. The first rule tried,
  `minmax(100%, max-content)`, passed its test and failed in a browser: a track grows
  toward its maximum only into free space, and the box has none. The rule that works,
  `minmax(max-content, 1fr)`, was measured in the page before it was built. On an entry
  2,475 pixels wide every row keeps its number, sign and mark at any scroll.
- **The panel is 360 pixels wide, about 37 columns of code.** Most real lines need a
  sideways scroll. The owner asked that its width can be changed; at 600 pixels the
  code of httpx's `request` shows 565 pixels of each line.
- **The panel's width, measured with a real pointer and keys** on httpx at 1200 pixels
  wide: a drag to the middle gives 600; past either end it stops at 960 and at 280;
  three presses of the left arrow from 280 give 328; a window made 800 wide clamps 750
  to 560, and made wide again gives 750 back; a double click gives 360. What is chosen
  stays chosen, and a map that was never moved is fitted again as the edge moves.
- **At 800 by 600 under five sentences the selection has 211 pixels.** A cause with many
  users shows one user and four lines of code at a time; each scrolls by itself, and
  short code is never squeezed.
- **A heading made from a full id and `~30` is not shortened** and takes two lines.

## The plan's calls, for the owner to confirm

1. The first line keeps its indentation.
2. A held definition is cut by whole lines.
3. `code[i]` is the code of `changes[i]`; every item has an entry.
4. The comparison is the crate `similar`, algorithm Myers.
5. The numbers: 60, 40 and 10, 3 and 5; the limit 2,000,000 bytes. Measured above.
6. A cause is listed when its only users are direct users that are not drawn.
7. The page's fixed labels. One was changed in the build: see ruling 11.
8. At the working folder the text is the bytes the engine read.
9. One fold line opens every fold of the definition.

## Rulings made in the build

Each was decided without stopping the build, and is the owner's to overturn.

1. **A description made with no sources ends its notes with `The code was left out
   (--no-code).`** Existing tests were brought up to date. If wrong: about eight
   expectations change back.
2. **The builder of the command ran its two corpus tests by name, in debug;** they were
   run again in release at the end. No cost.
3. **A file the description needs that it was not given, or a definition whose bytes lie
   outside its file, is a panic that names it.** The command gives exactly what is
   needed. If wrong: a fault the command cannot reach ends in a crash and not a message.
4. **When a definition's text ends in a line feed, the empty piece after it is not a
   line.** If wrong: a file that only gained or lost its final line feed shows no
   changed line.
5. **An item whose definition is not among those of its end is a panic that names it.**
   Every item is made from those definitions; 267 and 898 real items met none. If
   wrong: the command crashes on a real change.
6. **One test keeps its single note by being given sources.** No cost.
7. **A cause whose direct users are all off the map shows `used directly by` over the
   count.** If wrong: one line of the page.
8. **A member's first line stays its holder's line too, pinned by a test, and the
   design's sentence is left for the owner.** If wrong: a redesign in which a holder's
   entry loses the lines that name its members' changes.
9. **The line that names a decorated member is not built.** If wrong: holders' entries
   read poorly where attributes are common, until the engine gives that line.
10. **The comparison has a cap of 20,000 lines.** One rewritten definition of 80,000
    lines took 34 seconds without it. If wrong: a very large rewritten definition shows
    shared lines as removed and added.
11. **One user not drawn reads `1 more is not drawn`,** against call 7's single label.
    If wrong: one word.
12. **Left as they are:** with `--deps` the limit fails only after the indexer has run;
    the page keeps a cause's definitions in two tables; and smaller points of the task
    reviews that the whole-branch review agreed to leave. If wrong: each is a small
    change later.
13. **Short rows losing their number far to the right was left, real and deferred,**
    since the process allows one round of fixes. The owner asked for it before the
    merge, and it was fixed.
14. **The panel's width:** the numbers above; a view never moved is fitted again while
    the edge is dragged, as when the window is resized; the width the reader set comes
    back when a narrowed window is widened; the panel is now exactly 360 pixels where
    it was 361. If wrong: a constant or a few lines each.
15. **The wording fix:** the rule for a renamed file above, since the engine has no
    other notion of one; `F` joined as `T` is, since a renamed file that lost a member
    would else read `in 2 of 1 files`; the description's `files` follows the sentence
    and `version` stays 1; the sentence of the folders with the most is unchanged, so
    a removal stays counted in the folder it was in. If wrong: one function, or one
    line each.

## What is left

- **The owner's judgment 7:** whether the code reads as what changed.
- **The four points of the look** that are the design's own rules: the line that names a
  member, a member's first line in its holder, a removed line's number, and the panel's
  width as a place to read code.
- **The limit counts the text of the lines.** The page carries more than that for each
  line (its numbers and mark): 1.56 MB of code made a page of 7.8 MB in the review's
  trial.
- **`city.json` is not compact,** as before.
- **Part B,** the code on the buildings, is sketched in the design and not built.
