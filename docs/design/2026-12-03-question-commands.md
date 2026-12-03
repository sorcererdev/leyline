# Questions the engine answers, and how complete each answer is

Design draft, 3 December 2026. Status: **approved** by the owner on 3 December. Written in
a side session; kept under `target/` until the build in progress on this repository
(`docs/plans/2026-11-18-module-files.md`) has landed, then to be moved to `docs/design/`.

## 1. Why

The engine was tested as a helper to a model: three exams of code questions, each
answered by a model with only reading, search and git, and by the same model with the
engine's commands as well. On a 582-file Django project, on httpx and on Django itself
(2,788 files), with a mid-priced and with the cheapest model, the two sides scored the
same. With the engine the model took about as many steps and tokens as without.

Then the engine was scored alone, with no model, on the same questions:

| Tool alone | Who uses X | What does X use |
|---|---|---|
| httpx | 188 of 188 found, 2 false | 45 of 45 found, none false |
| Django | 324 of 324 found, none false | 45 of 46 found, 4 false |

One command a question, no tokens. The models spent 240,000 to 350,000 tokens a run
arriving at the same lists, because the engine gives no way to know that a list is
complete: a missing entry may be a name it could not resolve. A careful reader then
checks everything, and the engine has saved nothing.

So the engine has the answers and lacks two things: commands shaped like the questions
people and models ask, and, with each answer, an exact statement of what it does not
cover.

## 2. What was measured

MEASURED on 3 December, with the engine as built on 2 December
(`target/demo/`, nothing committed):

- The table above. The exam's targets were chosen to be decidable from the code, so it
  says nothing of names reached through what a program sets up as it runs.
- Where the engine is silent: `QuerySet.filter` in Django has no user at all in the
  graph, though 1,647 definitions write a name `filter`; `QuerySet.get` has 4, of 3,024
  that write `get`. For a distinctive name the gap is small (`URL.host` in httpx: 24
  resolved users, at most 13 more definitions that write `host`). These are upper
  bounds from the text: they count names the engine resolved to something else. The
  true count, the names it left unresolved, is in the graph and not yet shown by any
  command.
- A query on Django takes about 12 seconds, on httpx about 1: the graph is derived
  from the stored positions on every call.
- The false entries are of two kinds the engine already knows of: a property listed as
  using itself (its setter is a second definition), and a class's `__init__` counted
  for every mention of the class.

## 3. Goals

1. One command for each question of section 6.1, answering it whole, in text and in
   JSON of one shape.
2. Every answer says whether it is **complete**; if it is not, it carries the
   **remainder**: the exact places the engine could not settle, such that the answer
   and the remainder together hold every true item.
3. A model, or a person, with an answer in hand does work only on the remainder.
4. A second question on the same tree is answered in about a second on a tree of
   Django's size.

## 4. Non-goals

- A long-running service or a library interface. The answer shapes are designed so
  that one can serve them later; this design is the command line.
- Resolving more names. `QuerySet.filter` stays unresolved; the engine now says so.
- Names that are not written: `getattr(x, "read")`, a function passed as a value and
  called under another name. Every answer states this boundary once.
- Languages other than the ones the dependency half reads.

## 5. Anti-goals

- **"Complete" said of an answer that is not.** A wrong claim of completeness is worse
  than no claim; the first bar of section 8 is on it.
- **A remainder nobody can use.** 1,647 places is a true answer and must be given as a
  count with a way to list them, not printed by default.
- **A stale answer.** What is kept between calls is keyed by everything it was derived
  from.

## 6. The design

### 6.1 The questions

| Command | Question | Remainder |
|---|---|---|
| `users <address>` | Which definitions reference this one directly? | The places of that name the engine did not settle (6.2) |
| `uses <address>` | Which definitions does this one reference directly? | The names the definition writes that the engine did not settle, with text and line |
| `reach <a> <b>` | Does `a` depend on `b`, directly or through others? One shortest chain if yes. | For a "no": the unresolved names in every definition reachable from `a`, counted, and those named like `b` listed |
| `changed <rev> <rev> [path]` | Which definitions under `path` were added, removed, or had their code changed? | None: this is the syntactic half. Always complete |
| `origin <address>` | Where and as what was this definition first created; each rename and move since. | The steps the matcher guessed, with their scores; whether the history is shallow |
| `changes <address> [--since <rev>]` | In which commits was its code changed? | As `origin` |
| `copies <address>` | Which definitions have the same code, apart from formatting and comments? | None. Always complete |

`show`, `diff`, `lineage`, `defs` and `dupes` stay as they are; these commands are
other views of what those compute. Each takes `--at <rev>` where it reads one
revision, and `--json`.

### 6.2 Three lists, which together hold every written reference

A user of `T` writes a name that refers to `T`. The first draft of this design said
the engine misses a user only where it left that name unresolved. The check of the
draft against the code showed that is false: a true user's name can also be resolved,
wrongly, to another definition of the same name (the indexer's types pick
`Request.read` for a `Response`); be a symbol of the repository the engine could not
place (a definition in a stub, in a file not read); or be an occurrence the engine
never turned into a name. So the guarantee is made of all three cases.

