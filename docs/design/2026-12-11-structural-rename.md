# A first structural update: rename

Design, 14 December 2026, from the draft of 11 December. Status: **approved by the
owner on 14 December 2026; built on 14 December 2026**. Bar 1 was reworded by the
owner on 15 December 2026: seven of 56 renames written on httpx passed both checks and
failed its tests, none of them with the three lists empty, and the bar now speaks of
renames that end with the lists empty. The outcome is
`docs/plans/2026-12-14-structural-rename-outcome.md`. The build amended decisions 2,
3, 4, 6 and 8; the first two amendments are the owner's, the rest are rulings of the
build, not yet the owner's. The plan is
`docs/plans/2026-12-14-structural-rename.md`. It has had a builder check, whose answers
are worked in. What the owner
decided is under "Decided by the owner"; the rest is the designer's and is marked where
it is a call the owner may want to make. It is built after the working-folder step,
which is on `main`, and before the city of a change.

## Why

The engine only reads. It can already tell that a change was a rename and nothing else:
renaming a function used by two others is reported as one definition renamed and its
users as `references_updated`, and when one more edit is hidden in the same change,
that user alone is reported as `body_changed`. So the engine can check a structural
update that a person or an agent made.

Making the update is the other half. The index of a commit holds every place that
writes a definition's name and what each was settled to. A rename is the smallest
update that uses all of that, and the one whose result the engine can check by itself.

It is also the fifth beat of the first demonstration: a well-used definition renamed
with one command, then the working folder shown with one definition renamed and its
users as references updated.

## Goals

- One command renames a definition and every reference to it that the index settled,
  in the working folder.
- The command says every place it did not update, and why.
- The command checks its own result before it writes.
- The same tree and the same request give the same edits, byte for byte.

## Not goals

- Moving a definition to another file, changing a signature, extracting or inlining.
- Renaming a module or a file.
- Languages without the dependency half. Today that leaves Python.
- Editing mentions of the name in strings, comments and documents. They are listed.
  The one exception is an export list (decision 2).
- Uses made when the program runs (a name built from text).
- Committing or staging. The command writes files and stops.

## What must not happen

- A reference left unchanged without being listed.
- A byte changed that is not the name being renamed.
- Some files written and others not.
- The new name taking the place of another definition, or being caught by one, so that
  a reference now means something else.
- Uncommitted work in a file overwritten on the strength of an index made from the
  commit.
- An answer about a commit changing.

## What the engine has today

Found by reading the code and by a probe of the indexer
(`spikes/2026-12-rename-probe`).

- The index of a tree holds, for each file, each occurrence's byte range and the
  places its symbol is defined. The engine keeps it (`positions` in the dependency
  file) but only inside its dependency crate, and drops the occurrences that are
  definitions. Some of those are not definitions of the engine's: a second assignment
  to a constant (`X += 1`), a loop that binds it, an assignment under `global`.
- `changed` calls a definition `references_updated` only when a rename accounts for
  every name of that spelling in it. A user that holds one edited name beside an
  unedited name of the same spelling, or that already wrote the new name, reads as
  `body_changed`.
- A name inside an import statement is set aside as a binding before the index is
  asked, so no list the engine gives today holds the `b` of `from a import b`. The
  index itself has an occurrence there, defined at the definition; with an alias the
  occurrence is on the whole clause.
- The index says which method implements which, across the repository's border too.
  The engine reads none of it.
- The index has no occurrence for a name inside an export list.
- A property's second definition, and the decorator that names it, are references to
  the first in the index. `users` lists them today as places "on no name".
- The folder is read from disk only, and the indexer runs on a commit's tree only.
- No command writes into the working folder. The working-folder design forbade it for
  that step.

## Approaches

