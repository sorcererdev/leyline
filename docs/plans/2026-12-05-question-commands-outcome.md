# The question commands: outcome

What was built from `2026-12-05-question-commands.md`, how it was checked, what the
build changed in the design, and what is left. Branch `question-commands`, 5 December
2026; the code measured is the tag `frozen-question-commands`. The design is
`docs/design/2026-12-03-question-commands.md`.

## What is built

- **Seven commands that each answer one question**: `users`, `uses`, `reach`,
  `changed`, `changes`, `origin`, `copies`. Each takes `--json`, and `--at` where it
  reads one revision.
- **Every answer says whether it is complete, and what it left.** The three that need
  the dependency half (`users`, `uses`, `reach`) sort every place that writes the
  target's name into the answer, `elsewhere` (what the indexer resolved to something
  else, as counts) and the remainder (what the engine did not settle, each place with
  its line, its text and one of five reasons). `complete` is true only when the
  remainder is empty and no file that bears on the question was left unread.
- **`users` takes a path**, and the remainder is counted by directory, so that a
  remainder too long to read can be cut to one a reader can finish.
- **A class's constructor is listed apart**, as `implied`, in `uses` and in `users`.
- **`changed` and `changes` say what each item is and what happened to it**, so the
  reader keeps the items the question means.
- **The table of names is kept between calls**, beside the positions, under a key of
  everything it is derived from. A first question runs the indexer when nothing is
  stored; each one after reads the table.
- **One JSON shape for all seven**, pinned in `docs/json.md`, and the twelve `users`
  and `uses` answers of the httpx exam pinned as a test with the real indexer.

## How it was checked

The code was frozen and tagged. Then, once, with the real indexer (the copy `setup`
installed), from empty dependency files: every question of the four keys was asked of
the built commands, and each answer compared with its key. The keys are the three
exams' (httpx; Django 5.1; a 582-file Django project, of which only counts are
reported) and the new key of twenty `users` questions on Django, each within the one
or two directories chosen for it. The script is
`spikes/2026-12-question-lists/real.py`; its results are under `target/qcmd/`.

| Bar | Result |
|---|---|
| 1. Sound: every true item and every undecidable place is in one of the three lists | **Met, with no miss.** The 38 `users` and `uses` questions of the three exams hold 670 true items: 669 are in the answer and 1 is in the remainder (a function written under the name its file imports it as, which the indexer left unresolved). The new key holds 351 true places: 62 are in the answer and 289 in the remainder. Its 2 undecidable places are in the answer (1) and the remainder (1) |
| 2. Right when it says so: no answer marked complete lacks a true item; at most 2 percent of the true items in `elsewhere` | **Met.** 8 answers say complete; none lacks a true item. No true item of any key is in `elsewhere` |
| 3. Useful: a model answers the Django exam with at most half the tokens of reading, and no more items wrong | **Not met** (run on 8 December; "Bar 3" below). With the commands the two models used 67 and 79 percent of the tokens of reading, where the bar is 50, and each got 19 of 24 questions right, where reading got 23 and 24 |

Reported, under no bar:

- **The share complete: 8 of 58.** All eight are the `users` questions on the 582-file
  project, whose remainders are empty. No answer on httpx is complete (the smallest
  remainder is 5 places). None on Django is: one `users` remainder there is empty, but
  the tree holds a test file with a deliberate syntax error, which counts as not read
  (see the limits). None of the new key's is.
- **The sizes of the lists**, by exam (medians over the questions):

  | Questions | Answer | Remainder | Elsewhere |
  |---|---|---|---|
  | httpx, 8 `users` | 21 | 13.5 (5 to 183) | 26.5 |
  | httpx, 4 `uses` | 12 | 29 (18 to 59) | 17.5 |
  | Django, 8 `users` | 35.5 | 20.5 (0 to 817) | 32 |
  | Django, 4 `uses` | 13.5 | 23.5 (7 to 34) | 12.5 |
  | the 582-file project, 8 `users` | 4.5 | 0 | 0 |
  | the 582-file project, 6 `uses` | 6 | 17 (7 to 54) | 15 |
  | the new key, 20 `users` within a path | 0 | 17 (1 to 38) | 0 |

  The median remainder over the 38 exam questions is 15 places, as before the build.
  Of the 1,949 places in all the remainders, 1,555 are unresolved, 386 name a symbol of
  the repository with no definition read, 7 are on no name and 1 is in a file not
  covered.
- **On the new key the answer holds 18 percent of the true places** (62 of 351), as
  before the build, and no place the key lacks: for methods called on managers and
  querysets the engine is never wrong and settles little.