Take every place in the files read where a name is written, outside import
statements, whose text is `T`'s own name, **or a name an import of that file gives
`T`** (`from m import gettext as _`: `_`), **or, for a class's `__init__` and `__new__`,
the class's name**. Each such place is in exactly one of:

1. **the answer**: the engine resolved it to `T`;
2. **elsewhere**: the engine resolved it to another definition, a local, or a symbol
   outside the repository. Given as counts by what it was resolved to, the places on
   request. This is the indexer's word on types; the engine repeats it and does not
   vouch for it;
3. **the remainder**: everything else. Unresolved, turned away, a symbol of the
   repository with no definition the engine read, an occurrence on no name.

Narrowing, by what the source shows and nothing else:

- if `T` is a method or another member of a class: names that directly follow the
  separator, and bare names written in the body of `T`'s own class (`@host.setter`,
  `alias = read`);
- if `T` is a top-level function, class or constant: bare names, and names after the
  separator where the index says the name in front is a module or says nothing of it.

Nothing else narrows. An answer is **complete** when the remainder is empty and no
file of the tree was left unread (ignored, too large, unparsed); `elsewhere` does not
make it incomplete, and its count is always shown beside the word.

What "refers to" means here is the language's static rule for a written name. A call
that reaches `T` at run time because `T` overrides the method that was named, a
descriptor, a signal, a template: none of these writes `T`'s name as a reference to
`T`, and none is covered. `uses` is the same partition over the names the definition
itself writes.

### 6.3 The answer

One shape for every command, in JSON:

```json
{
  "question": "users",
  "target": "httpx/_models.py:Response.read",
  "at": "26d48e0…",
  "answer": ["tests/…:test_read", "…"],
  "complete": false,
  "remainder": {"count": 7, "items": [{"in": "tests/…:test_x", "line": 41, "text": "read", "why": "unresolved"}]},
  "elsewhere": {"count": 21, "by": {"httpx/_models.py:Request.read": 19, "outside": 2}},
  "files_not_read": 0,
  "not_covered": ["names not written (getattr, a value bound to another name by assignment)", "calls that reach an override at run time"],
  "notes": ["a class's __init__ is listed for a mention of the class"]
}
```

`remainder.items` holds at most 50 entries unless `--all` is given; `count` is always
the whole number. In text, the answer, then one line: `complete (21 resolved to other
definitions of that name)`, or `7 places not settled (--remainder lists them); 21
resolved to other definitions of that name`.

The two known false entries (section 2) are removed in these commands: a definition is
not listed as its own user through its own second part, and `users` of a class's
`__init__` lists only the definitions that call the class, when the language data says
what a call is; until it does, `notes` says so.

### 6.4 Keeping the graph between calls

