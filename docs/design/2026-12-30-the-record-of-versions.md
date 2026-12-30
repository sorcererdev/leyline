# The record: every version of every definition, kept for good

Short design, 30 December 2026. Status: **the direction is decided by the owner** (the
first section). The form of the ids, in "What is in each id", was worked out while
building, and is for the owner to confirm before the first real data is written: after
that it cannot be changed.

## Decided

- **Every version of every definition is kept for good, with its text.** A version is
  recorded when a file is saved, when an agent changes it, when it changes on the disk,
  and when a commit is read; not only when it is committed. Each names the version or
  versions it came from.
- **The files stay the code that runs.** The record keeps code; it writes no file. An old
  version comes back as an ordinary edit of a file.
- **Local only for now, with a remote store kept possible.** Nothing is sent anywhere.
  What it asks of the format today: no id holds a machine, a path outside the repository
  or a number counted in one place.
- **No tables for other concepts.** Notes, reviews and the like are designed when their
  turn comes. The record fixes only what they will point at: a step.
- **The record lives in the user's own folder,** one for each project, and not inside
  `.git` ("Where it is").

## Why it is not the store

The store (`docs/store.md`) is a cache: worked out from git, and deleted on any doubt.
That stays right for it. The record cannot be worked out from anything, so it is a second
file with the opposite promise, in a crate of its own, `crates/leyline-record`. No code
there deletes the file, or a row of its texts, authors, steps and notes.

## The words

- A **text** is some exact bytes: of a definition, or of a whole file.
- A **step** says: here a definition got this text, going on from these steps, at this
  place. It is a fact about the code, not about a person.
- A **note** says who came to a step, when, and by what cause. A step has one or more.
- A **definition** is the chain of its steps. A file is one too: its name is empty.
- A **view** is one working folder's present state: the step each part of each file is at.

**What anything else points at is a step,** never a bare definition's id. A step says
which text was meant, and leads to its definition; and a definition's id can turn out to
be one of two for the same function (see "Not the same on two machines").

## A file in parts

A file is cut at its definitions. A part holds its own bytes, with a gap where each
definition directly inside it goes, so a class of fifty methods is not stored again for
an edit of one. Put together, the parts are the file's exact bytes: comments, layout,
bytes that are not UTF-8. A cut whose ranges do not nest is refused, and the file is then
kept as one part, as is a file of no language.

How a text is cut is a way to store it, and is in no id. It may differ between two
versions of the rules, and a migration may change it.

One trap: a file that is one definition and nothing else has the same bytes as that
definition, so the same id. The text is stored once, as the definition's; stored as "a
gap that holds itself" it could never be read.

## What is in each id

Every id is BLAKE3, 32 bytes, over the content and nothing else. The principle where
there was a choice: **splitting one thing in two can be mended later, by recording that
the two are one; two things under one id can never be told apart again.**

### A text: its exact bytes

Nothing is mixed in, not even the language. So the same code has the same id on every
machine, under every version of the rules, and however it was cut.

### An author: who, as fully as is known

- A **person**, by name and email address, as git writes them in a commit. A save names
  the person whose commits the folder would make, so a person's saves and commits are one
  author, on each of their machines, with nothing to set up. A fixed word such as "me"
  must never be used: two people's steps would be one author's, for good.
- An **agent**, by its program's name, a name of its session that lasts beyond the
  machine (not a number counted there), and the person it worked for.
- **Unknown**: a change found on the disk.

The author's id is of those words. A note holds the id only, and the words are stored
once beside it, so a name or an address can be erased later without touching a note.
A person who changes address is two authors until it is recorded that they are one. Name
and address are both in the id because many commits share an address that is nobody's.

### A step: text, parents, place

In this order, behind a tag and the encoding's version, every string after its length:

| In the id | Why |
|---|---|
| the text's id, or that the definition is **gone** | what it says |
| each parent: its step, how the step goes on from it (**went** on, or **came from** a copy or a split), and whether that is a guess; sorted by step | Through the parents an id holds everything before it. A guess is in the id so that nobody can drop the mark |
| the path from the repository's root, and the name in the file | the same function moved to two places on two branches is two steps |

