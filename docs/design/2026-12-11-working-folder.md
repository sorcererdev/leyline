# The working folder as a revision

Design, 11 December 2026. Status: **approved by the owner on 11 December 2026; built
on 14 December 2026**. The outcome is
`docs/plans/2026-12-11-working-folder-outcome.md`. The build amended sections 2, 3 and
6; each amendment is marked "Amended in the build" and is the builder's and the
controller's, not yet the owner's. The
plan is `docs/plans/2026-12-11-working-folder.md`. It takes the section "The
first step: the working folder" of the draft on live text
(`2026-12-08-live-text-and-authorship-records.md`, not committed) and makes it a design
that can be built. The owner's choices of 8 and 9 December recorded there are kept,
but for one that the owner changed on 11 December (section 5); what this document adds
is marked as the designer's. It has had a builder check, whose answers are worked in.

## Why

Every question the engine answers is asked of a commit. Work that is not committed
cannot be asked about: what an agent has just edited, what a person is half-way through.
To see what a change touched, it has to be committed first.

Three things wait on this:

- the city of a change, whose first version is to show work that is not committed;
- the first demo, whose last beat is the city on the working folder after an agent's
  edit, with a definition's history followed through a rename that is not committed yet;
- a rename command, drafted, which edits the folder and then reads back what it did.

## Goals

- The working folder can be named wherever one revision is read, and as the later of two
  revisions that are compared.
- A definition edited, renamed or moved in the folder keeps its lineage. Its history
  reads as it will once the work is committed, with the uncommitted step last.
- The same contents of the folder give the same answer, byte for byte.
- A folder with nothing changed answers as HEAD does.
- No answer about a commit changes, whatever state the folder is in.

## Not goals

- Text that is not saved, and speed at each keystroke. Both need a process that stays
  running and are designed when there is an editor to drive it.
- The staging area. It is not read.
- An index of the folder's dependencies. Dependency answers come from HEAD's (see 6).
- Anything kept about the folder between two commands.
- Authorship records.

## What must not happen

- A definition reported as deleted because a bracket was left open.
- A dependency answer about an edited definition given as settled when it rests on
  HEAD's index.
- The engine writing into the working folder, or into git's objects or references.
- A file outside the working folder being read through a link.
- An answer about a commit that differs because the folder is not clean.

## Approaches

1. **The folder is a commit on top of HEAD that is never stored.** Chosen (the owner's
   decision 4 of 8 December). The engine does for the folder what it does for a commit
   whose only parent is HEAD, keeps the result for the length of the command and drops
   it. Every command then reads HEAD with that on top. Lineage works, nothing is written
   to git, and the same code later takes an editor's buffers in place of files.
2. **Write a real commit of the folder into git, unreferenced, and ask about that.** No
   new reading path at all. But a question would write objects into the user's
   repository, and the store would fill with the lineages of commits nobody made.
3. **Compare two trees with no lineage on the folder's side.** Enough for `defs` and
   `changed`. `lineage`, `changes` and `origin` could not be asked of the folder, and
   the demo's last beat needs them.

## Decisions

### 1. The word

