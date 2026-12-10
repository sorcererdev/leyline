# The name round asks about containers: outcome

What was built from `2026-12-09-name-round-containers.md`, and how it was checked.
Branch `name-round-containers`, 9 December 2026; the code measured is the tag
`frozen-name-round-containers`. The design is
`docs/design/2026-12-09-name-round-containers.md`.

## What is built

One rule more in the round that links by name: when each of two definitions sits
directly in a container, and neither container has a link from any pass, the pair is
linked only if the two containers have the same name. A container's name is read as a
definition's is, without a prefix the language's data lists and without an ordinal.
`EVENTS_VERSION` is 7, so every store is rebuilt on first use.

## How it was checked

One task, built by a fresh builder; reviewed on the most capable model, which was also
the review of the branch; one fix round and its re-review. The whole suite passed on
the task and on the fix (70 result lines, none failed).

The review found the rule right and half of it untested: the check that the new side's
container is unlinked could be removed with every test still passing. The fix round
added that test and two more (a container linked as a guess counts as linked; an
ordinal on a container's name is ignored). Each new test fails under the one change it
guards against.

### On frozen code

Each history indexed from nothing and every event compared with the engine before the
change:

| | Django | httpx | Olifant |
|---|---|---|---|
| Events before → after | 55,283 → 55,283 | 15,685 → 15,685 | 11,518 → 11,518 |
| Links by name before → after | 15 → 15 | 31 → 25 | 4 → 4 |
| Events that differ | none | the six pairs | none |

The six pairs are `created` and `deleted` again, and they are the six the design names:

| Commit | Pair | Score | Judged |
|---|---|---|---|
| `86263fa0` | `PoolManager.__aenter__` → `ConnectionPool.__aenter__` | 0.500 | same |
| `d6628ca8` | `Adapter.__aenter__` → `Dispatcher.__aenter__` | 0.500 | same |
| `8627b628` | `SyncClient.prepare_request` → `AsyncClient.prepare_request` | 0.438 | another thing |
| `8627b628` | `SyncClient.__init__` → `AsyncClient.__init__` | 0.437 | another thing |
| `f72fa688` | `ProtocolConfig.__repr__` → `HTTPVersionConfig.__repr__` | 0.323 | same |
| `f72fa688` | `ProtocolConfig.__init__` → `HTTPVersionConfig.__init__` | 0.297 | same |

Of the pairs two readers judged, 40 are now linked and 2 of them are wrong. The rule
was chosen after those verdicts were read, so this is what it does to judged pairs and
not a test of it.

Django Q14 (`origin`) and Q18 (`changed`) answer as before, word for word; the history
of `httpx/_types.py:AuthTypes` still runs through the link by name at 0.40, so httpx
Q17 still equals its key. The ignored corpus tests pass. Indexing from nothing took
88 s on Django and 14.8 s on httpx, as before.

## What the build changed in the plan

- **A second pin of the version** stands in `params.rs`' own test of the fingerprint.
  The plan did not list it; it moved with the version, as it did the time before.
- **The plan's tests left one half of the rule unpinned** (above). Three tests were
  added in the fix round.
- The plan's four rulings stood.

## Known after this

- Four pairs judged right are no longer linked: methods of a class renamed and
  rewritten too far for the class itself to be linked. With the sixteen left unlinked
  before, twenty.
- A wrong guess is still possible between same-named methods of two containers of one
  name, or where one container is linked. One of the two wrong pairs that remain is of
  the second kind (`ConnectionPool.__aenter__` → `Client.__aenter__`, 0.500).