The path is git's bytes for it, as they are: not composed or folded in any way. The name
comes from the language's rules, so rules that name a definition otherwise give its next
step another id; the steps that are there keep theirs.

### A note: author, time, cause

| In a note, and not in the step's id | Why not |
|---|---|
| the author's id | An agent writes a change, a person commits it, and a host squashes it under an address of its own. It is one change. With the author in the id it would be three steps, and machines that saw different ones of them would part for good. An erased author could also be guessed back out of the id |
| the time | Two machines that note one fact do so at two times |
| the cause: a save, an agent's change, the disk, a commit and which, that the text of an earlier step was **brought back**, and which, that it was there when the record **first saw** the file, that other rules **cut the file anew**, or that it came about **while the file was not cut** | A version saved, and then read by another machine from its commit, is one step. A commit's id changes with a rebase; what was written does not. A text brought back by a command is the text it would be if it were typed again |
| the language, the kind of definition, the fingerprint of the rules that cut it | they say what the rules made of it, and rules change |
| the score of each guess | the same |

**All notes are kept.** Putting a step that is there adds its note, unless that very note
is there. So does reading one record into another. No note is the right one: the earliest
is shown first.

**What this means: two people who write the same text, from the same step, at the same
place, made one step with two notes.** Both names stay, each with its time. What is given
up is only that there were two steps, and nothing about the code tells them apart.

### A definition: its first step

A step with no parent it *went on* from is a first step, and its id is the definition's.
Any other step belongs to the definition its parents belong to. Where a step joins two
(two people added the same function apart, and a merge made them one), it belongs to the
smaller id, so that every machine says the same. The record works this out: no caller
says it, so none can say it wrongly.

## How a change becomes steps

A caller hands in a **change**: some files, each with what it held **before** and **after**,
and who, when and why. Files that changed together are one change, so that a function moved
from one to another is followed.

One rule decides what is noted of it: **the record never says more than is known, and names
an author only for what the caller surely says they wrote.** What is noted is for good, and
a step that is nobody's can get a further note later; a wrong name stays.

- **The matcher is the one that follows git's history.** It is a pure function of the files
  that differ, as they were and as they are, and asks nothing of git. On the 142 commits of
  `sorcerer-ide`, handed in as changes, each of the 82,016 definitions of a changed file
  goes on from the one that `leyline index` says, or from none where it says none.
- **A part gets a step when its text or its place is new.** So does each container round it,
  since its text is new too. A text that is there already makes nothing.
- **A copy names its source** only if that is in a file of the same change. A function
  **split** in two is one that changed and a new one: the matcher does not tell a split.
- **A text that does not parse** makes one step, for the file. Its definitions stay at
  their last steps, and the next text that parses is matched against the last that did.
  Only the file's own steps say who changed it in between. So what is new by then is the
  author's if every change of the file since was theirs, and else nobody's, with the cause
  **while uncut**: many that nobody is known to have made are not one author's. An agent that
  mends its own text wrote it; a person who mends an agent's, or takes out the marks of a
  merge, did not.
- **A file renamed with the same text goes on,** also from one language to another, or from
  none. What is in it was not written by who renamed it, unless all of the file was. With
  another text and another language at once, it is a new file.
- **No two definitions of a file are at one place.** A key of TOML or JSON can be empty, as
  the file's own name is, or be written as the rules number a second one (`a`, `a`, `a#2`).
  A name that is taken gets the first number that is free.
- **What is gone** gets a step with no text: a file, and each definition in it. What has the
  same name in the same file later goes on from there, whatever its code is, as the matcher
  holds an address to be one definition from one text to the next.
- **When a language's rules change,** the last text is first cut by the new ones, and what
  that makes is noted as nobody's.

### The text from before

A file that the record has never seen was there before the first save of it. If the save
were all it is told, whoever saves would have written the whole file, for good. So a change
says what each file held when it began, and that is compared with what the record has last:

| The record has | What is noted first, by the author **unknown** |
|---|---|
| nothing of the file | each part of the text before, with the cause **first seen** |
| another text, since it was not told of a change | the difference, with the cause **the disk** |
| the same text | nothing |

Only what `after` has beyond `before` is then the author's. `before` says one of three
things:

| `before` | What it means |
|---|---|
| these bytes | as above |
| there was no file | all of it is the author's; a file that the record has there is first noted as gone, by nobody |
| not known | the author claims nothing: what differs from what the record has is nobody's, and the rest stays. That the file is gone cannot be said so: it is refused, as a read that failed twice looks the same |

- A folder that is new to the record, as a second clone of a project is, takes the steps
  that are there for the same text at the same place, with no new note.
- The time of a first seen text is that of the change. Who wrote it, and when, is for the
  reading of git's history to say, by further notes on the same steps.

### Each change has an id

**Whoever makes a change draws 16 random bytes for it, once, when it is made and before it is
first handed in.** The record keeps the ids it has, each written with its change. An id that is
there makes nothing, so a change can be handed in again after an error, or by a program that
was ended before it noted that it was done. Any other change is a new one, whatever its texts
and its time are. So an edit made again, a file put back, and two changes of one millisecond
are all recorded.

- **The record does not work the id out itself.** Of the whole change, with its author and
  time, two true edits can be the same: done, undone and done again within one tick of the
  clock. The second would be dropped.
- **One id for two changes is refused,** and not dropped without a word: beside the id is the
  BLAKE3 of what was handed in with it.

What the caller sees to:

- One thread hands in the changes of a folder, in the order they were made.
- `before` is believed. Where the record has another text last, the difference is nobody's and
  what follows is the author's. So a change that comes late is recorded as it says: the file
  went back to its `before`, and on to its `after`.
- Both halves of a rename are in one change.
- It hands in the changes it knows of before it looks at the disk. Else the disk tells of two
  changes as one, and the first of them is then recorded as a return.
- What git does to the files is the disk's change, and not that of the person or agent who
  ran git.

**What the disk told of first:** the file has this `after` already, and came to it from this
`before`. Then no step is made, and those of that change get a further note, by the author of
this one. If nobody is its author, there is nothing to add. The last edit made once more, after
an undo that the record was not told of, looks the same: it is a further note too, and the
undo is not in the record.

**A new file whose very text another file has or had** came from there, by a copy, or by a
rename of which the disk told one half first. The change does not say so. So its steps say that
they came from those of the other file, as a guess, with the score 1: who put it there did not
write it. An empty file came from nowhere, and so did one that is first seen: it was there all
along, and which of two equal files was opened first says nothing.

### What is handed in

What a caller hands in is kept for good. **A file that git ignores is never handed in:** keys
and passwords are in such files. The caller sees to it, since the record does not know git.
It also sees to a size over which it hands nothing in: a file kept whole is stored whole with
each new text, so 20 saves of 20 MB are 400 MB.

What is odd is refused, since it would be there for good: a path that is not written as git
writes one from the root (with a backslash, a drive, `..`), an author with no name, and a
cause that is not this author's: only a person saves, only an agent changes by an agent,
only nobody is found on the disk, and what the record itself finds no caller says.

## Tried on paper