`WORKTREE`, written where a revision is written, names the working folder (the owner's
choice that it is asked for by name; the word is the designer's).

- `--at WORKTREE` on `defs`, `show`, `lineage`, `dupes`, `users`, `uses`, `reach`,
  `changes`, `origin` and `copies`.
- As the second revision of `changed` and `diff`: `changed HEAD WORKTREE`,
  `diff v1.2 WORKTREE`.
- `changed` with no revision at all means `changed HEAD WORKTREE` (the owner's choice).
  With one argument it is an error, as today, so the short form cannot be kept to a
  path: that is written `changed HEAD WORKTREE PATH`.
- **HEAD stays the default everywhere else** (the owner's choice). `diff A` still
  compares `A` with HEAD.

The designer's calls:

- The word is exactly `WORKTREE`, in capitals. A branch or tag of that name is reached
  by a longer spelling (`refs/heads/WORKTREE`).
- It is refused, with a message that says what is accepted, as the first revision of
  `changed` and `diff`, as `--since` of `changes`, and by `index`.
- In a repository with no working folder it is an error that says so. In a repository
  with no commits the error is today's.
- With sparse checkout switched on it is refused: the files git left out would read as
  deleted.

### 2. What the folder is

The files as they are on disk under the root of the working folder the command runs in,
which is a linked working tree's own root when it runs in one. HEAD is that folder's
HEAD.

The designer's calls, put to the owner on 9 December and not objected to:

- The staging area is not read.
- A file git does not track is read unless git ignores it. Git's own rules decide that:
  the `.gitignore` files in the folder, the repository's `info/exclude`, and the user's
  global excludes file. A file that is in HEAD is read whatever those say.
- The engine's own ignore file applies as it does to a commit.

Added here, the designer's:

- Everything a commit's listing leaves out is left out the same way: links are not
  followed or read, a directory that is another repository is not entered, a path that
  is not UTF-8 is skipped, a file over the size limit counts as absent.
- **Bytes are read as they are on disk.** No line-ending conversion and no filter is
  applied. On a checkout that converts line endings, every converted file differs from
  HEAD's in bytes; its definitions hash the same, so none is reported as changed, but
  byte positions differ and the file counts as changed in formatting only. Cost if
  wrong: the second bar under "How it is judged" does not hold on such a checkout.
- A file is changed when the hash of its bytes, taken as git takes a file's in this
  repository, differs from the hash of HEAD's file. Each file is read once; the answer
  is about what was read.

Amended in the build:

- **Names are compared as git compares them in this repository.** Under
  `core.precomposeUnicode` a decomposed name on disk is HEAD's composed one; under
  `core.ignoreCase` a name that differs from a path of HEAD in the case of ASCII letters
  only is that path, in HEAD's spelling. So a rename in letter case alone is not seen on
  a file system that folds case, until it is committed.
- The excludes file is the one git's configuration resolves (`core.excludesFile`, the
  repository's setting before the user's), and under `core.ignoreCase` its patterns
  match without regard to case. One difference from git is known: a path the excludes
  file matches by letter case alone is left out even where a `.gitignore` takes it back.
- **No name of HEAD's tree leads the read out of the folder.** A path of HEAD with a
  component `..`, `.` or `.git`, or one reached through a link or inside another
  repository, is not read.
- A file HEAD has that cannot be read (a link in its place, no permission) is counted
  as a commit counts a file it skips; the answer is not `complete`.

### 3. A commit that is never stored

For the files that differ from HEAD (changed, new, or gone), the engine runs the whole
step it runs for a commit with one parent when it indexes history: the matcher, from
HEAD to the folder, the search for what a new definition was copied from, and the
events. Each definition of the folder continues one of HEAD's, with that one's lineage,
or is new. The result is one record, as a commit's, held in memory.

- The folder has one parent, HEAD, whatever git is in the middle of. The rules for a
  merge do not apply.
- A link the step guessed is a guess wherever a commit's would be: in `changed` and
  `diff` it supplies no rename, and it carries its score.
- The events of the step take the definitions' names from the folder's files.
- **Nothing about the folder goes into the lineage store.** Definitions are cached by
  the hash of their file's content, as now, so the same file is parsed once.
- A definition that is new in the folder has a lineage id that is a function of HEAD
  and its address, so it is the same from one command to the next while HEAD stands. It
  is not the id the definition will have once committed, because that one is made from
  the commit's id. `docs/json.md` says so.

**A command indexes history for the folder only if it does so for a commit.** `lineage`,
`changes`, `origin`, `copies`, `changed` and `diff` index HEAD's history first, as they
do today, and run the step. `defs` reads the folder's definitions and runs no step.
Amended in the build: `dupes` indexes HEAD's history and runs the step, at the folder
as at a commit, because it reads each definition's lineage; the sentence first written
here had it beside `defs`. `show` gives the definition's lineage when HEAD's history is stored, and `null`
when it is not, as today. The one exception: `users`, `uses` and `reach` index HEAD's
history when asked of the folder, which they do not for a commit, because they have to
know which definition at HEAD each definition of the folder continues (section 6).
Found while planning, the designer's.

### 4. What the commands answer

Each command answers about the folder as it would about that commit, with these
differences:

- Where an answer names its revision by a commit id (`commit`, `at`, `to`), it says
  `"WORKTREE"`, and a key `base` is added with HEAD's full id.
- In `lineage`, `changes` and `origin`, what the folder did to the definition is the
  last step. Its `commit` is `"WORKTREE"` and its `time` is `null`. In text it reads
  `not committed` where a commit and a date would stand.
- `changed A WORKTREE` and `diff A WORKTREE` pair definitions through lineage from `A`
  to HEAD and on to the folder, as two commits are paired.
- **`diff A WORKTREE` does not look for changes through a dependency** (the
  designer's call). It answers as with `--no-deps`, and its first line says the
  dependency half is not asked for the working folder. What depends on an edit is asked
  with `users` and `reach` (see 6); drawing it is the city's design.
- **`show --at WORKTREE` gives no uses and no users** (the designer's call): its
  dependency part is `unavailable`, with a reason that names `users` and `uses`, and
  `--deps` with `WORKTREE` is refused. Cost if wrong: `show` at the folder says less
  than `show` at a commit.
- New keys are added after the existing ones, and only in answers about the folder. An
  answer about a commit is byte for byte what it is today.

### 5. A file with a syntax error

**In this step a file is read whole or held whole** (the owner's choice, 11 December).

It replaces the call of 9 December, which applied the owner's decision 4 of 8 December
(live text is read per definition) to the working folder: a definition with an error
inside it would fall back to its reading at HEAD. The builder check found that the
rule does not hold together for one command. An error anywhere in a file is inside the
file's module, and an error in a method is inside its class, so both would be held
while their healthy members are read afresh. A function renamed in a file that has an
error elsewhere would come out as the old name held and the new name created.

- A file of the folder with no syntax error is read as it is. A definition missing from
  it is gone or moved.
- **A file with a syntax error that HEAD has at the same path is held**: every
  definition in it is given as HEAD has it, and the file counts as not changed.
- **A file with a syntax error that HEAD does not have at that path is not read.**

So nothing is reported as deleted because a bracket was left open, the matcher is given
good readings only, and no rule about halves of a file is needed. What it costs: a good
edit in a file that also holds an error is not seen until the file parses. An agent's
edit that leaves a saved file broken has a fault to fix first in any case. Reading per
definition belongs to the step with an editor, which has a memory of each definition's
last good reading and does not need HEAD to stand in for it.

The designer's, for what the answers say:

- Answers about the folder carry two more keys: `held`, the paths held, and `broken`,
  the paths not read. An answer with either is not `complete`.
- A file renamed and broken in one step has nothing at its new path to hold: it is not
  read, and the definitions of the old path are reported as removed. Cost: one wrong
  answer, marked not complete, until the file parses.

Nothing changes for a commit: a committed file with a syntax error is read as today.

### 6. Dependency questions

The owner's choice: they answer from HEAD's index and say which definitions were edited
since.

`users`, `uses` and `reach` are computed on HEAD's dependency half. A target is
resolved among the folder's definitions, as every command resolves a target at its
revision; the question is then asked of the definition at HEAD that it continues, and
each address in the answer is written as it is in the folder. A definition removed in
the folder is left out. The `PATH` of `users` is a path of the folder. HEAD's half is
stored or the indexer runs on HEAD, as for a question at HEAD.

A definition is **edited** when `changed HEAD WORKTREE` gives it as `added`,
`body_changed` or `identifiers_changed`, or when it is in a file that is held. One that
only moved, was renamed, was reordered or had its references updated is not: what it
uses is carried over.

Answers carry a key `edited`: the edited definitions the answer cannot speak for. The
answer is not `complete` when it is not empty. Which definitions those are, the
designer's:

- **`users X`**: every edited definition that was a user of `X` at HEAD, or whose text
  in the folder writes `X`'s own name, as it is at HEAD or as it is in the folder. The
  own name is the last part of the address, as the engine already takes it. An edited
  definition that does neither cannot have become a user, short of what `not_covered`
  already lists. Every definition of a held file whose text on disk writes the name
  counts, since no definition of it could be read.
- **`uses X`**: `X`, and the definitions inside it, when edited.
- **`reach A B`**: for a `yes`, the edited definitions on the chain; for a `no`, the
  edited definitions among those reached.
- A target that is new in the folder has nothing at HEAD: the answer is empty (for
  `reach`, `no`), not complete, with the target in `edited`.

**Amended in the build.** The rule above left answers marked `complete` that the
commit the folder becomes would contradict. The design's intent binds over its rule: an
answer says which of its parts the folder's edits leave unsettled. So a definition
counts as edited when any of these holds:

- (a) it is `added`, `body_changed` or `identifiers_changed`, or in a held file (the
  rule above);
- (b) it is in another file than at HEAD;
- (c) it used at HEAD a definition the folder removed;
- (d) it used at HEAD a definition whose address changed, unless that one stayed in its
  file and the user writes its new name;
- (e) it is inside a definition edited by a, c or d (a module's or a class's members).

A name the indexer turned away at HEAD counts as a use of each of its candidates for c
and d. And per question:

- **`users X`**: "writes `X`'s name" is what the commit's own path reads: the texts it
  wants for `X`, and the names bound to `X` by an import or alias at HEAD, in any file.
  When `X` was renamed, a definition that was not a user and writes the new name
  counts, unless its references were updated and it wrote no such text at HEAD. A
  definition whose names cannot be had counts as writing the name.
- **`reach A B`**: also every edited definition inside `A` and inside each definition
  reached or on the chain, added ones included; on a `no`, `B` when its address
  changed. On a `yes` the chain shown is HEAD's.
- **A second key, `inputs_changed`.** The indexer is shown files no language claims
  (a stub beside a source file, for one). For the three questions at the folder each is
  hashed against HEAD's; one that differs is listed, and the answer is not `complete`.

Cost if wrong: answers at the folder are "not complete" more often than they need be,
most after an edit to a module's imports.

The places in `remainder` are HEAD's: each is given in the definition's address in the
folder, with its line at HEAD. A note in `notes` says the answer is from HEAD's half.

**The indexer is not run on the working folder in this step** (the designer's call; the
draft of 9 December had it as an option the user asks for). The demo does not need it,
and it needs its own answers on where the folder is copied to and what is kept. Cost if
wrong: one more option to design and build.

`dupes` and `copies` read definitions only, and answer for the folder as for a commit.

## How it is judged

1. **The same folder, the same answer.** Each command, run twice and with one thread and
   many, gives the same bytes.
2. **A clean folder answers as HEAD.** On httpx and on this repository at their pinned
   commits, checked out with no conversion, every command `--at WORKTREE` gives what
   `--at HEAD` gives but for the revision's name and `base`; `changed` lists nothing.
3. **The folder answers as the commit it becomes.** For fifty commits in a row of httpx
   and of this repository, merges left out: with the parent checked out and the
   commit's files put in the folder, `changed HEAD WORKTREE` gives the items of
   `changed PARENT COMMIT`, `defs --at WORKTREE` the definitions of `defs --at COMMIT`,
   and `lineage` of each changed definition the events `lineage --at COMMIT` gives,
   `copied_from` among them, but for the last step's `commit` and `time` and the id of
   a lineage the commit created. Commits that hold a file with a syntax error are
   counted and left out.
4. **Syntax errors.** Planted cases: an open bracket in one function of a file reports
   nothing deleted and nothing changed, and lists the file as held; a new file with an
   error is listed as broken; once the file parses, the answer is the plain one.
5. **Dependency answers say what they rest on.** Planted cases, with a stored half made
   by hand as the tests do today: an edited user is in `edited`; an edited definition
   that does not write the target's name is not; a renamed user is carried to its new
   address; a new target answers empty and not complete.
6. **Commits are untouched.** Every expected file is unchanged, and on frozen code the
   corpora indexed from nothing give the events they gave before.
7. **Time.** On Django, with five files edited, the time of `changed HEAD WORKTREE`
   and of `defs --at WORKTREE` is measured and reported, beside the same questions at
   HEAD.

## Left to the builder

- How the folder is listed, and how a file is known to be unchanged without reading it
  (git's index holds each file's size and times). New features of `gix`, or another
  crate from crates.io, may be used for git's ignore rules, its index and the sparse
  checkout setting; the `ignore` crate is already a dependency. A crate that has to be
  fetched is fetched by the controller, not by a builder.
- How the step that processes a commit is fed from disk.
- How the record of the step is held in memory, and what stands for a commit in its
  events. The matcher's rules and parameters do not change.
- How the lineage id of a new definition is made from HEAD and its address.
- The wording of messages and of the text output.
- The new keys' places in `docs/json.md`, and the readme's examples.

## Known after this

- A file added to the staging area by force, against an ignore rule, and not yet
  committed is not read.
- Definitions cached from the folder's files stay in the store. Nothing removes them
  today, nor those of commits.
- On a checkout that converts line endings every converted file is a changed file, so
  the times of bar 7 are a worst case there.
- A dependency answer does not see a name that resolves differently after the edit
  while its own text is unchanged (a definition of the same name added elsewhere). The
  note says the answer is from HEAD's half.

## Later, not designed here

- Reading a broken file per definition, with an editor's memory.
- Running the indexer on the folder, and the uses and users of `show` at the folder.
- The folder as the first of two revisions.
- Text that is not saved, supplied by an editor in place of files.
