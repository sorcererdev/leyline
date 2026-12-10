# The name round asks about containers

Short design, 9 December 2026. Status: **approved by the owner on 9 December 2026**. The
plan is `docs/plans/2026-12-09-name-round-containers.md`; the outcome is
`docs/plans/2026-12-09-name-round-containers-outcome.md`. A small change to the round that links
by name (`docs/design/2026-12-08-two-engine-limits.md`, section 9); rule numbers below
are that section's.

## Why

The round compares a definition's own name and does not ask what holds it. A name a
language mandates (`__init__`, `__repr__`; in Rust `fmt`, `new`, `from`, `default`) is
then weak evidence: when two unrelated classes are deleted and created in one commit
and neither is linked, their same-named methods are linked as a guess. Two of the four
wrong links of the measurement are of this kind. Rust comes next, where every method
of a trait's implementation has such a name, and its design says a method of one
trait's implementation must not be taken for another's.

## Approaches

| | On the 46 judged pairs | |
|---|---|---|
| **Same container name** (chosen by the owner, 9 December) | 40 linked, 2 wrong | Keeps the link when a class keeps its name and is rewritten or moved |
| Never link methods of two unlinked containers | 39 linked, 2 wrong | Loses that link too |
| Leave the round as it is | 46 linked, 4 wrong | A wrong `fmt` link in Rust, labelled a guess |

The numbers show what each does to pairs already judged. The rule was chosen after
those verdicts were read, so they are not a test of it.

## The rule

One rule is added to 9.1:

7. when each of the two sits directly in a container, and neither container has a link
   from any pass, the two containers have the same name, read as rule 3 reads a name.

Nothing else changes. A pair with one definition at the top of a file, or with a
container that is linked (to anything), is judged as before. Rule 4 is counted as
before, without regard to this rule. Containers are still never linked by name, so the
order within the round still decides nothing.

## Goals, and what must not happen

- The six judged pairs the rule is meant for are no longer linked; no other event of
  Django's, httpx's or Olifant's history changes.
- Must not happen: a pair that is linked today and is not one of those six stops being
  linked; any pass but the name round changes; `NAME_FLOOR` or any other constant
  changes.

## Constraints

- The freeze is lifted for `crates/montjoie-history/src/matching/referenced.rs` and for
  `EVENTS_VERSION` in `params.rs`, which becomes 7. Nothing else under `matching/`
  changes, and no language data.
- `docs/json.md` and `docs/store.md` say what the engine does; both are updated.

## How it is checked

- Tests beside the round's own: two methods of one name under two unlinked classes of
  different names are not linked, at a score over the floor; under two unlinked classes
  of one name they are; with one class linked they are; a top-level function and a
  method are.
- On frozen code, each history indexed from nothing and every event compared with
  today's: the six pairs (httpx: `PoolManager`→`ConnectionPool` `__aenter__`,
  `Adapter`→`Dispatcher` `__aenter__`, `SyncClient`→`AsyncClient` `prepare_request` and
  `__init__`, `ProtocolConfig`→`HTTPVersionConfig` `__repr__` and `__init__`) are
  `created` and `deleted` again, and nothing else differs. Django keeps its 15 links,
  httpx has 25, Olifant its 4. Anything else that moves stops the work.
- Django Q14 and Q18 and httpx Q17 still equal their keys.
- No new reading by the two readers: the pairs that stay linked are a subset of those
  already judged.

## Left to the builder

- How the round learns a definition's container and whether that container is linked.
- The wording of the two documents.

## Known after this

- Four of the six pairs that stop being linked were judged right (a class renamed and
  rewritten too far to be linked itself). They join the sixteen right pairs already
  left unlinked.
- A wrong guess is still possible between same-named methods of two containers of one
  name, or where one container is linked.