| The case | What happens |
|---|---|
| Two machines read the same commit | The same place, text and parents: the same ids, first steps included, **if both hold the same steps before it** and follow history by the same rules |
| A commit is rebased or picked onto another branch, and a third machine sees only the copy | The same first steps, since no commit is in an id. With the commit in it, every rebase would make new definitions |
| A person saves once and commits; another machine reads the commit | One step, with a note of the save and one of the commit, **if both went on from the same step** |
| An agent writes it, a person commits it, a host squashes that one commit under another address | One step with three notes |
| A definition is saved twice between commits, or commits are squashed; another machine reads only the result | **Two steps for one text, and two chains from there on;** two definitions, if it was new. See below |
| Two equal saves | The caller makes no step for a text already there. One made all the same names the last step as its parent, so it is another step |
| An edit undone and done again | Four steps, since each has another parent |
| A definition is deleted and comes back | Deleting it is a step with no text. Coming back goes on from that step, so what points at its steps still finds the definition |
| It comes back and the caller does not see it, making a first step | With the same first text at the same place it is the same definition again; otherwise a new one, which can be joined |
| `f` is renamed to `g` and lives on, and a new `f` has the text that the first began with | Its first step would have the id that is taken, and two living definitions would be one. So it says that its text came from that step, and is a new definition |
| An old text is brought back by a command | It goes on from the newest step, as any edit; the note names the old step |
| Two people add the same function apart, the same in every byte, at the same place | One definition with one first step and two notes |
| A clock runs backwards | Nothing: order is parents before children, never time |
| A member changes | The member and each container around it get a step. Their names differ, so their steps do, also where one text is the whole of the other |
| One person on two machines, offline, from one step | Different texts: two steps with one parent. The same text: one step, with two notes. No text is lost and no two texts share an id |
| Two projects begin with the same file at the same path | The same ids. An id is one within one repository's record; whoever holds several records names the repository too |
| A write is cut off and done again | The same ids, so no step doubles; a note doubles only if it is given another time |

**An author's own count of steps,** which was first proposed for the id, fails the first
case: two machines that read two branches in another order would count the same commits
differently. The parents do what the count was for.

### Not the same on two machines

A step's id holds everything before it. So one step that only one machine saw parts all
that come after:

```
machine 1, which saved twice:      0 -- 1 -- 2 -- 3
machine 2, which read the commit:  0 ------- 2'-- 3'   2' has the text of 2, 3' of 3
```

This is the usual case, not a rare one: it happens to **any definition that is saved
twice between two commits, and with every squash of more than one version.** If the
definition was new, the two machines also have two definitions of it. No choice of what
is in the id closes this, short of forgetting the saves between.

It is mended by recording it: **`same(step, step)`**, which says that two steps are one
point of one definition, with who says so and when. Most of these can be worked out from
a commit, at which both machines know the text. Of two definitions joined so, the smaller
id is shown. A wrong join is corrected by a further row, and never changes an id. The
table comes in a later format, when records first meet; nothing that is written now
stands in its way.

**Two folders of one project on one machine part in the same way.** A folder that is new to
the record takes the steps that are there only where it has the same text at the same place.
A function that has another text there, as in a worktree at another commit, begins as a new
definition, though it is the same function. And whether a function that was deleted and comes
back goes on from where it was depends on what other folders did at its place since. That
too is for `same` to mend. To take it for the same by its place alone would be a guess, and
one that cannot be taken back.

## What is not promised

- Two machines agree on the steps of a commit only if they held the same steps before it,
  and followed history by the same rules and to the same depth. A shallow clone sees first
  steps where there are none.
- An id gives away a text that can be guessed. A short secret inside known code can be
  tried against the id after the text is erased. So a secret that got into the record must
  be changed, not only erased.
- A name is text too (a heading, a key). Erasing a text leaves its name in its steps.
- A working copy whose line endings git converts has other bytes than its commit.
- The triggers of the file guard against a slip, not against a program that means it: one
  that drops a table is not stopped.

## Where it is

One file for each project, `record.db` in a directory of its own, **in the user's own
folder** for the data of programs, and not inside `.git`. What was never committed is
nowhere else, and people delete a project's folder and clone it anew without a thought:
that must not lose it. The folder is not the store's either, which is safe to delete, nor
one for caches, which a system may clean.

| System | The folder of all records |
|---|---|
| macOS | `~/Library/Application Support/leyline/records` |
| Linux and others | `$XDG_DATA_HOME/leyline/records`, else `~/.local/share/leyline/records` |
| Windows | `%LOCALAPPDATA%\leyline\records` |

In it each record has a directory, named by its random id, with `record.db` and
`project.json`. A caller can name another folder of records, for a trial. Where the
environment names no home there is none, and the caller goes without. On Windows the folder
of the indexers, which is safe to delete, is beside `records` in `leyline`.

