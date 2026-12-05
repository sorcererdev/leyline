# The three lists, measured before the build (3 December 2026)

Throwaway code for section 8 of `docs/design/2026-12-03-question-commands.md` (branch
`question-commands`): how large the three lists of 6.2 are, and where the items of the
answer keys fall. It also writes the answer files of section 14, which stand in for the
commands in a model run. Nothing here is product code.

## What is here

| File | What it does |
|---|---|
| `dump/` | A Rust program against the graph crate: every name of every definition of a tree, with what the engine says it is, as JSON lines. |
| `lists.py` | Reads a dump and the tree's sources; computes `users`, `uses` and `reach` in the shape of 6.3. |
| `run.py` | Runs `lists.py` over the exams' targets and the new key; writes the answer files and `measure.json`. |
| `others.py` | Answer files for `changed`, `origin`, `changes` and `copies`, from the built `montjoie`. |
| `questions.json` | The new exam: twenty "who uses" questions on Django 5.1, in the exams' format. |
| `scopes.py`, `make_questions.py` | How the twenty questions and their directories were chosen. |

Everything written lands under `target/qlists/` (not committed): the dumps, the answer
files in `answers/` with `answers/index.json`, the new key in `key/`, `measure.json`.

## The trees

| Tree | Files | Definitions | Names | Unresolved names |
|---|---|---|---|---|
| httpx 0.28.1 | 60 | 1,304 | 24,750 | 4,998 |
| Django 5.1, less the one file the indexer fails on | 2,787 | 40,711 | 710,715 | 196,927 |
| A 582-file Django project | 582 | 7,974 | 190,578 | 51,527 |

## The new key

Twenty questions, each a method with a common name and one or two directories. Four
readers wrote the key blind, from the source alone: 621 places, each with a verdict. A
fifth reader decided a sample of 123 places again without seeing the verdicts and
agreed on 120. Of the three, one was a line that writes the name twice; the other two
are places where the value has one of two classes by the path taken, now marked
undecidable, their owners accepted either way. The key stands at 353 true places, 266
that are something else, 2 undecidable.

## Sizes

Median number of places, by exam and command (38 targets of the three existing exams,
20 of the new key):

| Targets | Count | Answer | Remainder | Largest remainder | Elsewhere |
|---|---|---|---|---|---|
| 582-file project, users | 8 | 4.5 | 0 | 0 | 0 |
| 582-file project, uses | 6 | 6 | 16.5 | 54 | 15 |
| httpx, users | 8 | 21 | 13.5 | 183 | 26.5 |
| httpx, uses | 4 | 15.5 | 29 | 59 | 17.5 |
| Django, users | 8 | 35.5 | 20.5 | 817 | 32 |
| Django, uses | 4 | 16 | 23 | 33 | 12.5 |
| New key, users within its directories | 20 | 0 | 17 | 38 | 0 |

**Median remainder over the exams' 38 targets: 15 places** (users 8, uses 23). The
design's limit is 20.

For the twenty names written most often after a separator, taking for each the
definition with the most resolved users, over the whole tree: median remainder 8.5 on
httpx, 186.5 on the 582-file project, **865.5 on Django**. On Django a class or a
function is nearly settled (`ForeignKey`: 851 users, remainder 0; `CharField`: 1,352
and 1; `Model`: 2,065 and 613), a method called on a value is not (`QuerySet.annotate`:
3 users, remainder 1,248; `QuerySet.order_by`: 5 and 985; `Model.save`: 210 and 442).

8 of the 58 answers are complete, all on the 582-file project. On Django none can be:
one file is not covered. Only one Django target has an empty remainder.

## Where the keys' items fall

**The three existing exams.** `users`: all 545 items of the 24 keys are in the answer
and nothing is added. `uses`: of 125 items, 124 are in the answer; the one missing
(`gettext`, imported under the name `_`) is in the remainder. The answers add 38 items
the keys lack: 28 are the `__init__` or `__new__` of a class the target mentions, 8 are
modules written in front of a name (`checks.Error`), one the key accepts as an extra,
and one is right where the key is not (`LazyObject.__reduce__`, called outright).

**The new key.** Of 353 true places: 62 in the answer, 289 in the remainder, **2 in no
list**. Of 266 places that are something else: 176 in `elsewhere`, 90 in the
remainder, none in the answer. Nothing true is in `elsewhere`. The engine is never
wrong here, and it settles little: 18 percent of the true places, and for nine of the
sixteen questions whose key is not empty, an empty answer. Three quarters of the
remainder are true users.

The two places in no list are one case twice: in `django/test/client.py`, a parameter
named `close` receives `response.close` from every caller and is called. Both blind
readers count it a use. The narrowing of 6.2 drops a bare name outside the target's
class, and the design says a value bound to another name is not covered.

