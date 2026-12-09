# Name evidence: the pairs, before the build

Throwaway code for the measurement of section 10 (steps 1 to 4) of
`docs/design/2026-12-08-two-engine-limits.md`. It lists every pair of a deleted and a
created definition that rules 1 to 5 of section 9.1 give over an indexed history, with the
score the matcher would give the pair, so that readers can judge each pair before the
second round of the last pass is built.

- `pairs.py STORE REPO SCORER WORKDIR OUT.json` reads a lineage store built by the engine
  with part 1 alone, and the repository with `git show` only.
- `scorer/` is a small binary that scores pairs with the language crate's public functions,
  as `State::pair_score` does for a pair without members.

Nothing here is used by the engine or by any test.
