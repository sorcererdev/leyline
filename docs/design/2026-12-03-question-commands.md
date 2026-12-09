# Questions the engine answers, and how complete each answer is

Design, 3 December 2026. Status: **approved** by the owner on 3 December, then
**amended after the measurement of section 8**; the amendment (section 15, and the
passages it names) was **approved** by the owner on 4 December. A second amendment
(section 16: each item of `changed` and `changes` says what it is and how it changed)
was **approved** by the owner on 5 December, as the question "should `changed` and
`changes` list each item's kind"; its detail is the designer's (calls 14 to 16). On
the same day the owner decided that **bar 3 stays on tokens**, with the time reported
beside it and under no bar. Written in a side session.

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
| `users <address> [path]` | Which definitions reference this one directly? With `path`, only those in files under it. A module is refused (amended, section 17). | The places of that name the engine did not settle (6.2) |
| `uses <address>` | Which definitions does this one reference directly? A target that holds other definitions stands for all of them (amended, section 17). | The names the definition writes that the engine did not settle, with text and line |
| `reach <a> <b>` | Does `a` depend on `b`, directly or through others? One shortest chain if yes. | For a "no": the unresolved names in every definition reachable from `a`, counted, and those named like `b` listed. It has no `elsewhere` (amended, section 17) |
| `changed <rev> <rev> [path]` | Which definitions under `path` were added, removed, moved or changed, and how each? (amended, 6.3) | None: this is the syntactic half. Complete unless a file of the language was left unread at either revision (amended, section 17) |
| `origin <address>` | Where and as what was this definition first created; each rename and move since. | The steps the matcher guessed, with their scores; whether the history is shallow |
| `changes <address> [--since <rev>]` | In which commits was it changed, and how in each? (amended, 6.3) | As `origin` |
| `copies <address>` | Which definitions have the same code, apart from formatting and comments? | None. Complete unless a file was left unread (amended, section 17) |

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
   request (the counts are built; the places on request are not yet: section 17). This is the indexer's word on types; the engine repeats it and does not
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
file of the tree was left unread (ignored, too large, unparsed, or read with a syntax
error: amended, section 17); `elsewhere` does not
make it incomplete, and its count is always shown beside the word.