- **Items the answer adds to a key: 10, all in `uses`.** Eight are modules written in
  front of a name (the design's call 13). The other two are on Django and were judged
  in the design's section 16 (one where the key is wrong, one arguable). Before the
  build `uses` added 38, most of them constructors; those are now in `implied`.
- **The `carried` places: 2**, both in no list, as the design says.
- **`reach`: 8 of 8 right** on the two public exams. The four "yes" are complete, with
  their chain. The four "no" are not: 9 to 184 names were not settled on the way, none
  of them a name of the target.
- **The time of a question**, in seconds, from an empty dependency file:

  | Project | The first question | Each one after |
  |---|---|---|
  | httpx | 6.4 | 0.2 |
  | the 582-file Django project | 24.3 | 0.2 |
  | Django 5.1 | 254.8 | 0.3 |

  The first question runs the indexer (twice on Django, where it fails on one file and
  runs again without it). The goal for a second question on Django was about a second.
  A first history question (`origin`, `changes`) indexes the history, as `lineage`
  does: 15 s on httpx, 9 s on the 582-file project, and 0.1 s after. On Django's 3,000
  commits that indexing was stopped after sixteen minutes and a store already indexed
  was used; a question then takes 1.6 s.

**The twelve httpx answers against the answers measured before the build.** Six are
the same, list for list. Four `uses` answers differ by the constructors, which moved
from `answer` to `implied` (13 items). Two `users` answers hold one more place in the
remainder: the decorator that declares a property's second part, which is a name of
the index on no name of any definition. That is the design's fourth kind of remainder
place, which the measurement's throwaway code did not make.

**All 44 public answers of `users`, `uses` and `reach` against those measured before
the build.** No answer gained or lost a user or a use, apart from the constructors
now in `implied` (26 items over the 8 `uses` answers). The other differences:

- Three more places on no name, on Django: the module path of an import written inside
  the function.
- `files_not_read` is 0 where it was 1 for the 20 questions of the new key and the 4
  `uses` questions on Django: the file with the syntax error is counted only where it
  bears on the question, not for every question on the tree.
- The one place in the file not covered is given with its definition, not the file.
- `reach`: a "no" carries the number of names not settled on the way and is not
  complete (the two on httpx said complete before); a "yes" on Django is complete.

**The other four commands against the exams' keys** (22 questions, two public exams).
As listed, 12 equal their key, as before the build; two `copies` answers changed
places, since `copies` has no size floor: it now finds two small methods the floor of
`dupes` had hidden, and it now lists three small classes the floor had also hidden.
The ten that differ:

- seven `changed` answers, for the readings the design's section 16 describes (the
  module itself, nested classes, a reordered class); with the items of kind `module`
  and of change `reordered` left out, seven of the eight `changed` answers equal their
  key, and the eighth holds six nested classes and lacks the class written inside a
  top-level `if`;
- one `origin` and one address at a tag, where the matcher does not follow a
  definition into another file (known, queued apart);
- one `copies`: the three classes differ only by their docstring, which the engine's
  shape leaves out and the exam's rule counts. The answer's note says so.

The whole-branch review read the seven tasks' work against the design. It found two
answers that said complete and were not (a use through a re-exported alias, and
"does this module depend on that one") and five lesser faults; one wave of fixes
followed and a second reviewer checked it. 1,306 tests pass; the linter, the formatter
and the language-neutral check are clean.

## Bar 3, run on 8 December

The Django exam's 24 questions, in the same two batches of twelve, were given to the
two models used so far with the built commands: the release binary of `main`, through
a wrapper that fixes the repository and the warm store of the measurement. One run an
arm, as before. The reading runs are those of 3 December and were not run again.
Tokens are the size of each batch's context at its last step, summed over the two
batches, and minutes are the two batches' times summed: the counts of the table in
section 15 of the design, checked against those runs' records.

| Model | Arm | Tokens | Of reading | Minutes | Questions right | List items missed, false |
|---|---|---|---|---|---|---|
| mid-priced | reading | 239k | | 8.4 | 23 | 0, 16 |
| mid-priced | answer files standing in (4 December) | 179k | 75% | 2.2 | 16 | 2, 14 |
| mid-priced | **the commands** | **160k** | **67%** | 2.3 | **19** | 2, 8 |
| cheapest | reading | 314k | | 22.5 | 24 | 0, 0 |
| cheapest | answer files standing in (4 December) | 221k | 70% | 3.6 | 18 | 2, 8 |
| cheapest | **the commands** | **247k** | **79%** | 7.8 | **19** | 2, 2 |

**Bar 3 is not met, on either half.**

- **Tokens:** 67 and 79 percent of reading, where the bar is 50.
- **Items wrong:** the mid-priced model has fewer list items wrong than its reading
  run (10 against 16, the 16 all in one question) and four more questions wrong. The
  cheapest has 4 list items wrong where its reading run had none. Both also got the
  `origin` question Q14 wrong, which is no list.

**What the tokens are made of.** Every batch stands at 47,000 tokens before it reads
its first question: the agent harness's own instructions and tools (48,400 on
3 December). Over two batches that is 94k, 39 percent of the mid-priced reading run.
Half of that run is 120k, which leaves 26k for reading the 24 questions (about 9k, by
the size of the file), writing the answers (about 8k) and everything the commands
print. Net of the fixed start the runs are 66k against 142k of reading (46 percent)
for the mid-priced model, and 153k against 217k (70 percent) for the cheapest. The
bar is on the whole count; the net figures are reported and are not the bar. The
cheapest model made 46 tool calls and wrote 153k tokens of its own over its two
batches; the mid-priced made 21 and wrote 21k.

