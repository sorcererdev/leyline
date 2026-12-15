# What an edit in the working folder reaches

Approved by the owner on 15 December 2026, as amended the same day after its builder
check (see "After the builder check"). The plan is
`docs/plans/2026-12-15-what-a-folder-edit-reaches.md`. The owner asked
for the draft, placed the step before the city of a change, and chose on 15 December
that the answer is made from the last commit's dependency half, with no indexer run on
the folder (the first row of Approaches). Everything else was the designer's proposal.

## Why

For two commits, `diff A B` lists the definitions that did not change but whose meaning
did, because something they use changed ("changed through a dependency",
`docs/json.md`). For the working folder it does not: `diff A WORKTREE` answers as with
`--no-deps` and says so. That was the designer's call in the working-folder design, with
the note that drawing it was the city's.

The first demo's fourth beat is an agent's edit, not yet committed, and the question
"what could this break". The city draws answers and computes none, so the engine has to
give this one before the city is built.

## Goals

- `diff HEAD WORKTREE` lists the definitions the folder did not edit that use, directly
  or through others, a definition the folder did edit.
- The answer has the shape the commit's answer has, so one reader draws both.
- The answer says which definitions it cannot speak for.
- The indexer is not run on the folder.

## Not goals

- The exactness of the commit's answer. That one compares meaning at two indexed ends;
  the folder has one indexed end.
- `diff A WORKTREE` for an `A` that is not HEAD.
- `show --deps` at the folder, which stays refused.

## What must not happen

- A definition that the same content, once committed, would list as changed through a
  dependency, missing from the folder's answer and from the list of what it cannot speak
  for.
- The folder's answer passing for the commit's. It says how it was made.
- An answer about a commit changing by a byte.

## How the commit's answer is made, and what the folder lacks

A definition's `meaning` hashes its own text with each name written as what it refers
to, a definition of the repository by its own `meaning`. A definition is changed through
a dependency when it is not in `changed` and its `meaning` differs between the ends. So
the list is, in effect, everything that uses a changed definition, at any remove, with
three things left out: references to a module, a definition's members, and import
lines.

The folder has no index, so no `meaning` at its end. What it has: HEAD's dependency
half, the pairing of each definition of the folder with the one at HEAD it continues,
and the rule the folder's `users` already applies for which definitions "count as
edited".

## Approaches

| Question | Proposed | Set aside | Why |
|---|---|---|---|
| How the answer is made | Follow HEAD's uses back from what the folder edited | Run the indexer on the folder and compare meaning | A run takes minutes on a large repository and the folder changes every few seconds; the working-folder design already ruled that the indexer is never run on the folder |
| | | Leave it to the city to ask `users` for each edited definition | The city would compute, which its design forbids, and the walk through several levels would be written twice |
| Where it is asked | `diff HEAD WORKTREE`, in the key the commit's answer uses | A new command | The city and any other reader then draw one shape for a commit and for the folder |

## The proposal

1. **The starting set** is the definitions of the folder that `changed HEAD WORKTREE`
   gives as added, changed in body or identifiers, or removed. A definition whose
   references were only updated, or that only moved inside its file, starts nothing.
2. **The walk.** From each definition of the starting set that exists at HEAD, HEAD's
   uses are followed backwards, breadth first: its users, their users, and so on. The
   same three things are left out as in `meaning`: a reference to a module, a
   definition's members, an import line.
3. **The answer** is every definition met that is not itself in the starting set, under
   the definition of the starting set it was reached from, with `affected` and `direct`
   as the commit's answer has them. A definition reached from several is under each.