| Question | Chosen | Set aside | Why |
|---|---|---|---|
| Who makes the edits | The engine, from the ranges of the index | A language server's own rename | A second tool would decide what is a reference, and its answer could not be compared with what `users` says |
| | | An agent edits and the engine checks | It works today and stays useful, but it is not repeatable and costs a model run for each rename |
| How the result is trusted | The engine reads its own result back, and indexes it again, before writing | Trusting the stored ranges | The check is cheap beside a wrong rename, and it catches what the index does not follow |
| What happens to what is not settled | Written anyway, with the list and a distinct exit status (the owner's choice) | Refusing unless everything is settled | On real code something is nearly always unsettled; the list is what a person or an agent finishes from |
| Where the checks run | On HEAD's tree with the edits laid over, in memory and in a scratch folder | Writing first and checking the folder | Nothing may be written before the checks pass |
| Where a method's family comes from | The index's own relations | Working it out from each class's list of bases | The index already resolved the bases, and it alone knows what a library's class has |
| How a clash is found | By the second check, with three sure cases refused early | A table of what is bound in each scope | The engine has no such table, and the indexer is the judge of what a name means |

## Decided by the owner

- 11 December: when some references are not settled, the command writes the rest and
  lists them. It does not refuse.
- 11 December: methods are in the first version.
- 11 December: a file that already has uncommitted changes is not edited. The command
  stops and names it.
- 14 December: it is built before the city of a change.
- 14 December: the name's entry in an export list (`__all__`) is edited, not only
  listed.

## Decisions

The rest of this section is the designer's.

### 1. The command

`leyline rename TARGET NEW`, with `--dry-run` and `--json`.

- `TARGET` is an address or a bare name, found among HEAD's definitions as `users`
  finds its target. Several candidates are listed and nothing changes.
- All the definitions that share the target's address are one target: a property with
  its second definition, a name defined in each branch of an `if`.
- What can be renamed: functions, classes, constants and methods. Not a module.
- `NEW` is an identifier, and not the old name.
- **A name the language itself calls is refused**, as the old name or as the new one.
  Which names those are is language data; for Python, the names that begin and end
  with two underscores.
- The index used is HEAD's, in the form decision 2 keeps: stored, or the indexer runs.
- **No history is indexed and nothing goes into the lineage store.** The command needs
  HEAD's definitions, HEAD's index and the folder's files.

### 2. What is edited

The edits are taken from the index of HEAD, not from the list `users` gives.

- **The target's own name**, at each of its definitions.
- **Every occurrence of the target's symbol whose bytes are the old name, whatever its
  role.** That takes in uses, the name in an import statement, a decorator that names
  the target, a property's second definition, and the occurrences the index calls
  definitions that are none of the engine's: a second assignment, a loop that binds
  the name, an assignment under `global`.
- **In an import clause with an alias** (`helper as aided`) the imported name is
  edited and the alias kept. A use written with the alias is defined at the target
  under other bytes, and is not touched. **An alias spelled as the old name**
  (`helper as helper`, the way a package marks a name as exported) is renamed with it.
- **The stored index keeps what this needs**: the occurrences that are definitions,
  and the relations of decision 3. The version of what the engine keeps from an index
  moves once, so each tree asked about again is indexed once more. What the engine
  computes for a commit from the index does not change.
- **An entry of an export list** (the owner's choice). What an export list is, is
  language data; for Python, a string in a list or tuple assigned or added to
  `__all__` at the top of a module. An entry is edited when its content is exactly the
  old name and the module binds that name to the target: the target's own module, or
  one that imports the name from it, plainly or through a star. An entry of that text
  in any other module is listed and not edited.

Nothing else is edited. An occurrence defined at the target in a file the engine does
not read (a stub) is listed by its file. **A target whose file has a stub beside it is
refused**: the index resolves its names through the stub, which the engine does not
read.

### 3. Methods

- **A method is renamed with its family**: the methods it implements and the methods
  that implement it, following the index's relations in both directions until nothing
  is added. The report names each.
- **A family that reaches outside the repository is refused.** When a member
  implements a method of a library's class, the command stops and names that method.
  A method of a class with a library base, that implements nothing of it, is renamed.
- **A family that cannot be worked out is refused.** When a class that holds a member
  names a base the index did not settle to a class, the engine cannot say what the
  member implements, and says so. The indexer is shown no installed package, so a base
  from a package that is not the language's own library is never settled: **every
  method of a class with such a base is refused.**
- **Uses on a value whose type the indexer did not know** have no occurrence. They are
  in the first list of the report, as `users` gives them. For a common method name
  that list is long. It is given whole, with its count first.
- Reading the relations is part of this build (decision 2).

### 4. The working folder

- **A file to be edited that differs from HEAD stops the command** (the owner's
  decision), which names every such file and writes nothing. A file missing from the
  folder stops it too. The folder is read as the working-folder step reads it.
- **Other uncommitted work is listed, not checked.** In each file of the language that
  differs from HEAD or is new, every name spelled as the old name or as the new one is
  in the first list, with its line; a file that cannot be parsed is listed whole when
  it holds either word. The two checks speak for HEAD with the edits and for nothing
  else that is uncommitted.

### 5. A clash

Three cases are refused before anything is edited, because they are sure and the
message can name them:

- the new name is the own name of another definition in the target's container, or in
  the class of any member of a method's family;
- the target is at the top of a module and the new name is already bound there;
- a file to be edited imports something under the new name.

Every other clash is left to the second check, which is therefore always run.

### 6. The two checks

Both run on HEAD's tree with the edits laid over. Nothing is in the working folder yet.

**Read back.** The engine matches HEAD's definitions with the edited tree's, by the
step that reads a commit, and reports them as `changed` does. It must find:

- each definition of the target renamed, as a sure link and not a guess, and nothing
  else changed about it;
- the members of a renamed class carried with it, and nothing else changed about
  them;
- no definition added or removed, and none changed that holds no edit;
- every other definition that holds an edit as `references_updated`, with two stated
  exceptions, which read as `body_changed` and are counted in the report:
  - a definition that also holds a name of the old spelling that was not edited (an
    unsettled use, a local of that name), or that already wrote the new name;
  - a definition whose edit is an export entry, because a string changed. For it the
    engine must read the same export lists with the old name replaced by the new.

A definition that holds an edit and reads as `body_changed` for any other reason fails
the check.

**Indexed again.** The edited tree is exported to a scratch folder and the indexer
runs on it, shown the files HEAD's run was shown: a file HEAD's run could not analyse
is left out from the start. The new index must say of every name what HEAD's index
said:

- every occurrence is still there, at its place moved only by the edits, defined at
  the same definition;
- no occurrence is new, and none is gone;
- every relation between methods and between classes is the same;
- every file analysed for HEAD was analysed again.

So a use the new name captured, a name of something else that the target now answers
to, a new override made by the rename, and a reference the index did not follow that
no longer resolves, each fail the check at a place the output names.

If either check fails, nothing is written. The second check costs an indexer run:
about 5 s on httpx and 145 s on Django. It has no switch. Its time is reported.

### 7. Writing

- Just before writing, each file is read again and must still be the bytes the edits
  were made from.
- Each new content is written to a temporary file beside its file, and when all are
  written each is moved into place. A file keeps its mode.
- If a move fails, the files already moved are put back and the command says so.
- Nothing is staged or committed. Only files that were as committed are written, so
  `git restore` of those files undoes the rename.

This is the one command that writes in the working folder. It writes those files and
leaves nothing else there.

### 8. The report

- The edits, by definition; the members of the family; the export lists edited.
- **Three lists of what was not updated:**
  1. places that write the old name and were not settled, each with its reason, and
     the uncommitted definitions of decision 4;
  2. mentions: strings and comments of the language's files, and whole words in the
     other files of HEAD's tree (documents, configuration, stubs), each with its line;
  3. files of the language that were not read, or that the indexer did not analyse.
- The time of each check.
- The count of users that read as `body_changed` under the first exception of the
  read-back, each named.
- **Exit status:** 0 when the files were written and the three lists are empty; 3 when
  they were written and a list is not empty; 1 when the command refused or a check
  failed, and nothing was written, and, as today, when the indexer is not installed or
  the index cannot be had; 2, as today, for a target that is not one definition, a
  language with no indexer, or wrong usage. `--dry-run` gives the status the run would
  have given.
- `--json` gives the same lists. `docs/json.md` gains a section.

## How it is judged

1. **httpx, with its tests.** At the pinned commit, 60 definitions outside the tests,
   chosen by a rule fixed before the first run (40 that are not methods, 20 methods),
   are renamed one at a time in a fresh clone under `target/`. For each, either the
   command refuses with a reason, or both checks pass and the project's own tests pass
   afterwards in the virtual environment already used for that corpus. **No rename
   that ends with the three lists empty may fail the tests.** A rename that ends with
   a list not empty and fails them is reported, with whether a list names what failed.
   (Reworded by the owner on 15 December 2026. As first written: "No rename that
   passes both checks may fail the tests." Seven of 56 did, each with a list not
   empty: a name the program reads as text while it runs is in no index, and a place
   the first list names is not updated.)
2. **Django, without its tests.** Twenty definitions by the same rule, judged by the
   two checks and the time each rename takes.
3. **What is reported:** the share of renames that end with the three lists empty, the
   causes of the rest counted, the share refused by reason; methods apart from the
   rest.
4. **Twice, the same bytes.**
5. **Read by `changed`.** After a rename is written, `changed` shows the target
   renamed, its users as `references_updated`, and `body_changed` only on the
   definitions the report counted under the read-back's two exceptions.
6. **Planted cases**, one for each line of "What must not happen" and for: a use
   captured by a local of the new name; the new name answering for another's use; a
   family that reaches outside; a new override made by the rename; an alias kept; a
   property with its second definition; an export list; a stub beside the target; a
   file that differs from HEAD; nothing written when a check fails; a name the
   language calls; an alias spelled as the old name; a constant assigned a second
   time; a user that holds an unsettled name of the same spelling; a method of a class
   whose base is not settled.
7. **Commits are untouched.** Every expected file is unchanged, and the four histories
   indexed from nothing give the events they gave before.

## Amended in the build

Found on real code while the command was built, 14 December 2026. The first two items
were put to the owner and **approved by the owner on 14 December 2026**. The rest are
rulings of the build, the owner's to reverse.

- **Decision 2, a second source of edits: names the engine itself settled on the
  target.** The index says nothing at a name such as `httpx.Client` in a test, where
  `httpx/__init__.py` holds `from ._client import *`. The engine resolves it itself by
  looking the name up in what the module's top level binds (the star re-exports
  design, 6.2), and `users` lists that test as a user. Taking edits from the index's
  occurrences alone left every such use unchanged, in no list, and unseen by both
  checks: on httpx, renaming `Client` gave 8 places and none of the 127 tests that use
  it. Such a name, when its bytes are the old name, is now an edit. A name the index
  gives the target at and the engine turns away is not an edit; `users` lists it among
  the places not settled.
- **Decision 6, the second check also compares what the engine concludes.** After the
  indexer has run on the edited tree, the engine derives that tree's graph as it
  derives a commit's, and every name of every definition must refer to what it
  referred to at HEAD: the same definitions, carried through the edits. A name that
  refers elsewhere, to more, to fewer or to nothing fails the check.
- What this costs: the command writes at places the indexer did not settle, on the
  engine's own rule. What it would cost to reverse: the edits of the first item are one
  source in one function; without them a rename of a name used through a star import
  must list those uses or be refused.
- **Decision 3, when a base is known.** The plan had required, beside the base's name
  being settled, a class-to-base relation in the index. The real index does not carry
  that relation reliably: of two classes of one file with the identical base, one has
  it and the other has none. And at a base written after a package that re-exports
  through a star import, the index's own label can be wrong (another class of that
  module), where the engine turns the label away and recovers the right class. So: the
  name a base designates is read as the engine's graph has it; a base is known when
  that name is settled outside the repository or on classes of the repository; no
  class-to-base relation is asked for; and the check goes up through every class above
  a member, not only the classes that hold one. The name a base designates is the last
  name of a dotted path, and for a subscript the same of what is subscripted; any other
  expression is a base not settled. Which methods are renamed together is still
  decided by the index's method-to-method relations alone.