**The questions lost**, each by its cause:

| Question | Lost by | Cause |
|---|---|---|
| Q10, Q11 `uses` | both | The command lists one definition the key lacks (`LazyObject.__reduce__`; `Template.render`). Section 16 of the design judged the key wrong on Q10 and arguable on Q11; the key was not changed |
| Q14 `origin` | both | The engine: a function that became a method in another file is not followed back to its first commit (queued) |
| Q18 `changed` | both | The engine: a class written inside a top-level `if` is no definition (queued), so one item is missed. The mid-priced model also kept six nested `Meta` classes that the question's rules leave out; the cheapest left them out |
| Q19 `changed` | mid-priced | It left out the one item marked `references_updated`, a function whose only change is a renamed constant it reads, which the key counts. The prompt, after the command's own note, calls such an item one that "differs only by names that were renamed elsewhere" |
| Q06 `users` | cheapest | It dropped one item of the command's settled answer, a module's bare path |

Every `users` and `reach` answer the commands gave equals its key. Against the runs
with the answer files standing in, the mid-priced model now has Q15, Q17 and Q20
right; the cheapest now has Q15 and Q19 right and has lost Q06. Were the key changed
on Q10 and Q11 as section 16 judged, each model would have 21 right.

**What the arm was told.** The prompt is the stand-in arm's, brought to the built
commands: their text output and `--remainder`, `--all`, `--json`; what `implied`,
the kinds of `changed` and of `changes`, and a `reach` "no" with names not settled
mean; and, as before, to take what a command has settled as right, to decide only the
remainder, and to apply the question's own rules to what is listed. The prompt, the
wrapper and the answers are under `target/demo/exp7/` and are not committed, as the
exam material is not.

**Not settled by one run an arm:** how far two runs of the same arm differ. Three runs
an arm is a proposal of section 14 that the owner has not taken up.

## What the build changed in the design

Ten amendments, in the design's section 17 and marked where they apply. They are the
builder's rulings and wait for the owner.

1. **`users` of a module is refused.** A module has no name of its own to look for, and
   the answer said complete over three empty lists.
2. **In `uses` and `reach` a target stands for itself and everything inside it.** A
   class with its members, a module with everything in it. As designed, "does module A
   depend on B" was a "no" marked complete.
3. **A place the engine turned away keeps what it was turned away from**, and goes to
   the remainder when that is the target; and a name the target is imported under in
   any file is looked for in every file. As designed, a use through a re-exported
   alias was in no list.
4. **A file read with a syntax error counts as not read** for `complete`, where it
   bears on the question.
5. **`reach` has no `elsewhere`**; its remainder counts every name not settled on the
   way and lists those that might name the target; a "no" is complete only when
   nothing on the way is unsettled; between two languages it is a "no" marked complete,
   with a note.
6. **`changed` and `copies` are not complete when a file of the language was left
   unread**, where the design said "always complete".
7. **`changes --since` on a shallow history is not complete** when a commit it lists
   holds a creation.
8. **`changed` writes its path from the repository's root**; a path that is the root
   is as no path.
9. **`copies` compares shapes with no size floor**, and lists the other writing of a
   definition written twice with the same code.
10. **What is kept between calls is the table of names**, and the dependency file's
    schema is 3. A question runs the indexer when nothing is stored for the tree.

## Not built

- **The places of `elsewhere` on request.** The design's 6.2 offers them; the counts
  by what each place was resolved to are built, a flag that lists the places is not.
  No bar needed it. It is owed.

## Known limits

- **`users` over a whole tree is never complete when the tree holds a file left
  unread**: ignored, too large, or with a syntax error. Django has one such file.
  With a path that leaves the file out the answer can be complete.
- **`users` takes one path.** Three of the new key's questions name two directories;
  each was asked as two commands.
- **`changed` and `copies` count a file with a syntax error as read**, so they can say
  complete over one.
- **A call across two languages** is a "no" from `reach`, marked complete: the engine
  follows no name from one language to another.
- **A definition written twice whose one writing calls itself** is not said to reach
  itself.
- **On a shallow clone, a definition truly created after the revision** makes
  `changes --since` not complete.
- **The kept table has no checksum**, as the positions beside it have none.
- The limits of the design's 6.2 stand: names not written, and what runs through an
  override, a descriptor, a signal or a template, are not covered, and every answer
  says so.

## What is left

- **Bar 3 is not met** (above). What to do about it is the owner's: the bar as
  written, the fixed start of every run that it counts, and the two engine limits
  that lose Q14 and Q18.
- **Listing the places of `elsewhere`.**
- Queued apart, and not touched by this build: a definition the matcher does not
  follow into another file, and a class written inside a top-level `if`.