The graph of a tree is kept beside the positions and read instead of derived when its
key matches. The key is everything the graph is derived from: the tree, the positions'
key, the ignore set and the size limit (they decide which files are read), the file
budget, the versions of the parser and of the language's rules, and a version of the
code that derives the graph. `--fresh` derives it again. This reverses a rule of the
earlier designs ("nothing derived from syntax is stored"; the graph is "derived on
every call and never stored" because it depends on those options): they kept only what
the indexer said so that a rule could change without running the indexer again. That
still holds, since the positions stay as they are and a new graph version only costs
the derivation (seconds), not the indexer (minutes).

### 6.5 What this touches

- The command line: seven commands and their rendering.
- The graph crate: listing unresolved names by text; shortest chains; the kept graph.
- `docs/json.md`.

Nothing of the matcher, the hashes, the positions or the rules that resolve names.

## 7. Approaches

**A. Question commands with a remainder. Chosen.** It turns "a missing entry proves
nothing" into a bounded list.

**B. Only add a completeness flag to `show`.** Cheaper, but a model still assembles
`reach` and `changed` from parts, and a flag without the places is nothing to act on.

**C. Raise how much the engine resolves until the remainder does not matter.** The
names that matter most (`QuerySet.filter`) need types the indexer does not have; and
without a remainder, whatever is left is still invisible.

**D. A service first.** The right home in the end, but it cannot be judged until the
answers themselves are known to be sound and useful.

## 8. The measurement

**Before anything is built**, one throwaway measurement, with code written against the
graph crate and thrown away: the sizes of the three lists of 6.2, with its two
narrowings, for every target of the three existing exams and for twenty common names
(`filter`, `get`, `save`, `read`, `close` and the like; for each, the definition of
that name with the most resolved users). And for the items the existing keys hold that
the engine's answer lacks or adds (one of each is known, on Django): which list each
falls in. If the median remainder for the exams' targets is above 20 places, or a true
item falls in no list, the design comes back before the build.

**Keys written blind**, before the code: the three existing keys, and a new one of 20
"who uses" questions on Django whose targets have common names and are often called on
values whose type is hard to tell (managers, querysets, forms, responses). For each,
the key lists by reading: the true users, and the places that genuinely cannot be
decided from the code. No tracer: what a program reaches as it runs is not what this
design claims (6.2).

**Freeze, then once:**

1. **Sound.** For every `users` and `uses` question of the four keys, every true item
   and every undecidable place is in one of the three lists. **Bar: all of them; each
   miss listed, and at most 1 percent missed.**
2. **Right when it says so.** Among answers marked complete, **none** lacks a true
   item in its answer. And of the true items, **at most 2 percent** are in `elsewhere`
   (the indexer's types were wrong), each listed.
3. **Useful.** With the question commands, a model answers the Django exam with **at
   most half the tokens** of the reading-only run, and no more items wrong. Run on
   both models used so far.
4. Reported, no bar: the share of questions complete; the sizes of the three lists by
   question; the time of a second query on Django (goal: about a second).

## 9. Tests

- Each command on small trees with hand-made indexes: a complete answer; an answer
  with a remainder; each narrowing of 6.2 and a case where it must not narrow; a
  target defined twice; a property and its setter; a class and its `__init__`.
- `reach`: a chain through a method; a cycle; a "no" with and without unresolved names
  on the way.
- The kept graph: read when the key matches; derived again when the tree, the
  positions or the version changes; `--fresh`.
- The JSON shape, pinned, for every command.
- The real indexer: the answers on httpx for the exam's twelve `users` and `uses`
  questions, pinned.

## 10. Calls the designer made

1. **The command line first**, the owner's choice.
2. **Three lists that partition every written name of that text** (6.2), after the
   check of the first draft showed that "unresolved" alone does not hold every miss.
   The guarantee is the partition, not the indexer's types.
8. **What runs is not claimed.** Overrides reached by dispatch, descriptors, signals:
   stated in every answer, not covered, and the new key is written by reading, without
   a tracer.
9. **An answer is not complete if any file was left unread.**
3. **The graph is kept between calls** (6.4), reversing an earlier rule for the
   derivation only.
4. **Seven commands, not one query language.** A query layer is in the long plan; this
   is the set the exams asked for.
5. **The two known false entries are removed here** and left as they are in `show`.
6. **Bar 3 is on tokens at equal accuracy**, since accuracy was level in every exam.
7. **The remainder is measured before the build** and can send the design back.

## 11. Risks

| Risk | What happens if it bites | Answer |
|---|---|---|
| The remainder is too large to help on the names people ask about | "Not settled: 1,647 places" | It is the truth and is said in one line; the first measurement shows how common that is before anything is built |
| The key and the engine share a blind spot, both reading names statically | Bars 1 and 2 pass and prove less than they seem | The new key is of run-time targets, checked with a tracer where possible |
| A narrowing of 6.2 drops a true user | An answer marked complete that is not | Bar 2; two narrowings only, each with a test where it must not apply |
| The indexer resolves a true user to another definition of the same name | It sits in `elsewhere`, and the answer may say complete | Shown as a count beside the word; bar 2 puts a limit on it and lists each |
| The kept graph is served stale | A wrong answer after an engine update | The key holds a version; `--fresh` |
| Three items are queued ahead (the module-file rule, failing loudly without the indexer, one bad file taking down the index) | This waits | Build order below |

## 12. Order

After the module-file build and the fail-loudly and `setup` design already queued: a
question command that silently has no dependency half would be the same defect again.

## 13. Left to the builder

- Byte ranges for names the graph keeps without them today, so that a place has a line.
- How the kept graph is encoded and where its version lives.
- The text rendering.
- How the tracer for the new key is run.

## 14. What the agent benchmark needs (added 3 December, after approval)

Asked for by the session that will run the model arms, at the owner's request, so that
bar 3 can be tried before anything is built. Recorded here by the building session;
nothing above is changed by it.

**Part of the measurement before the build (section 8, first paragraph):**

1. Besides the sizes of the three lists, the whole answer of 6.3 is written as a JSON
   file, one per command and target, under `target/`, with an index file from target to
   file: for every `users` and `uses` target of the httpx and Django exams and for the
   twenty common-name Django questions. A small script can then stand in for the
   commands in a model arm.
2. The same for the other commands the exam questions use (`changed`, `origin`,
   `changes`, `reach`, `copies`) where the throwaway code gives them cheaply. Which it
   cannot give is said, and those questions are left out of the stand-in arm.
3. The new key of twenty questions carries each question's text in the format of the
   existing exams' question files, so that a model arm can be run on it too. It is the
   set where answers are incomplete.

**For the build, later:**

4. The time of a first and of a second query on httpx, the 582-file Django project and
   Django, printed in a form a script can read.

**Proposed for section 8, not yet approved by the owner as bars:** three runs per arm,
reported as a range; wall time beside tokens (at most half of reading, on Django); the
cheaper model with the commands against the larger model reading; on the questions
with incomplete answers, no more false items than reading. The arm's prompt says that
`complete: true` means stop.

**A correction.** Section 13's line "How the tracer for the new key is run" and the
risk table's "checked with a tracer where possible" are stale, by the design's author:
section 8 stands, and no tracer is used.