**A file the indexer was not shown** (not covered, in the words of
`docs/design/2026-12-03-indexer-failures.md`) is read by the engine all the same: its
definitions and the names they write come from the engine's own parse, as for every
file; only what those names refer to is missing. Every place in it that writes `T`'s
name is in the remainder, with the reason `file not covered`; so is every name a
definition of that file writes, for `uses`. Such a file does not by itself make an
answer incomplete: if it writes no such name, the answer can be complete. One
exception, to agree with `show`: when `T` itself is defined in a file not covered, no
answer about `T` is complete. (Amended: the first text counted such a file as left
unread, and no answer on Django could then be complete. The measurement counted the
one such file's places this way, from the source at the tag.)

**With a path** (amended), `users` takes only the places in files under it: the
answer, `elsewhere` and the remainder are all three cut to those files, and the users
listed are the definitions in them. The path is a file or a directory, given and
matched as `dupes` takes its path (relative to the directory the command runs from,
whole path components); one that matches no file read at that revision is an error.
`complete` then speaks of those files and no others, and the answer says which:
`within` is the path from the repository's root, and `null` without one. This is how a
remainder too long to read is made one a reader can finish. Measured: the new key's
twenty questions, each asked within the one or two directories chosen for it, have a
median remainder of 17 places; over all of Django, the twenty names written most often
have a median remainder of 865.

**A name the code itself binds is another name.** A parameter or a variable that holds
`T` (a function receives `response.close` as its parameter `close` and calls it) is not
a written reference to `T`, whatever it is called: the reference is where `T`'s name is
written to be passed or assigned, and that place is in one of the three lists. The
definition that calls the value under the other name is not a user by this design. It
is the boundary section 4 already draws, said here (amended) because the measurement
met it: two places of 353, both a parameter spelled like the method, which both blind
readers had counted as uses. The six places where its callers write `response.close`
are in the remainder.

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
  "remainder": {"count": 7, "files": 3, "by_directory": {"tests/models": 5, "tests/client": 2},
                "items": [{"in": "tests/…:test_x", "line": 41, "text": "read", "why": "unresolved"}]},
  "elsewhere": {"count": 21, "by": {"httpx/_models.py:Request.read": 19, "outside": 2}},
  "implied": [],
  "within": null,
  "files_not_read": 0,
  "files_not_covered": [],
  "not_covered": ["names not written (getattr, a value bound to another name by assignment)", "calls that reach an override at run time"],
  "notes": []
}
```

`remainder.items` holds at most 50 entries unless `--all` is given; `count` is always
the whole number. In text, the answer, then one line: `complete (21 resolved to other
definitions of that name)`, or `7 places not settled (--remainder lists them); 21
resolved to other definitions of that name`.

Amended: `remainder.files` is the number of files its places are in, and
`remainder.by_directory` counts them by the directory that holds the file (that
directory only, not its parents), largest first and then by name, the fifty largest
unless `--all` is given; so a reader can choose a path. A place's `why` is one of five
fixed strings, one for each case of 6.2: unresolved; turned away; a symbol of the
repository with no definition read; an occurrence on no name; file not covered. Their
wording is the builder's and is pinned in `docs/json.md`. `files_not_covered` is the
tree's list, in the shape the indexer-failures design gives it (`path`, `why`),
whatever the path.

The two known false entries (section 2) are removed in these commands. A definition is
not listed as its own user through its own second part. And a class's `__init__` and
`__new__` are kept apart from what is written (amended): a place that writes the
class's name refers to the class, and only implies its constructor. So `uses` lists the
class in `answer` and its `__init__` and `__new__` in `implied`; `users` of an
`__init__` lists in `answer` the definitions that write `__init__` itself
(`super().__init__`) and in `implied` those that only write the class's name.
`implied` is a sorted list of addresses like `answer`, and empty for every other
target. It holds what the graph holds today for such a mention and resolves nothing
new: a class that writes no constructor of its own implies none. The three lists of
6.2 are unchanged by it: they sort places, and a place that writes the class's name
and is resolved to the class and its constructor is an answer place as before;
`implied` only says which definitions of the answer got there by the class's name.
Which of them call the class is not said, until the language data says what a call is;
a note says so. `reach` follows these edges as it does today.

**What an item of `changed` and of `changes` is** (amended, section 16). "Changed" has
more than one meaning: a module whose top-level code changed, a class nested in
another, a function that differs only by a name renamed elsewhere are each a change by
one reading and none by another. A reader who stops at the answer takes whatever
reading the answer was built on. So in these two commands an item of `answer` is an
object that says what the definition is and what happened to it, the answer holds
every reading, and the reader keeps the items the question means.

`changed`: one item for each definition that `diff` puts in a list of its syntactic
half (`added`, `removed`, `changed`, `reordered`, `moved`, `references_updated`) and
whose address at either revision is under `path` (a path given and matched as `users`
takes its own), sorted by `address`:

```json
{"address": "src/billing/totals.py:net_total", "from": "src/invoices/totals.py:total",
 "kind": "function", "change": "body_changed", "guess": 0.875}
```

- `address`: at the second revision; at the first for a removal. `from`: the address
  at the first revision when it differs, else `null`.
- `kind`: what the definition is, as `defs` says it: `module`, or the language's own
  kind (`function`, `class`, `constant`, ...). A member's address shows what it is
  nested in.
- `change`: what happened to its content, one of seven. `added`, `removed`,
  `body_changed` and `identifiers_changed` change its code. `references_updated`: it
  differs only by names renamed between the two revisions. `reordered`: its members
  are in another order. `moved`: nothing but its address. An address that changed
  together with one of the others shows in `from`.
- `guess`: as `diff` gives it. A guess does not make the answer incomplete: were it
  wrong, the item would be a removal and an addition, of the two addresses it holds.

Which list a definition is in is `diff`'s rule, unchanged: each is in at most one; a
class or a module that only gained or lost members is in none, its members are; one
that went with its container and did not change is in none, the container is. A
module is an item with `body_changed` when code at its top level, outside every
definition, changed. That is also where a change shows to what the engine does not
take for a definition (a class written inside a top-level `if`).

`changes`: one item for each commit that recorded an event of the definition's
lineage (with `--since`, the commits not in that revision's history), in the order
`lineage` gives them:

```json
{"commit": "<full id>", "time": "2026-03-02T09:14:00Z", "kinds": ["renamed", "body_changed"],
 "address": "src/billing/totals.py:net_total", "from": "src/billing/totals.py:total", "guess": null}