**Only the user may read what is made here:** directories have the mode 0700 and files 0600.
On Windows they have the rights of `%LOCALAPPDATA%`.

### Knowing a project again

*Decided by the owner, 30 December 2026. Built, but for the question and the joining.*

Each record has a random id. A list beside the records says by what each is known: the
folders of its project, the mark that each folder has in its `.git`, git's first commit, and
the addresses of its remotes. No one of these is enough: a path is lost with a move, a new
clone has no mark, forks share the first commit, and many projects have no remote.

- A folder with a mark, or without git one whose path is known, opens its record. So a moved
  folder is known again.
- One without is compared by first commit **and** remote address. If both fit exactly one
  record, that is opened. So a new clone is known again.
- If only one of the two fits, or a folder without git is new, the person is asked once. A
  new record is the answer unless they say otherwise: two records can be joined later, and
  two projects in one never parted.
- A copy is a new clone, whatever mark came with it.

These are the rules that were built. Each is on the side of a new record. **A folder is the same
one if the system says so.** The system knows a folder by its number on the disk and the time it
was made. It keeps both when the folder is moved, and gives new ones to a copy. The path counts
too for a mark, and where the system does not say which folder it is.

1. **A marked folder keeps its record,** whatever its address is now. A mark counts only in the
   folder that it was made in. So do the worktrees of a marked repository keep it.
2. **All else with Git is a clone,** also a copy, and a folder that was moved to another disk. It
   joins a record by itself only if the two are surely one project: all that the record was ever
   known by is one first commit and one address, and both are the clone's. "Opened without an
   address" counts as an address of its own. Otherwise a new record begins, and the old one is
   told as alike.
3. **A folder with Git is never known by its path alone.** Where its Git folder cannot be written,
   it is known as a clone is. If it lacks a first commit or an address, it gets no record but
   an error that says so.
4. **A folder without Git is known by the list,** as the same folder. Another one at its path
   begins anew, and the old record is told as alike.
5. **No folder with Git leaves its record for another without a word.** If its Git folder cannot be
   written and it has another address now, or its Git folder was put back from a copy and then
   moved, it begins anew. Both records are told as alike.

How it is done, and what was found while building it:

**The marks.** `leyline/record`, in the Git folder that all worktrees share, has a line for each
record that the repository was given: the record's id, what the system knows the Git folder by,
and the BLAKE3 of its path. **The last line that was made in this folder, and whose record is
here, says which is the project's.** A line is never changed or taken out. So a record that was
deleted, or is on another machine, or in the folder of a trial, takes nothing from another, and is
found again where it is. A folder that was moved gets another line, and the path where it was
means nothing then.

**`project.json`** has the first commit, the marks of all addresses that the project ever had, and
each folder's place, view and Git folder. It has a format's number: one of a
newer Leyline is refused and not touched. One that cannot be read is an error that names the file.
As it could be that of any folder without a mark, no such folder is opened meanwhile. Projects
with a mark are not held up. Who takes the file away keeps the record: the mark is enough, though
each folder gets a new view, and the record of a folder without Git is told as alike.

**The first commit** is where `HEAD`'s history begins along the first parents. A shallow clone has
none. It is looked for only while the project has no mark, or its record has none yet, and before
others are made to wait for the lock. So a first commit that is replaced in a marked folder is not
noticed there. A new clone has the other one, and begins anew.

**The address** is that of the remote `origin`, or of the only remote. A fork often has what it was
forked from as a second one, and would be taken for that. **No address is stored, only the BLAKE3
of what is compared.** One can hold a password or a token, also where nobody would look for it.

| Of an address | |
|---|---|
| The way there (`https`, `http`, `git`, `ssh` as the user `git`), the user, the password, the usual port, what follows `?` or `#`, a last `/`, a last `.git`, capitals in the host | not compared: `https://ann:secret@example.com/shop/till.git` is `git@example.com:shop/till` |
| The host, another port, the path with its capitals | compared |
| `ssh` as another user than `git` | the user is compared too: `ann@example.com:till` is in Ann's own folder |
| A folder on the machine | its whole path |
| A relative path, a helper's address | is none |