By the rule of section 8, **the design comes back**: the median remainder is under the
limit, but a true item falls in no list.

Three facts the amendment of the design rests on:

- The six places where the callers write `response.close` to pass it
  (`django/test/client.py`, lines 199 to 260) are in the remainder.
- Keeping every bare name of the target's text, instead of dropping those outside its
  class, would add 9 places to the 619 the twenty questions' lists hold (1.5 percent),
  and would put the two places in the remainder. Over all of Django it adds 16 places
  for `close`, 120 for `filter`, 22 for `get`, 24 for `save`.
- The Django dump is of the tree without the one file the indexer fails on. Its places
  were added from the source at the tag, to the remainder, as "file not covered" (for
  instance 1 of the 54 remainder places of `django/shortcuts.py:render`).

## After the amendment (4 December 2026)

The design was amended and the owner approved it. The key and the questions were
revised to it:

- The two places in `django/test/client.py` are marked `carried`, and their two owners
  left that question's answer (six users became four). The key stands at 351 true
  places, 266 that are something else, 2 carried, 2 undecidable.
- Every question's text gained the rule that a parameter or a variable holding the
  definition is another name. It also says now that `BaseManager` writes its own `all`:
  the key of the question on `QuerySet.all` rests on that, and the text had not said it.
- Run again against the revised key, all 351 true places are in the answer (62) or the
  remainder (289), and the two carried places are in no list. The answer files did not
  change. The figures above this section are the measurement as it was taken.
- `others.py` counted too few commits for `changes`: it left out the event kind
  `identifiers_changed`, which is a change to the code. Corrected, one answer moved
  (a count of 2 became 3, as its key has it), and 12 of the 22 answers of the other
  commands now equal their keys.

## After the kinds amendment (5 December 2026)

The owner approved that `changed` and `changes` say of each item what it is and how it
changed (section 16 of the design). `others.py` now writes those answers in that
shape, and compares them with the keys again:

- `changed` holds every definition `diff` lists, each with its `kind` and its `change`.
  As listed, 1 of the 8 answers equals its key, as before. With the items of kind
  `module` and of change `reordered` left out, 7 of 8 do. The eighth differs by six
  nested `Meta` classes, each its own definition, and by a class written inside a
  top-level `if`, which is no definition to the engine: its change shows as the
  module's.
- Listing every definition added two items over the eight questions: one reordered
  class on httpx, and on Django a function that differs only by a renamed constant,
  which its key counts and the answer lacked before.
- `changes` lists the commits with the kinds of their events. The four questions that
  ask for a count give their key when the commits with a kind that changes the code
  are counted. Two of those answers also list a commit that only moved the definition
  with its file.
- The 14 answers of `origin`, `changes` and `copies` compare as before: 11 equal
  their keys.

The section below is the measurement as it was first written.

## The other commands

`reach`: all 12 answers of the three exams equal their keys. `origin`, `changes`,
`changed`, `copies` come from the built `montjoie` and are the tool's own answers,
differences from the keys included: 11 of 22 equal the key. Of the eleven that differ,
seven are `changed` answers (the module itself is listed when its top-level code
changed, a nested `Meta` class is listed, a definition whose references alone changed
is not), and one each is an address at a tag, a first commit, a count of commits and a
pair of copies.

## To run it again

```bash
export MONTJOIE_HOME=$PWD/spikes/2026-12-setup/home
CARGO_TARGET_DIR=$PWD/target/spike-qlists cargo run --release --manifest-path spikes/2026-12-question-lists/dump/Cargo.toml -- -C target/corpora/django --store target/qlists/django.db --at exam-tool --out target/qlists/django.jsonl
python3 spikes/2026-12-question-lists/run.py
python3 spikes/2026-12-question-lists/others.py
```

`run.py --private` adds the sizes for the third exam. It needs a dump of that project
as `target/qlists/private.jsonl` and its files as `target/qlists/private-tree/`.

## After the build

`real.py` asks the built commands every question of the four keys and compares each
answer with its key; `places/` is a small program against the library that gives, for
a `users` question, each candidate place with the list it fell in (the command line
gives the answer by definition and `elsewhere` by count). Results:
`docs/plans/2026-12-05-question-commands-outcome.md`.

```bash
export MONTJOIE_HOME=$PWD/spikes/2026-12-setup/home
cargo build --release
CARGO_TARGET_DIR=$PWD/target/spike-qplaces cargo build --release --manifest-path spikes/2026-12-question-lists/places/Cargo.toml
python3 spikes/2026-12-question-lists/real.py warm
python3 spikes/2026-12-question-lists/real.py measure
```

`warm` makes the stores under `target/qcmd/` from nothing and times a first and a
second question; `measure` runs no indexer. The third exam is asked only when
`MONTJOIE_PRIVATE_REPO` names its project, and only counts of it are written.