- **Decision 4, the first list.** Beside what `users` could not settle, the list holds
  every place where the index gives the target and no edit was made, so that an
  occurrence never vanishes. Two kinds of place are left out. A use written under an
  alias that an import clause of the same file binds to the target is right as it
  stands. And a place whose text is not the old name, where the engine settled the
  name on another definition: on a package that re-exports through a star import the
  index labels many names with a neighbouring class, the engine reads them rightly,
  and listed they would bury the list (73 such places for one exception class of a
  60-file library). The second check compares exactly these places before anything is
  written. A place that `users` lists keeps the reason `users` gives.
- **Decision 4, the second and third lists.** A file no language claims is searched
  for mentions when it is text and within the size limit the engine applies to a file
  it reads; text over the limit is listed among the files not read; a file that is
  not text is skipped and not listed, whatever its size.
- **Decision 6, the read back.** Each definition after the edit must continue the
  definition at its own place, the same file and the same position in it, by a sure
  link or by a guess. The matcher links by a guess every renamed definition whose body
  writes its own name (a method that calls the method it overrides, a property's
  setter), so asking for a sure link refused right renames (on httpx, a method whose
  body calls the same method of each child). A guess adds no licence: the edits are
  whole identifiers, a file that stops parsing is refused first, and a renamed
  definition must read as `renamed` with nothing beside it but `references_updated`,
  whichever way it was linked. The matcher is not changed. A second definition of a
  name that refers to the first is read by the matcher as new, and that rename is
  refused.