A record's folders that are still there are asked for their address before a clone joins, since a
clone of a template may have got its own since. The folders of other projects are not looked at
when a mark says which record it is. A repository that could not be marked, and has another
address by now, leaves its record. The address is noted in that record too.

| The case | What happens |
|---|---|
| Two programs begin at once | One record. Which is whose is said under a lock on `lock` in the folder of records; after 5 seconds of waiting the caller is told that the records are in use |
| A program ends between the mark and the record | The mark names one that never was. The next begins another |
| The folder is moved | Its record and its view, also without Git |
| It is moved to another disk | As a clone. Without Git it begins anew |
| It is copied | As a clone, whatever has become of the first. If it joins, it has a view of its own |
| It is copied, and the copy has another address, another first commit, or no address | Begins anew, and the old record is told as alike |
| It is renamed in capitals only, or a link is left where it was, or it has two real paths | Its record and its view |
| Of two clones one gets another address and is opened, and the other is deleted. A third is made | Begins anew, and the old record is told as alike |
| It is deleted, and cloned anew at the same path | The same record, if both fit, and the view that was there |
| A worktree | The record of its repository, and a view of its own |
| A worktree whose repository is away, as on a disk that was taken out | An error, and it helps to try again |
| A submodule | A project of its own |
| A bare repository | Counts as a folder without Git. Its worktrees have one record |
| A folder further inside a repository | Counts as one without Git. Else, where a person's home is a repository, all their projects would be one |
| Nothing can be written in the Git folder | Known by its first commit and address together, and marked once it can be. Without both, an error |
| A folder without Git gets a repository | Begins anew, and the old record is told as alike |
| A clone while both first commit and address are those of two records | Begins anew, and both are told |
| The Git folder cannot be read | An error, without Git's own words: they can hold a line of the configuration |
| A folder without Git is deleted or moved, and another one is at its path | Begins anew, and the old record is told as alike. So it is also if it was put back from a backup |
| A folder is copied, and the copy put at the path where the first was last opened | **Goes on in the old record,** as a backup that is put back must. It is the same for a copy of a whole disk, or of its image: the system knows the folder by the same numbers there |
| The system says no number or no time, as some disks do | Only the path counts. A folder that is moved is a clone then, and another project at the path of one without Git goes on in its record |
| Two clones of one template, the second opened before the first is known to have an address of its own | **One record.** Nothing tells them apart then. So it is also if the first got its address, but was moved or taken away with its disk, and not opened since |

`LocalRecord::open`, with a path and a view of the caller's, is still there.

### Deleting a project's record

*Decided by the owner, 30 December 2026. Not built yet.*

Only a person does it, by a command that lists the records with their folder, size and last
change, and says that what was never committed is nowhere else. A folder that is missing
deletes nothing. The record goes to the system's bin, where a slip can be undone. If the
person asks for it, for the sake of a secret, it is erased at once.

## The file

SQLite, with an `application_id` of its own, and its format's number, from 1, in
`user_version`.

- A file of a newer format, or of another program, is refused and not touched. Each write
  looks at the format too: a program that was open while a newer one carried the record over
  writes no more.
- An older one is first copied beside itself (`record.format-1.db`), then carried over in
  one transaction. The copy, with its name, is on the disk before the record is changed. A
  way from one format to the next is never removed from the code, and a file of each old
  format stays in the tests for ever. Each is SQL today; one that needs code can be code,
  and no file will tell the difference.
- Each write is one transaction, on the disk before the call returns. With the disk full
  it is refused whole. All that one change makes, its texts, steps and the files' heads, is
  one write.
- **Several processes may have one record open.** A change is worked out from the heads as
  they were read, and put only if they are still those; else it is worked out again. So no
  step is lost, and who reads sees all of a change or none. A writer that waits for more
  than 5 seconds is told that the record is in use: nothing was put, and it can try again.
  After any other error of the disk it can too: if the change was written all the same, its id
  is there.