4. **What it cannot speak for.** Every definition that counts as edited by the rule of
   the folder's `users` (`docs/json.md`, "Dependency questions at the folder") and is
   not in the starting set is listed apart, sorted. Their names may be bound differently
   in the folder than at HEAD.
   **The walk starts from these too** (the owner's decision, see F1 below). What is
   reached only through them is given apart from what is reached from the starting
   set, as the commit's answer gives what it found no cause for. So after an edit to a
   file's import lines, everything that uses anything in that file is in the answer.
5. **It says how it was made.** In the folder's answer, and only there, the key carries
   a field that names the basis: HEAD's uses. A commit's answer has no such field and
   does not change by a byte; a reader takes its absence as the commit's basis. The
   first line of the folder's text output says the same in words, in place of today's
   line.
6. **When HEAD's dependency half cannot be had,** the answer is what it is today, with
   the reason.

## The designer's calls

- **Only HEAD as the first revision.** For another `A` the answer would join a
  comparison of meaning from `A` to HEAD with a walk from HEAD to the folder. That is
  left out; `diff A WORKTREE` with another `A` answers as it does today and says why.
- **A definition the folder added** has no users at HEAD. Whatever uses it in the
  folder was edited to do so and is in the starting set already. The exception is a
  name the new definition may take over: a definition that writes the new definition's
  own name, where that name at HEAD was not settled on a definition of the repository
  (not resolved, outside the repository, or turned away), is added to the list of step
  4 (the owner's decision, see F2 below). This covers a builtin and an installed
  package. It misses a name that was settled on a repository definition at HEAD and
  that the new definition wins through a star import; that is a known limit and the
  outcome says so.
- **`--no-deps`** gives today's answer.
- **Nothing new is stored.** The walk is over HEAD's stored table and is dropped.

## How it is judged

1. **Against the commit's answer, on real history.** On `encode/httpx`, for a fixed
   sample of commits chosen by a stated rule: the parent is checked out in a clone under
   `target/`, the commit's files are written into the folder, and `diff HEAD WORKTREE`
   is compared with `diff PARENT COMMIT`.
   - Every definition the commit's answer lists is in the folder's answer, either part
     of it, or in its list of what it cannot speak for. One that is in none is a
     failure, but for the known limit of a star import, which is counted apart.
   - The definitions the folder's answer lists and the commit's does not are counted
     and their causes reported. No bar is set on them before the first measurement.
2. A folder with no change gives an empty answer and the same bytes as today otherwise.
3. Run twice, the answer is byte for byte the same.
4. Every answer about two commits is byte for byte what it was. A test over the pinned
   answers checks it.
5. The time of the command on Django with a handful of edited files, with HEAD's half
   already stored, is reported.

## Left to the builder

- The key's exact fields, and whether the folder's answer has `unattributed`.
- How the walk reads HEAD's table without loading what it does not need.
- The sample rule for the commits of judgment 1.

## Open, for the owner

- Whether extras in judgment 1 need a bar, once they are measured.

## After the builder check, 15 December 2026

A fresh reader planned from this draft against the repository. The sorted result and the
full report are in `target/builder-checks/` (not committed).

### Decided by the owner

- **F1.** The check found that the users of a definition the answer cannot speak for
  were in neither list, which broke the first thing that must not happen. The owner
  chose to walk from those definitions too and give what is reached through them apart,
  over keeping the answer small and weakening the promise. Step 4 is amended.
- **F2.** For a definition the folder added, the owner chose to list only the writers of
  its name where the name was not settled on a repository definition at HEAD, over
  every writer of the name. The designer's call above is amended, with its limit.

### The check's calls, accepted by the owner on 15 December

The check made four calls of its own as a builder. The owner accepted them together.

- **The field that names the basis is in the folder's answer only.** Step 5 is amended:
  as first written it changed a commit's answer, which this design forbids.
- **What the folder's answer cannot see beside definitions is carried as the folder's
  `users` carries it:** `held`, `broken` and `inputs_changed`, each with a line in the
  text output. `diff` gains no `complete` key. Judgment 1 leaves out, and counts, the
  commits that hold a file with a syntax error.
- **A removed definition is not a cause.** The commit's answer never names one. Its
  direct users count as edited and are in the list of step 4, and what uses them is
  reached as F1 says. So causes are taken from added and changed definitions; step 1's
  starting set is read that way.
- **A definition is in one list only.** One the answer cannot speak for is not also
  listed as reached.

## What follows

The city of a change (`docs/design/2026-12-09-city-of-a-change.md`, decision 5) draws
this answer for the folder as it draws the commit's.