- **Decision 4, a method of the old name outside the family is in the first list.**
  When the target is a method, each method of the files the engine reads that has the
  old name and is not renamed with it is listed, with a reason of its own. The indexer
  attributes a call on a value that may be of several unrelated classes to one of
  them; that call is edited, both checks pass, and the other class keeps the old name
  (on httpx, one of sixty renames broke the code this way and no list named it).
  Refusing instead would stop 45% of httpx's methods and 29% of Django's, by a count
  of names. Nothing is refused on it; the rename ends with status 3.
- **A refusal for a symbol the engine reads no definition of names where it is**, as
  `path:line`, up to ten.
- **What the documents say of the checks.** The README and `docs/json.md` say that a
  rename that passes both checks can still break the code, and how (the part "What
  the checks cannot see"). Bar 1 of this design was not reworded in the build (the
  owner reworded it on 15 December, see "How it is judged"): what was measured
  against it is in the outcome document, and its wording is the owner's.
- **The kinds of definition a rename takes** are language data (`[rename]` in
  `languages/python/deps.toml`), not names in the engine's source.
- **Decision 6, the second check.** A place in a file the engine does not read (a
  stub, a file over the size limit, an ignored file) where HEAD's index gives the
  target is not compared: the third list already names the file, and on the edited
  tree the indexer no longer resolves it. Every other place of such a file is
  compared.