```

- `kinds`: the kinds of that commit's events, as `lineage` names them, in the order
  recorded. `created`, `body_changed` and `identifiers_changed` change the
  definition's code; `references_updated` differs only by names renamed in that commit;
  the others change its address, its members or their order.
- `address`: where the definition is after the commit; `from`: where it was before,
  when the commit renamed or moved it, else `null`.
- `guess`: the lowest score among the commit's events that rest on a guess, else
  `null`. These are the steps the remainder already lists.

Each answer of the two commands says in `notes` which values change the code, in the
words above, pinned in `docs/json.md`. In text, every line says the change, and a
module is marked as one; the rest of the rendering is the builder's. `origin` is not
touched: its answer already names the kind of each step.

### 6.4 Keeping the graph between calls

Amended (section 17): what is kept is the table of names the questions read, which is
made from the graph; the rule below is unchanged.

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

**Measured on 3 December** (`spikes/2026-12-question-lists/README.md` on `main`; the
answer files under `target/qlists/answers/`). Median remainder over the 38 targets of
the three exams: **15 places** (users 8, uses 23), under the limit. In the three
existing keys every true item is in the answer or the remainder. In the new key, of
353 true places 62 are in the answer, 289 in the remainder and **2 in no list**; no
true place is in `elsewhere` and no other place is in the answer. So the design came
back, and section 15 says what was changed. With the two places marked `carried` as
below, the key holds 351 true places, all in the answer or the remainder.

**Measured after the build, on 5 December**, with the commands themselves and the real
indexer (`docs/plans/2026-12-05-question-commands-outcome.md`): bars 1 and 2 are met
on all four keys, with no true item missed and none in `elsewhere`; the median
remainder over the exams' 38 targets is 15 places; in the new key the 351 true places
are 62 in the answer and 289 in the remainder. Bar 3 was run with the commands on
8 December and is **not met**: 67 and 79 percent of the tokens of reading on the two
models, where the bar is 50, and 19 of 24 questions right on each, where reading got
23 and 24. The table, the questions lost and their causes are in the outcome
document.

**What a key counts** (amended). A true item is a place that writes `T`'s name, as 6.2
defines it, where that name refers to `T`. A place where a value is used under a name
the code itself bound (6.2, last paragraph) is marked `carried` in a key: it is
counted and reported, it is in no bar ("every true item" in bar 1 does not include
it), and the place that passed or assigned `T` is a true item like any other.
`carried` is a fourth value of a place's verdict in the key's files, set by the key's
writer; the exam's question text states the rule, so that a reader and the engine
answer the same question. The engine never says `carried`. On 4 December, with the
amendment approved, the new key's two places were marked so and its question text
gained the rule; the two owners left that question's answer.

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
   both models used so far. (Decided by the owner on 5 December, after the first
   runs of section 15: the bar stays on tokens, and is not moved for having been seen
   to be hard. The minutes of each arm are reported beside it, under no bar.)
4. Reported, no bar: the share of questions complete; the sizes of the three lists by
   question; the share of the true places that are in the answer (18 percent on the
   new key, before the build); the `carried` places; the time of a second query on
   Django (goal: about a second).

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
- Amended, for section 15: `users` with a path (a directory, a file, a path that
  matches nothing; all three lists and `complete` cut to it; `within`); the counts by
  directory, their order and the limit of fifty with and without `--all`; `implied` in
  both directions (`super().__init__` beside a mention of the class, a class with no
  constructor of its own, `__new__`); a file not covered that writes the name and one
  that does not, and a target defined in one; a parameter spelled like the target,
  which is in no list while the place that passes the target is; the JSON shape with
  the new fields.
- Amended, for section 16: `changed` with one definition for each of the seven values
  of `change`, a module among them, a member of a nested class, a definition whose
  address changed with its content (`from` beside `body_changed`), one moved with only
  renamed names (`references_updated` with `from`), a class that only gained a member
  (not listed, the member is), and a path that holds only the first address of a move;
  `changes` with a commit of two events, a commit that only moved the definition with
  its file, `--since`, and a guessed step; the note that names the values that change
  the code.

## 10. Calls the designer made

1. **The command line first**, the owner's choice.
2. **Three lists that partition every written name of that text** (6.2), after the
   check of the first draft showed that "unresolved" alone does not hold every miss.
   The guarantee is the partition, not the indexer's types.
8. **What runs is not claimed.** Overrides reached by dispatch, descriptors, signals:
   stated in every answer, not covered, and the new key is written by reading, without
   a tracer.
9. **An answer is not complete if any file was left unread.** Amended: a file the
   indexer was not shown is not such a file; its places are in the remainder.
3. **The graph is kept between calls** (6.4), reversing an earlier rule for the
   derivation only.
4. **Seven commands, not one query language.** A query layer is in the long plan; this
   is the set the exams asked for.
5. **The two known false entries are removed here** and left as they are in `show`.
6. **Bar 3 is on tokens at equal accuracy**, since accuracy was level in every exam.
   The owner kept it so on 5 December, with the time reported.
7. **The remainder is measured before the build** and can send the design back.
10. **A value under a name the code binds is not a reference** (6.2), even when the
    name is spelled like the target. The other way, keeping every bare name of that
    text, would have put the two measured places in the remainder at a cost of about
    1.5 percent more places; it was not taken because it finds only the carriers that
    happen to share the name, and the answer would then seem to cover what it does not.
11. **`users` takes a path.** The exams' questions on common names were only
    answerable inside a directory; the command says so in its arguments.
12. **A class's constructor is implied, not written**, and listed apart, in both
    directions.
13. **A module written in front of a name stays in `uses`.** The exams' rules did not
    count modules; the name is written and the module is a definition.
14. **`changed` and `changes` list every reading and name each** (6.3, section 16).
    The other way, one narrower meaning of "changed" settled in the design, would be
    right for some questions and silently wrong for the rest.
15. **`changed` holds every definition `diff` lists**, so also the ones the first text
    left out: moved and nothing else, reordered, differing only by renamed names. One
    rule, `diff`'s, and no second one to keep in step with it. Cost: on the eight exam
    questions it adds two items, one of which the key counts.
16. **`changes` is by commit, with the kinds of its events**, not by event: the
    question asks for commits. It lists a commit that only moved or renamed the
    definition too, marked as such.

## 11. Risks

| Risk | What happens if it bites | Answer |
|---|---|---|
| The remainder is too large to help on the names people ask about | "Not settled: 1,647 places" | Measured: for the twenty names written most often on Django the median remainder is 865 places, and for methods called on managers and querysets the answer is nearly empty. It is the truth and is said in one line, with counts by directory and a path to narrow by; bar 3 shows whether that is of use |
| The key and the engine share a blind spot, both reading names statically | Bars 1 and 2 pass and prove less than they seem | The new key is written by reading, by readers who see neither the engine nor its answers, and a second reader decides a sample again; what runs is not claimed |
| A narrowing of 6.2 drops a true user | An answer marked complete that is not | Bar 2; two narrowings only, each with a test where it must not apply. Measured: the member narrowing dropped 9 places of 628 on the new key, none a written reference to the target |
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
`complete: true` means stop. (5 December: the owner decided the second of these. Wall
time is reported beside tokens and is no bar. The other three stay proposals.)

**A correction.** Section 13's line "How the tracer for the new key is run" and the
risk table's "checked with a tracer where possible" are stale, by the design's author:
section 8 stands, and no tracer is used.

## 15. What the measurement changed (3 December; approved 4 December)

The measurement of section 8 was run before the build, and by its rule the design came
back: a true item fell in no list. The numbers are in section 8 and in
`spikes/2026-12-question-lists/README.md`. Five things were changed, each in its place
above and marked "amended":

| What was found | What was changed | Where |
|---|---|---|
| Two true places of 353 are a parameter named like the method, called inside the function it was passed to. The callers that pass the method are in the lists. | Said outright that a name the code binds is another name; keys mark such places `carried`, outside the bars. | 6.2, 8, call 10 |
| For names called on values whose type the indexer lacks, the answer holds 18 percent of the true places, and the remainder over all of Django runs to hundreds or thousands of places. | `users` takes a path; the remainder gives counts by directory. | 6.1, 6.2, 6.3, call 11 |
| `uses` added 38 items the keys lack, 28 of them the `__init__` or `__new__` of a class the target mentions. The other direction, `users` of an `__init__`, was not measured. | Constructors reached by the class's name are listed apart, as `implied`, in `uses` and in `users`. | 6.3, call 12 |
| No answer on Django could be complete, because one file is not shown to the indexer. | A file not covered puts its places in the remainder and does not otherwise make an answer incomplete; `files_not_covered` beside `files_not_read`. | 6.2, 6.3, call 9 |
| The risk table and section 13 still spoke of a tracer. | Removed; the key is checked by a second blind reader. | 11, 13 |

Not changed: the three lists, the two narrowings, the bars' limits, the seven commands,
the kept graph. The risk table's rows on the remainder's size, the shared blind spot and
the narrowings were brought up to date with what was measured.

What the amendment does not settle, and bar 3 will: whether a remainder that holds
most of the true users, three quarters of it true, saves a model anything over
reading. The measurement says the engine is never wrong on those questions and
settles little.

**The first model runs** (4 December, one run per arm, with the answer files standing
in for the commands; a record, not a bar's verdict). The owner approved the amendment
knowing these.

| Exam | Model | Tokens, reading → with the commands | Minutes | Right |
|---|---|---|---|---|
| Django, 24 questions | mid-priced | 239k → 179k | 8.4 → 2.2 | 23 → 16 |
| Django, 24 questions | cheapest | 314k → 221k | 22.5 → 3.6 | 24 → 18 |
| New key, 20 questions | mid-priced | 198k → 177k | 3.9 → 1.8 | 17 → 18 |
| New key, 20 questions | cheapest | 257k → 233k | 5.2 → 4.4 | 18 → 19 |

Bar 3 as written (at most half the tokens, no more items wrong) is not met by these
runs. Every `users` and `reach` question was right in every arm. The questions lost on
the Django exam are `changed`, `origin`, `changes` and `uses` ones, where the arm took
the tool's answer as it was; which of tool and key is right on each has not been
judged. On the new key the commands saved about a tenth of the tokens. Whether bar 3
is on tokens, on time or on both is the owner's to decide, with the proposals of
section 14, before the build of these commands is planned. (Decided on 5 December:
tokens, with the time reported; section 8.)

## 16. What the first model runs changed (approved 5 December)

The eight Django answers the arm with the commands lost (section 15, the table's first
two rows) were judged against the code and the history, by the session that ran the
arms and again by the building session, one excepted:

| Question | Command | Verdict |
|---|---|---|
| Q15 | `changes` | The stand-in script was wrong: it left one kind of code change out of its count. Corrected on `main`; the answer then equals the key. |
| Q14 | `origin` | The engine is wrong: a function that became a method in another file, with an underscore added, is not followed back to its first commit. |
| Q18 | `changed` | Two things. A class written inside a top-level `if` is no definition to the engine (a limit already known). And six nested `Meta` classes are listed, each its own definition, which the key does not count. |
| Q19 | `changed` | A function whose only change is a renamed constant it reads was listed apart, not in the answer; the key counts it. |
| Q17, Q20 | `changed` | The module itself is listed when its top-level code changed; the keys do not count modules. |
| Q10 | `uses` | The key is wrong. |
| Q11 | `uses` | The key leaves out a true reference; arguable, and not checked a second time. |

Four of the eight (Q17 to Q20) turn, wholly or in part, on no fault of engine or key:
the answer was built on one reading of "changed" and the question meant another, and
an arm told to stop at the answer passed it on. The first text of 6.1 ("added, removed, or had their code changed")
does not choose between the readings. So each item now says what it is and what
happened to it (6.3, calls 14 to 16), and the answer holds them all.

**Measured on 5 December**, with the answer files written again in that shape
(`spikes/2026-12-question-lists/others.py` on `main`): as listed, 1 of the 8 `changed`
answers of the two public exams equals its key, as before; with the items of kind
`module` and of change `reordered` left out, 7 of 8 do. The eighth is Q18: the six
nested classes, which their addresses show, and the class the engine does not see.
Holding every definition `diff` lists added two items over the eight questions: one
reordered class, and the function of Q19. The four `changes` questions that ask for a
count give their key when the commits with a kind that changes the code are counted;
two of those answers also list a commit that only moved the definition with its file.
The arms have not been run again.

Not changed: the seven commands, the three lists, the bars, `origin`, and what `diff`
and `lineage` compute. Not settled by this: Q14 and the class inside a top-level `if`,
which are the engine's and are queued apart. Whether bar 3 is on tokens, on time or
on both was open when this was written; the owner decided it the same day (section 8).

## 17. What the build changed (5 December)

The commands were built from `docs/plans/2026-12-05-question-commands.md`. Where the
design was silent or could not stand as written, the builder ruled, and the rulings
that change what is said above are here, each marked "amended" in its place. They are
the builder's; the owner confirms or reverses them with the merge. The result of the
build and the measurement after it are in
`docs/plans/2026-12-05-question-commands-outcome.md`.

| What was met | What was ruled | Where |
|---|---|---|
| A module has no name of its own to look for: as a `users` target its three lists were empty and the answer said complete. | `users` of a module is refused, with one line and exit code 2. "Who imports this module" is not answered; one asks for a definition inside it. | 6.1 |
| "Does module A depend on B" got a "no" marked complete, because a module's own statement names almost nothing. The same for a class and its methods. | In `uses` and `reach` a target stands for itself and every definition inside it (a class with its members, a module with everything in it, a function with what is nested in it). `uses` lists what all of them use and nothing that is inside the target; a note says so. | 6.1 |
| A place the index gave to the target, which the engine turned away, was sorted by its text alone, and a use through a re-exported alias (`import x as y` in one file, `y` used in another) was in no list. | A turned-away place keeps the definitions turned away, and one that holds the target is in the remainder whatever its text. Every text joined to a top-level target's name through the import aliases of any file, one after another, is looked for in every file. | 6.2 |
| A file with a syntax error is read as far as it goes; the rest of it is in no list. | Such a file counts as a file not read for `complete`: in `users` when it is inside the path, in `uses` when it holds a definition whose names are read, in `reach` on a "no" when it holds a definition reached. | 6.2 |
| `reach` sorts no places, so it has nothing for `elsewhere`. | Its `elsewhere` is empty. `remainder.count` is every name not settled on the way; `items`, `files` and `by_directory` are of those that might name the target. A "no" is complete only when nothing on the way is unsettled. Between two languages it is a "no" marked complete, with a note: no indexer resolves a name of one language to a definition of another. | 6.1, 6.3 |
| A file of the language left unread (ignored, too large) may hold a definition that changed, or a copy. | `changed` and `copies` are not complete then, and say how many files. They do not yet count a file read with a syntax error. | 6.1 |
| On a shallow clone, a branch merged after the revision can begin at the clone's boundary, and its first commit then looks like a creation. | `changes --since` on a shallow history is not complete when a commit it lists holds a `created` event. | 6.1 |
| The path of `changed` was repeated as typed, and could be a path of the user's machine. | It is written from the repository's root. A path that is the root is as no path, in `changed` and in `users`. | 6.2, 6.3 |
| `copies` had a size floor in the first plan, taken from `dupes`. | `copies` compares shapes with no floor, and of a definition written twice with the same code it lists the other writing (`f#2`). The shape leaves out docstrings, as everywhere in the engine; a note says so. | 6.1 |
| What is kept between calls. | The table of names the questions read, made from the graph, under the tree's key and a hash of everything else it is derived from; a version moves with any change to what it holds. The dependency file's schema is 3. When nothing is stored for a tree, a question runs the indexer, as `diff` does. | 6.4 |

**Not built, and owed:** the places of `elsewhere` on request (6.2, item 2). The counts
by what a place was resolved to are there; a flag that lists the places is not. A
reader who doubts a count must search by hand until it is.

**Known limits of what was built**, beside those of 6.2:

- `files_not_read` counts the files an ignore file leaves out. In a repository whose
  ignore file names a file of the language, `users` without a path is never complete;
  with a path that holds no such file it can be.
- A definition written twice whose one writing calls itself is not said to reach
  itself.
- The table kept between calls has no checksum, as the positions beside it have none.
