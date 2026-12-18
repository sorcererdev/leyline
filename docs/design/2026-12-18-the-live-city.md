# The live city

Approved by the owner on 18 December 2026, after its builder check. The owner asked
for it on 17 December after the first demo ("the code changing is read by the city and updates in
real time, both for edits in an IDE and for edits done by an agent") and chose on 18
December how it is built: the command stays running and serves the page, made so that an
editor can feed it later (the first row of Approaches). The owner also decided on 18
December the seven points under "Decided by the owner": three when the draft was
written, four after its builder check. Everything else here was the designer's
proposal, which the owner approved with the rest. It adds to `docs/design/2026-12-09-city-of-a-change.md`, which is built.

It is the first of three pieces the owner described together. The other two get designs
of their own after it: which of what a change reaches has no test behind it, and a plan
drawn on the city before its code exists (see "Later").

## Why

The city answers "what did this change touch" for a change that is finished: someone
runs a command and opens a page. The owner wants it open while the work happens, on a
second screen, to see what the work in hand is doing and what it reaches, whether the
edits come from an editor or from an agent. Today every look is a command and a reload,
and a reload loses the place.

## Goals

- One command keeps a city of the working folder against the last commit open and
  current. Nothing else is run to refresh it.
- An edit saved by an editor and an edit written by an agent reach the city the same
  way, with no plugin and nothing to set up in either.
- The open page keeps its place when a new answer arrives: its zoom, what is chosen, the
  panel's width.
- What the page shows after the saves stop is exactly what `leyline city` would give if
  run then. While what the edits reach is still being worked out, it is exactly what
  `leyline city` without `--deps` would give, and the page says so (the proposal, 9).
- A source of text other than the disk, an editor's unsaved buffers, can be added later
  without changing what the page is given.

## Not goals

- Text that is not saved. An agent that edits open buffers without saving is not seen
  until the save. That is approach C, later.
- Saying who made an edit.
- Anything but the last commit as the first revision (see "Decided by the owner", 1).
- A view from another machine.
- A layout that holds its place as definitions are added. Positions are still a function
  of the two trees, so adding a definition can move its neighbours.
- How a change is made visible as it arrives: colour, motion, highlight. The look is the
  owner's and is not designed here. This design gives the page what it needs to know
  which things are new in an answer, and stops there.
- Another page written to a file. What `leyline city` without the new option writes
  and returns is unchanged, byte for byte, but for the script inside `city.html`: that
  script is made able to draw a second description, and what the written page shows
  and does stays as it is (the plan's call 1, approved by the owner on 18 December).
  The description's format is unchanged too (decision 4).
- Windows and macOS in CI. They come with part 2 of meeting the monorepo's rules
  (decision 5).

## What must not happen

- The page showing something `leyline city` would not show for the folder as it then
  stands, once the saves have stopped.
- A definition shown as removed because a file was caught half written or with a bracket
  left open.
- An answer shown as current when it is not, and the page not saying so: the command
  has stopped, a newer answer is being worked out, or the last answer could not be
  made.
- The repository's code reaching anything but a browser on the same machine that was
  given the address the command printed.
- Answers piling up behind a burst of saves, so that the page falls further and further
  behind the folder.
- The command writing into the working tree.

## What the engine has today

- `leyline city` with no revision draws HEAD against the working folder. With `--deps` it
  lights what the edits reach, from HEAD's dependency half, with no indexer run on the
  folder (`docs/design/2026-12-15-what-a-folder-edit-reaches.md`).
- Measured on 17 and 18 December, for one edited definition, each run a fresh process:

  | | httpx (60 files) | Django 5.1 (2,788 files) |
  |---|---|---|
  | `leyline city`, folder against HEAD, warm store | about 0.6 s | 2.9 to 3.3 s |
  | The same with `--deps` | about 0.6 s | 3.5 to 3.8 s |
  | The description | 1.5 MB | 15.5 MB |
  | First answer with nothing stored (the history is indexed) | about 15 s | about 85 s |
  | First time at a HEAD with `--deps` (the indexer runs) | about 30 s | 145 to 200 s |

  So on a small repository an answer is there well inside a second, and on a large one
  it is three to four seconds, nearly all of it spent making the whole description
  again for one changed definition. The first answer of all is far slower: every city
  answer needs the history indexed, and with `--deps` the indexer run besides.
- **How `leyline city` fails today.** With `--deps`, when HEAD's dependency half is not
  stored it waits for the indexer, up to `--indexer-budget` (600 seconds unless said);
  when the half cannot be had it writes nothing and exits 1, saying to leave out
  `--deps`. It has no answer that says the reach is still being worked out: the
  description's notes are a fixed list (`docs/json.md`). It also exits 1 when the code
  is over `--code-limit`, when one file takes longer than `--file-budget`, when the
  store stays busy for 5 seconds, in a sparse checkout, and for an ignore file over
  1 MB.
- A file of the folder with a syntax error is not read as changed: the description
  carries it as `broken`, draws it as it stood at the last commit, and says so
  (`docs/json.md`). The same holds for a file that is `held`.
- The page is one file with its description inside it, and has no way to be given
  another. It exposes `window.leylineCity` to its tests.
- The command's arguments are `A B PATH`, and a lone argument is read as a revision.
- Each command opens the store for itself, reads the folder once, and ends. The store
  lets several processes read while one writes in short steps. The indexer holds a lock
  on the tree it reads, and another command that needs the indexer for the same tree
  waits for it.
- The engine has no file watcher, no server, nothing that keeps running, and nothing
  that handles an interrupt. The city's crate depends on `serde`, `serde_json` and
  `similar` only. The code that differs by operating system is in four crates, and CI
  runs on Linux only.
- `docs/decisions.md` lists, as proposed and not confirmed, "one viewer bundle served on
  localhost: a browser tab beside any editor first". This design is that, for the city.

## Approaches

| Question | Chosen | Set aside | Why |
|---|---|---|---|
| How the page stays current | The command keeps running, watches the folder and serves the page on this machine; the open page is given each new answer and redraws in place (the owner's choice, 18 December) | The command rewrites the file and the page reloads itself | A reload loses the zoom and what is chosen and redraws everything, which works against watching |
| | | An editor plugin feeds the city | The only way to see unsaved text, but a plugin for each editor and the unsaved-text work besides, and nothing for an agent outside the editor. Kept possible, for later |
| What is sent on a change | The whole description | Only what differs from the last one | One shape for the file, for `--json` and for the live page, and one test of equality. It stays on the machine. On Django it is 15.5 MB each time, which is the cost of this choice (see "Decided by the owner", 3) |
| What tells the page which things are new | The page compares the answer it has with the one that arrives, by address and `shape` | The engine sends a list of what differs | The page already holds both. Nothing new can then disagree with the description |
| What the page is given while the reach is worked out | The description `leyline city` gives without `--deps`, with the state of the reach beside it (decision 4) | A new status and note inside the description | The description's format stays as it is, and each answer still equals one that the command gives |

## The proposal

1. **The command.** `leyline city --watch [PATH]`. With `--watch` a lone argument is the
   path, not a revision: the command takes no revision, and is always HEAD against the
   working folder. It takes the city's options for the folder (`--deps`, `--no-code`,
   `--code-limit`, `--indexer-budget`) and the options every command takes (`-C`,
   `--store`, `--ignore-file`, `--file-budget`). It prints the address to open at once,
   before the first answer, and runs until it is stopped. It writes no page and no
   description to disk; `--out` and `--json` are refused with it.
2. **What is watched.** The working tree as the engine walks it: the files it reads,
   and the ignore files that decide which those are, so that an edit to an ignore file
   is a change. With `--deps`, also the files the indexer is shown that are of no
   language. And HEAD: when a commit is made or another branch is checked out, the
   first revision is the new HEAD and a new answer is made.
3. **When an answer is made.** After a change, the command waits for a short fixed quiet
   time and then works out one answer. While it works, any further change asks for
   exactly one more answer, made when the first is done, of the folder as it then
   stands. There is never more than one answer waiting. The store is opened afresh for
   each answer.
4. **What an answer is.** The description `leyline city --json` would give at that
   moment, unchanged: with `--deps` when the reach is had, without it while it is not
   (9). What belongs to the stream and not to the answer travels beside it, so that the
   description stays comparable byte for byte: its number in order, when it was made,
   whether the reach is in it, being worked out or could not be had and why, and, for
   an answer that could not be made, the engine's message.
5. **A file caught mid-save or broken** is handled as today: it is `broken` or `held`,
   drawn as at the last commit, and said. Nothing is added for it.
6. **The page keeps its place.** When an answer arrives the page keeps its zoom and its
   panel's width. What is chosen stays chosen, by address; if that address is no longer
   on the map, nothing is chosen and the panel says by a fixed label that it is gone.
   The list keeps its scroll where it can.
7. **The page knows what is new.** It compares the arriving description with the one it
   holds and has, for the look to use, the addresses that are new, gone, or of another
   kind or `shape` than before. This step draws nothing with them.
8. **The page says whether it is current.** Five states, each a fixed label:
   - working out the first answer (decision 6);
   - following the folder;
   - a newer answer is being worked out;
   - the last answer could not be made: the engine's message, and the answer shown is
     the one before it (decision 4);
   - no longer following, because the command has stopped. This is the one line the
     page writes that the engine did not send, since only the page can know it.

   Beside the state, with `--deps`: the reach is shown; the reach is being worked out;
   or the reach could not be had, with the engine's reason.
9. **With `--deps`, when the reach is not yet had** (at the start, and when HEAD
   moves), the indexer may take seconds to minutes. The answer without the reach is
   sent at once, the description `leyline city` gives without `--deps`, and beside it
   that the reach is being worked out. Answers without the reach go on arriving for
   each edit while the indexer runs. When it is done the answers carry the reach. If
   the indexer fails, the answers stay without the reach, with the engine's reason
   beside them, until HEAD moves again. If HEAD moves while the indexer runs, that run
   is left to finish, since what it stores is HEAD's dependency half for that commit,
   and the run for the new HEAD starts after it. At most one run waits. Nothing is
   cancelled in this part (decision 6).
10. **When an answer cannot be made** (a file over its budget, the code over its limit,
    the store busy too long), the command does not stop. The page keeps the last answer
    that was made and says that the last one failed, with the engine's message. The
    next change is tried as any other. The command stops only when no answer can ever
    be made: there is no repository, or an option is refused.
11. **The server.** It listens on the loopback address only, on a free port unless
    `--port` names one. There is no option to listen elsewhere. The address it prints
    carries a token made for this run, and nothing is served without it. It answers
    only requests whose `Host` is the loopback address and its port, and whose `Origin`,
    when one is sent, is its own. It sends no header that lets another origin read its
    answers, and takes no request that changes anything. It serves the page, the
    current answer, and the stream of answers to come (decision 7).
12. **Where text comes from is one seam.** The part that says "these paths may have
    changed" and the part that gives a path's bytes are behind one interface, with the
    disk as its only implementation. An editor that supplies unsaved text is a second
    implementation later, and nothing after that seam changes.

## The designer's calls

- **No answer on a timer.** An answer is made only when something changed.
- **The store is shared as today.** Another `leyline` command run in the same
  repository while the city watches (a `rename`, for one) works, and its edits arrive
  on the page like any other. One that needs the indexer for the tree the city is
  indexing waits for that run, as two commands do today.
- **One page or several.** Any number of tabs may be open; each is given the same
  answers.
- **Stopping.** The command stops on an interrupt and leaves nothing behind but the
  store: an indexer run in flight is stopped and its temporary files are removed.
  Today nothing handles an interrupt, so this is new work in the part that runs the
  indexer.
- **A lone argument is the path** when `--watch` is given (the proposal, 1).
- **An edit to an ignore file is a change** (the proposal, 2).

## How it is judged

1. **It equals the command.** On `encode/httpx`, for a fixed sequence of edits (a body
   edited, a definition added, one removed, a file renamed, a commit made), after each
   one settles the answer served equals `leyline city --json` run then, byte for byte.
   With `--deps`, the answer sent while the reach is worked out equals the command's
   without `--deps`, and the one after equals the command's with it. A test compares
   them.
2. **A burst gives few answers.** Fifty files written within a second give at most two
   answers, and the last equals the command's.
3. **Nothing is shown removed for a broken file.** A file saved with a bracket left open
   leaves its definitions drawn as at the last commit, and the answer says the file was
   not read.
4. **The page keeps its place.** The page-script test gives a page a second description:
   the zoom and the chosen address are kept; a chosen address that is gone is cleared
   with its label; the addresses the page reports as new are exactly those that differ.
5. **The page says when it is not current.** The test stops the stream and finds the
   label. A page opened before the first answer says it is being worked out. An edit
   that puts the code over `--code-limit` leaves the answer before it on the page, with
   the engine's message; the next edit that brings it under is answered.
6. **Only this machine, and only with the token.** A request with another `Host`, with
   another `Origin`, or without the run's token is refused, and the listener is on the
   loopback address. A test checks each.
7. **The time from a save to the page.** Measured and reported on httpx and on Django,
   with and without `--deps`, with the quiet time counted, and the time to the first
   answer with nothing stored. No bar is set before the first measurement.
8. **Left running.** An hour with an edit every few seconds: the memory the command
   holds is reported at the start and the end.
9. **Stopped cleanly.** An interrupt during an indexer run leaves no process and no
   temporary file behind.
10. **The owner's look.** The owner keeps it open while an agent works for ten minutes
    and says whether what the page showed is what happened.

Linux and macOS are judged here. Windows is judged in part 2 of meeting the monorepo's
rules, with the cases this design adds to it: a file that refuses to be read while it is
being saved, and a store that cannot be made again while the command holds it open.

## Left to the builder

- How the folder is watched and how the server is made, so long as the repository gains
  no code of its own that differs by operating system (decision 5).
- How answers reach the page, and the shape of what travels beside a description.
- The quiet time, with the measurement behind it.
- The option's name and the wording of the fixed labels.
- Which crate holds the watching and the serving.

**New dependencies.** A plan most likely needs a crate that watches files (`notify`),
one that catches an interrupt (`ctrlc`), and either a small server (`tiny_http`) or a
stream of events written by hand on the standard library's listener. The plan names
them, and the owner sees them with the plan.

## Decided by the owner, 18 December 2026

The first three points were put to the owner with a proposal each when the draft was
written, and the owner accepted all three. The last four came from the builder check,
were put to the owner the same way, and the owner accepted all four.

1. **The first revision is always the last commit.** So after each commit the map is
   empty until the next edit. The other way, a map of everything since the branch left
   `main`, would keep a session's work in view across commits, but the engine gives
   what a folder edit reaches only against HEAD
   (`docs/design/2026-12-15-what-a-folder-edit-reaches.md`, "Only HEAD as the first
   revision"), so it needs engine work first. Decided: HEAD now, and the other as a step
   of its own if it is wanted.
2. **Whether the reach is on by default when watching.** Decided: `--deps` stays an
   option, as for `leyline city`.
3. **How fast is fast enough on a large repository.** As measured, this design is
   live on httpx and three to four seconds behind on Django. A command that keeps
   running can keep what it read in memory and need not start again each time, so the
   build may do better; how much is not known until it is measured (judgment 7). Going
   further, by making only the changed part of the description again and sending only
   that, is a larger step that gives up the one shape and the simple test of equality.
   Decided: build this design, measure, and decide then whether that step is wanted.
4. **When an answer cannot be made the way `leyline city` makes it.** Decided: the
   description's format does not change. While the reach is being worked out, the page
   is given the answer `leyline city` gives without `--deps`, and that the reach is
   being worked out travels beside it, not in it. If the indexer fails, the page stays
   on that answer with the engine's reason beside it. For any other failure the command
   keeps running, and the page keeps the last answer that was made and says that the
   last one failed, with the engine's message. The command stops only when no answer
   can ever be made.
5. **Before part 2, and where the code that differs by operating system goes.**
   Decided: the live city is built now. The repository gains no such code of its own:
   the watcher, the socket and the interrupt come from crates. The Windows cases are
   tested when part 2 brings the runners, and part 2 grows by them.
6. **Before the first answer, and the indexer beside edits.** Decided: the address is
   printed at once, and the page opens saying it is working out the first answer, with
   the engine's line of progress. With `--deps` the indexer runs beside the answers. If
   HEAD moves during a run, the run finishes and at most one more waits; nothing is
   cancelled in this part. The engine has no line of progress while it indexes the
   history, and none is added in this part: the page says only that the first answer
   is being worked out (the plan's call 2, approved by the owner on 18 December).
7. **Whether this machine only is enough.** Decided: the printed address carries a
   token made for the run, and the server checks where a request says it comes from.

## Later, not designed here

- **Unsaved text from an editor** (approach C), through the seam of step 12.
  `docs/design/2026-12-08-live-text-and-authorship-records.md` is the draft that bears on
  it.
- **Who made an edit.** The monorepo's tools note each edit they land before they send
  it; that record could tell an agent's edit from a person's.
- **What a change reaches that no test stands behind,** the second of the owner's three
  pieces.
- **A plan drawn on the city before its code exists,** the third: any plan as it is
  written, its mentions of code resolved by fixed rules, with the city's address as an
  optional exact form.
- **The look of a change arriving,** which is the owner's.
- **Keys to move about the city.**
- **Stopping an indexer run that is no longer wanted** when HEAD moves (decision 6).