- **Decision 6, a file the edits would take past the size limit** the engine applies
  to a file it reads is a refusal, before the checks.
- **Decision 8, the time each check took** is not in the report: one request gives the
  same bytes twice. It is a line on the error stream.
- **A target whose own file the indexer did not read is refused**, naming the file.
- **An edit is only ever a whole identifier of the parsed file**, or a whole entry the
  export query captured: a range from the index that falls inside a longer name is
  dropped, and listed (decision 8) with the other places not updated.

## Left to the builder

- How the edited tree is given to the read-back (the folder is built from disk today)
  and to the indexer (a commit's tree is exported today).
- How the relations are kept with the index, and whether the edited tree's index is
  kept for the commit it may become.
- The keys of language data for export lists and for the names the language calls.
- The rule that picks the samples of bars 1 and 2, fixed and written down before the
  first run.
- The wording of messages and of the text output; the names of the new keys.
- How many failing places a failed check names.

## Known after this

- **After a rename of an exported name, `changed` shows the modules whose export list
  was edited as `body_changed`.** The engine reads an export entry as a string. Reading
  it as a reference everywhere would move the hash of every such module and the
  events of every commit that renamed an exported name; it is under "Later".
- **A user that holds an edited name beside an unedited one of the same spelling reads
  as `body_changed`**, in the command's own check and in `changed` afterwards. For a
  method with a common name there are many. The report names them.
- **No method of a class with a base from an installed package is renamed.** In a
  project built on a framework that is most methods.
- A class that fits another's shape without naming it as a base (a protocol) has no
  relation in the index. Renaming one side is not refused and breaks the fit.
- A subclass outside the repository is not seen. Renaming a public name breaks its
  users elsewhere, as any rename does.
- The pattern the index does not follow today, a name imported in a package's
  `__init__` with a fallback definition beside it, is refused by the second check.
- A file that git converts on checkout differs from HEAD in bytes, so the command
  stops on it.
- Occurrences the engine drops because they span lines are not edited; the second
  check sees them go.

Found in the build, 14 December 2026:

- **A rename that passes both checks can still break the code.** A name used as text
  while the program runs (a class's name in its `repr`, two classes' names compared)
  is in no index. A call on a value that may be of several unrelated classes is
  edited as the indexer attributes it.
- **A class whose name is written inside a string the type checker reads is not
  renamed.** `TypeVar("T", bound="Client")`: the index has nothing inside the string,
  the string is not edited, and the second check refuses. httpx has six such classes.
- **A method that a class defined inside a function overrides is not renamed.** The
  engine reads no definition inside a function, so the family cannot be completed. In
  Django's tests such classes override at least five methods of its forms and views.
- A method the index labels as something of the standard library (`self.set(...)`
  where the method is named `set`) is refused by the second check.
- A class that inherits a member, defines none, and has a second base that is not
  settled is not looked at: a method of that base with the old name is overridden no
  longer.
- A relation from a member to something the index calls a local or a module is not
  kept, so what the member implements there is not seen.
- A file the engine could read only in part at HEAD can hold an edit. The read back's
  rule that a file must still parse says nothing of it; the matcher and the second
  check judge it.
- A place that writes the new name before the rename, and is not settled, is in no
  list.
- A file the indexer cannot analyse is listed as not read at every rename, so every
  rename of that repository ends with status 3 (Django has one such file).

## Later, not designed here

- Export entries read as references by the whole engine.
- Moving a definition between files, with its imports.
- Changing a signature and updating its callers.
- The same for Rust, once it has the dependency half.
- A rename that also follows boundary names (`docs/design/2026-12-10-boundary-names.md`).
