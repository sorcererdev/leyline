# Exact lines in the city

Status: approved by the owner, 31 December 2026. Nothing is built. It records what the
owner decided in conversation on 31 December 2026 and the calls made around those
decisions, listed at the end, which the owner approved with the design the same day.
The plan is `docs/plans/2026-12-31-exact-lines-in-the-city.md`.

This is piece A of "Scaffolding in the map" (`docs/decisions.md`, under "Proposed, not
yet confirmed"). The pieces after it (the drawing as rules, placing in the map, filling)
are not designed here.

## Why

The goal the owner set is to scaffold code in the map: place a service, draw what may
use it, fill it in. A drawn line is a promise about the code, so the map must first be
able to show the lines the code really has. Today it cannot.

What the city has today (`main`, 31 December 2026):

- The only lines are moves: a definition's old place joined to its new one.
- What a change reaches is lit, with no line. The description says of each definition
  reached only whether it uses the cause itself (`direct`) or through others.
- The engine knows more than the city is told. It keeps every name of a revision with
  the definition it is written in, its place, and what it was settled to. `users`,
  `uses` and `reach` answer from that, and `reach A B` gives a shortest chain.
- A use has no kind. A call, a base class and a plain mention are all one thing. A name
  inside an import line is deliberately not a use.
- The city is always the city of a change. With nothing changed it is the plain map of
  the code, and that map has no lines at all.

## Goals

- A line in the city is a settled use of one definition by another, or a sum of such
  uses. Nothing else is ever drawn as a line of use.
- What a change reaches is shown with the chain from the cause to each definition
  reached, one real line after another.
- The city of the code as it is, with no change in it, has lines too.
- From far away, lines join areas, and each is the sum of the uses between the two.
  Nearer, a sum splits into the lines it is made of.
- Choosing a building shows every line into it and out of it.
- A use says its kind: a call, an inheritance, an import, or none of these.
- What the engine could not follow is said at the place it starts from.
- The page that can be sent to someone still works, with no engine running.

## Not in this design

- How lines look: colour, width, shape, and how many are shown at a distance. The look
  of the city is the owner's.
- Placing anything, drawing a promise, rules, a check. Those are pieces B to D.
- A dependency half for a language that has none. Lines exist where `users` answers
  today: Python.
- Calls over a network, and links across languages.
- The order in which a definition makes its calls.
- Lines for copies, for tests, or for history.
- The bands of `docs/design/2026-12-31-layers-of-a-project.md`. One point where the two
  meet is under "Known after this".

## What would make this a failure

- A line that no use stands behind.
- An effect through others drawn as one line from the cause.
- A sum that is not the sum of the lines under it.
- The page working out a line, a sum or a chain that the engine did not give it.
- A kind that was guessed. A use whose kind is not known says so.
- A definition with names the engine could not follow, shown as if it used nothing.
- Two runs on the same commit giving different bytes.
- An answer of `users`, `uses`, `reach`, `diff` or `changed` that differs from today's.

## Approaches

How the lines get to the page. The page draws what the engine's description tells it
and works nothing out.

1. **Every settled use is in the description.** Any building can show its lines,
   changed or not; sums for the far view come from the same uses; the page that is sent
   has them. The cost is a larger description, and the indexer must have run.
2. **Only the lines of a change.** The smallest step, and it fixes the chain. Code that
   did not change has no lines, so the plain city stays without them, and the later
   pieces cannot show what uses a service.
3. **The page asks a running engine** when a building is chosen. The description stays
   small. It works only while the engine runs, so not in a page that is sent, and the
   sums for the far view would have to be in the description anyway.

Chosen: 1. The owner asked on 31 December 2026 for a city "at a glance", "no specific
change, just the state of code right now", with "large highways at a distance" and more
on zooming in, beside the view of a change. Only 1 gives that.

What a large road is. The owner first pictured "big interconnected functions". Two
ways were put:

- **The sum of the uses between two areas.** Its size is how many uses are in it, and
  it splits into exactly those.
- **The lines of the most used definitions.** On httpx these are two files of helpers
  that nearly everything uses: they would fill the far view and say little.

Chosen by the owner: the sum between areas.

## The design

### What a line is

A line goes from one definition to another. It exists when a name written in the first
was settled to the second. It carries how many such names there are.

- The definition a name is written in is the innermost one that holds it, as the engine
  already records. Code at the top of a file belongs to the file's module, so its lines
  start at the block.
- A name settled to several definitions gives a line to each.
- A definition's use of itself is no line.
- A name that was not settled to a definition of the tree gives no line. It is counted
  instead: see "What could not be followed".
- **An implied line.** A name that names a class is also settled, today, to the members
  the class has without their being written at each call (for Python, `__init__` and
  `__new__`). The line to such a member is kept and marked `implied`. It is counted
  apart: it adds to no kind, to no `uses` and to no sum, so one written name is counted
  once. The engine already walks these as steps when it works out what a change
  reaches, so a chain may step along one.

This is what `users` answers today. The lines into a definition that are neither
imports nor implied start at exactly the definitions of its `answer`, itself left out;
the implied ones start at exactly those of its `implied`.

### Kinds

Each written name has exactly one kind, read from the syntax at the place it is
written. The first row that holds decides:

| kind | when |
|---|---|
| `import` | the name is inside a node that binds names (an import line) |
| `call` | the name is what a call calls |
| `inherits` | the name is the name a base designates |
| `other` | settled, and none of the above |

- All three are said in the language's data file. `binds` already says which nodes are
  import lines, and the `bases` query already gives the name each base designates (it
  was written for rename). What a call calls is a new entry of the same kind. No source
  file of the engine names a node kind or a language.
- So in `class A(make())` the name `make` is a `call`, and that class has no
  `inherits` line from it: the `bases` query gives a call no name. In `class
  A(Generic[T])` the name `Generic` is `inherits` and `T` is `other`.
- A language whose data file gives no `bases` and nothing for calls has only `import`
  and `other`.
- One line can carry several kinds, when its definition writes the other's name in
  several places: each place counts under its own kind.
- **An import is a line and not a use.** A name inside an import line is settled to
  what it names, which the engine does not do today, and kept as kind `import`. It
  stays out of `users`, `uses`, `reach`, `diff`, the lighting of a change and any order
  computed from uses. So every answer the engine gives today is unchanged.
- A line carries a count for each kind, and `uses`, the sum of `call`, `inherits` and
  `other`. `import` is never added to the others: a file that imports a name and then
  calls it would be counted twice.

### Sums

A thing of the city is a district, a block, a lot or a building. For two things, neither
inside the other, the line from the first to the second is the sum of the lines from a
definition that is the first or inside it to a definition that is the second or inside
it. The counts add kind by kind.

- The description gives the lines between definitions, and the sums for every pair of
  things the page can show together. The page never adds two numbers.
- Every sum equals the sum of the lines under it, kind by kind. This is checked.
- Implied lines are in no sum.
- Uses that stay inside one thing are not a line of that thing.

### The chain of a change

Today each cause of the reach lists the definitions it reaches and which of them are
`direct`. Each definition reached also gets the definition it was reached through: the
one before it in the walk that put it under that cause.

- The walk is the one the engine makes today, and it is not changed: between two
  commits it passes only through definitions whose meaning changed with the cause; at
  the working folder it stops at other causes and at what the engine cannot speak for;
  neither passes through a module. So a chain runs only through definitions that are
  themselves lit under the same cause.
- That walk goes outward one step at a time, so the chain is a shortest one inside it.
  It is not always the chain `reach A B` gives: `reach` has none of those limits and
  searches from the whole of a class, its members included.
- For a `direct` one, the definition before it is the cause.
- Where two definitions could come before it, the one with the smaller address is
  taken, so the answer is the same on every run.
- Every step of a chain is a line the description holds, of a kind other than
  `import`; it may be an implied line.
- The page shows a chain by following these steps. The other ways from the cause are
  the lines themselves, which are all there.

### Whose lines, and where they end

Between two commits `A` and `B` the lines are `B`'s, as the reach is worked out at
`B`. A line ends at present things only. An outline (`removed`, `was`, `carried`) has
no lines.

At the working folder the lines are HEAD's, as the reach is today (`uses_at_head`): no
indexer runs on the folder.

- A line of HEAD ends at the present thing its definition is now, at its new address
  when the folder renamed or moved it, as the reach already does.
- A line of HEAD with an end the folder removed is left out.
- **Not certain.** A line of HEAD is marked not certain when the definition it starts
  from is one whose text the folder changed, or one the description lists in
  `cannot_speak_for`. These are two sets: the second leaves the first out, and holds
  definitions the folder did not touch that write the name of one it added.
- A definition the folder added has no lines out until it is committed. It is marked as
  one whose uses are not known, not as one that uses nothing.
- The lines of a HEAD are worked out once and kept, as the table of names is, so that a
  save in the live city does not work them out again.

### With a `PATH`

With a `PATH` the city draws what is under it, and today counts the rest of the reach in
`elsewhere`. Lines follow the same rule.

- A line is given when both its ends are drawn.
- Lines with an end that is not drawn are left out, and the description says how many,
  in one count.
- A definition reached through one that is not drawn says so in place of naming it:
  its chain leaves what is drawn, and the page shows it as cut there. The description
  never names a definition that is not drawn.

### What could not be followed

- Each definition drawn carries how many names written in it were not settled to a
  definition of the tree and are not outside the repository: those the index says
  nothing at, those turned away, those whose definition was not read.
- A block whose language has no dependency half is `not_known`, as today. It has no
  lines, and the page must not show it as using nothing.
- Without `--deps` there are no lines: the key is `null`, as `reach` is.

### The city with no change

`leyline city` with no revision already draws HEAD against the working folder, and with
nothing edited it is the plain map of the code. With `--deps` that map now has lines.
No new command is needed for the city at a glance.

### What the page does

- It draws the lines it is given, between the things it is showing: sums between areas
  from far, the lines of definitions when they are drawn, and all the lines of a
  building when it is chosen.
- With a change, the chains of the change are shown over the same city.
- One kind is shown at a time, or `uses`. Which is shown from far, and when kinds
  appear, is part of the look.
- Until the owner designs the look, lines are drawn as plainly as the joins of moves
  are today. That is enough to prove the data and is meant to be replaced.

### Size

On httpx (1,310 definitions) the layers measurement counted 4,158 links between files;
the lines between definitions are of that order. Django is some thirty times larger.
This is an estimate and not a measurement.

- In the description a line names its two ends by number, not by address.
- The first step of the build measures the description with lines on httpx and on
  Django, and the time `city --deps` takes with and without them. The figures go in the
  plan's outcome.
- If the lines between definitions make the description too large to open at once, they
  go in a second file beside it that the page takes when they are first needed. The
  sums stay in the description. A page that is sent must still work from its files
  alone.

## How it is proven

On httpx 0.28.1 (the corpus clone, read only), with `--deps`:

- For every definition, the starts of the lines into it that are neither imports nor
  implied are exactly the `answer` of `users` for it, itself left out, and the starts
  of the implied ones are exactly its `implied`.
- Every sum equals the sum of the lines under it, kind by kind, and `uses` is the sum
  of `call`, `inherits` and `other`.
- For every definition reached by a change between two tags, following "reached
  through" arrives at its cause; each step is a line of the description; every
  definition on the way is listed under the same cause; and no shorter chain exists
  through definitions listed under that cause. The same at the working folder, on an
  edit made in a scratch copy.
- With a `PATH`, no line and no step names a definition that is not drawn, and the
  count of lines left out is the number of lines without the `PATH` less those given.
- Two runs on the same commit give the same bytes.
- The recorded answers of `users`, `uses`, `reach`, `diff` and `changed` are byte for
  byte what they were.

On small trees written for the purpose:

- A call, a base class, an import and a plain mention each get their kind. A
  definition that both calls another and names it as a base has one line to it, with 1
  under `call` and 1 under `inherits`.
- A base that is a call gives a `call` and no `inherits`.
- A call of a class gives one line to the class, counted, and one implied line to its
  `__init__`, counted nowhere.
- A language whose data file names no calls and no bases gives `import` and `other`.
- A file that imports a name and calls it once gives one `import` and one `call`, and
  `uses` is 1.
- A name the index says nothing at gives no line and is counted on its definition.
- Without `--deps` the description is today's with the new keys `null`.
- At the working folder: a definition whose text was changed keeps HEAD's lines out
  of it, marked not certain; so does an untouched one that writes the name of an added
  definition; a line to a renamed definition ends at its new place; a line to a removed
  one is gone.

Speed, on a quiet machine with the load read before and after: `city --deps` on Django,
and a refresh of the live city after a save, with and without lines. A refresh more
than a tenth slower is a finding to bring to the owner before the build goes on.

## Left to the builder

- The names and the encoding of the new keys, within what is fixed above. Keys the
  description has today keep their names and meaning.
- Where in the language's data file the nodes of a call and of a base are named, and
  the names of those keys.
- Which pairs of things the page can show together, from the page's own zoom steps,
  and so which sums are written.
- Whether the lines between definitions go in the description or in a second file,
  from the measurement.
- How the kept lines of a HEAD are stored.

## Decided by the owner, 31 December 2026

- Lines "only connect between actual code definitions, and if something is affected
  through a daisy chain we need to show the chain".
- The kinds are split: "such as import and inheritance".
- There is a view of a change, and a "normal" city that shows the state of the code
  with no change, with "large highways at a distance" and "lines that have more
  meaning" on zooming in; choosing a building shows "all the little ones too".
- A large road is the sum of the uses between two areas.
- A line has a status. Two of the four agreed belong here: real, and not certain. The
  other two, planned and a broken promise, come with piece B.

## Calls made in this design, approved with it

1. Every settled use is in the description (approach 1).
2. The kinds are `call`, `inherits`, `import` and `other`, read from the syntax by
   rules in the language's data file.
3. An import is a line and not a use: no answer the engine gives today changes.
4. Counts are kept kind by kind; `uses` leaves `import` out.
5. The chain shown is the one of the walk the engine makes today, which is a shortest
   one through definitions lit under the same cause, the smaller address winning a tie.
   It can be longer than the chain `reach` gives.
6. "Not certain" means a line of HEAD out of a definition whose text the folder
   changed, or one the engine cannot speak for. A name that could not be followed is
   not a line: it is a count on its definition.
7. One kind is shown at a time, or all uses together.
8. No new command: the city with nothing changed is the city at a glance.
9. Lines need `--deps`; without it there are none.
10. Lines are drawn plainly until the owner designs their look.
11. A method that replaces one of a base class is not a line in this design.
12. A name has one kind, an import before a call before a base. A base that is a call
    is a call.
13. A mention of a class gives an implied line to the members it has without their
    being written, kept apart and counted nowhere, as `users` keeps them apart.
14. Between two commits the lines are those of the later one. Outlines have no lines,
    and a line to a removed definition is left out.
15. With a `PATH`, only lines with both ends drawn are given; the rest are counted, and
    a chain that leaves what is drawn is shown as cut.

## After the builder check, 31 December 2026

A fresh reader checked this design against the code as someone who would plan from it,
and asked six questions. None needed the owner. What changed:

- The chain follows the walk the city already uses, not `reach`'s search, and the
  proof no longer compares the two (call 5).
- "Not certain" names two sets the code keeps apart (call 6).
- Whose lines are drawn between two commits, and where a line of HEAD ends at the
  folder, are said (call 14).
- What a `PATH` does to lines and chains is said (call 15).
- Implied members are dealt with (call 13).
- One name, one kind, with the order that decides (call 12).

## Known after this

- Rust and TypeScript have no lines until they have a dependency half.
- A project can mark a layer as shared in `.leyline/layers` once that design is built.
  Lines into a shared layer are the ones that crowd the far view. Whether the page
  leaves them out from far, on the project's word and never on a guess, is for the
  look and for that build; the description here already has what it needs.
- An import of a whole module, and a star import, name no single definition. What
  line, if any, they give is to be settled in the plan from what the engine already
  knows of module files and star re-exports.
- Piece B puts promised lines beside these. Its file belongs beside
  `.leyline/layers`, and its check beside the check of layers.