- After each write SQLite's log is carried into the file. So the file alone, copied while
  it is open or parted from its log, is whole, and never looks like an empty record. One
  write can still be in the log only: when another program was reading just then. If the
  log is lost before the next write, that write is lost, and nothing can tell.
- A log whose file is missing is an error, not a new record.
- Bytes are checked against their id in the transaction that puts them. A wrong row could
  never be mended, since the right bytes would find the id taken.
- The database itself refuses to delete a text, an author, a step or a note, or to change
  one, also by `INSERT OR REPLACE`. Only an erase may take a text's bytes.
- What is read is checked: a text or a step that no longer gives its id is an error, never
  an answer.
- The whole record can be written out as lines of JSON, sorted, and read in again. What is
  damaged is named and the rest is written; the last line says whether it is the whole.
  Lines that are not the whole are not read in.

The ids are stored, and never worked out anew from another encoding. A later encoding of
a step gets the next version number, and the steps there keep their ids.

## How it is checked

- Every language file of every commit of a real repository is cut and put together again,
  and equals its bytes; then it is stored, and read back equal.
- The id of one text, one author and one step is written out in a test.
- Each case above that this part can meet is a test.
- 5,000 changes made up from a fixed seed: after each, the heads are at the names and texts
  that the files hold; at the end every text handed in is read back, every parent is there,
  and no two living definitions are one.
- Now and then some of those changes, in any order, are handed in again: nothing is made. When
  another tells of the last one, not one step is made.
- Two processes write one file of one record at once, and one is killed as it writes: each
  step that a call gave is there.
- SQLite's log is cut off at many points of a write: the file opens, and holds everything
  from before.
- The room for pages ends at each point of a write in turn: it is refused whole, and done
  once there is room.

## Measured

On the history of `sorcerer-ide` at `56ae151` (142 commits), release build, macOS:

| What | Number |
|---|---|
| Versions of language files, all cut, put together and equal | 3,146; 48.7 MB |
| Time to cut them, beside `analyze` | 0.07 s beside 8.2 s; the largest file (208 KB) 0.16 ms beside 34 ms |
| Versions of all files, stored and read back equal | 3,204; 50.6 MB |
| Distinct texts, and the bytes that are their own | 23,207; 18.8 MB |
| The record's file, texts only | 26.9 MB (git's pack: 4.6 MiB) |
| With 24,163 steps, a note for each | 37.5 MB, so about 440 bytes a step |
| Putting one file version's texts, on the disk | 10.5 ms; its steps, 9.1 ms |
| Reading a file version back | 0.1 ms |

Recording one save of a Rust file in which one method changed, 300 saves each, release
build, macOS, with little else running:

| Lines | One save, p50 | p99 | Its two parses, side by side | The first save | The record grows by |
|---|---|---|---|---|---|
| 100 | 9.7 ms | 14.5 ms | 0.3 ms | 52 ms | 3 KB a save |
| 1,000 | 18.9 ms | 23.8 ms | 3.1 ms | 18 ms | 7 KB a save |
| 6,000 | 34.7 ms | 37.1 ms | 18.7 ms | 50 ms | 33 KB a save |

9 ms of each is the least that any write takes, since it waits for the drive. The matcher
takes 0.4 ms at 6,000 lines. The first save in a process also reads the language's rules,
once. Asking for a definition by its place takes under 0.1 ms.

Of a definition with 10,000 steps, the newest 100 take 2 ms, the newest 1,000 10 ms, and all
of them 101 ms. What was deleted from its file is found in 3 ms. 12,000 functions that parse
for the first time, each of them changed, take 0.5 s.

What grows with a file is the list of its members, 36 bytes for each, which is written again
with each new text of the file. A file kept whole, of no language or over 1 MiB, is stored
whole with each new text.

Before each write carried the log into the file, and checked the bytes, it took 3.4 ms and
4.0 ms. The texts are not compressed. That, and storing a repeated path or id once, are
changes a migration can make later.

## Not in this part

Matching steps to commits, what changed since `HEAD`, the joining of steps and of records, the
list of the records, their deletion, and the erase. The file has the columns the erase needs.
