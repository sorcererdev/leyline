# The Name Round Asks About Containers: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Two definitions of one name that each sit in a container no pass linked are linked by name only when the two containers have the same name.

**Architecture:** One more condition in `name_round` (`crates/leyline-history/src/matching/referenced.rs`), read from what the matcher's state already holds. `EVENTS_VERSION` becomes 7 so every store is rebuilt.

**Tech Stack:** Rust, the existing crates. No new dependency.

**Spec:** `docs/design/2026-12-09-name-round-containers.md` ("the design"). The rules it adds to are section 9.1 of `docs/design/2026-12-08-two-engine-limits.md`.

## Global Constraints

- The freeze is lifted for these and no more: `crates/leyline-history/src/matching/referenced.rs`; the constant `EVENTS_VERSION` and its comment in `crates/leyline-history/src/params.rs`; the version pin in `crates/leyline-history/tests/lineage.rs`; `docs/json.md`; `docs/store.md`. `matching/state.rs` is read, not changed. Nothing else under `matching/`, no other constant, no language data.
- No language's name and no literal `_` standing for a language's convention in any file under `crates/*/src` except `crates/leyline-lang/src/registry.rs` (`scripts/check-language-neutral.sh` must pass). Tests may name languages.
- No test and no builder runs the real indexer, `npm`, `npx` or any installer.
- The task ends with `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean, `scripts/check-language-neutral.sh` passing and `cargo test --workspace --no-fail-fast` passing, its whole output written to a file (run it in the background; it takes several minutes). The ignored corpus tests are the controller's.
- A pin that moves for any cause but the version is not updated: stop and report it.
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **A container inside a container:** the container compared is the one the definition sits directly in, not the outermost. Test below.
2. **Container names that differ only by what rule 3 ignores** (a prefix the language's data lists, an ordinal): they are the same name. Test below.
3. **One container linked and the other not:** judged as before the change. Test below.
4. **A container linked as a guess** by an earlier pass or by the votes: it has a link, so the rule does not apply.
5. **A definition at the top of a file on one side and in a container on the other:** judged as before; the existing test `a_moved_and_rewritten_function_is_linked_by_its_name` is its guard.

---

### Task 1: The rule

**Files:**
- Modify: `crates/leyline-history/src/matching/referenced.rs` (`name_round`, and its tests module)
- Modify: `crates/leyline-history/src/params.rs` (`EVENTS_VERSION`)
- Modify: `crates/leyline-history/tests/lineage.rs` (`changing_the_events_version_recomputes`)
- Modify: `docs/json.md`, `docs/store.md`

**Interfaces:**
- Consumes, all existing: `Table::info(at).parent: Option<usize>` (the index, in the same file, of the definition that holds it; a file's module is index 0 and is not a container), `Table::info(at).own`, `sorcerer_leyline_lang::bare_name(lang, own)`, `State::old_link`, `State::new_link`, `Table::files[file].lang`.
- Produces: nothing other code calls.

- [ ] **Step 1: Write the tests**, in the tests module of `referenced.rs`, beside `a_class_is_not_linked_by_its_name` and in its manner (`with_state`, `find`, `pair_score`, then `st.referenced()`). Each asserts, before the pass runs, what makes it mean something: that the ends are free, that the method pair scores at least `NAME_FLOOR`, and whether each class has a link.

  - `methods_of_two_unlinked_classes_of_other_names_are_not_linked`: a class `Reader` in `a.py` and a class `Loader` in `b.py`, each with a method `read`, the classes alike too little for any pass to link them and the two `read` at or over the floor. After the pass neither `read` has a link.
  - `a_container_s_name_is_read_as_a_definition_s_is`: the same with the classes named `_Reader` and `Reader`. The two `read` are linked at their score.
  - `a_method_of_a_linked_class_is_linked_by_its_name_as_before`: a class that stays (linked by an earlier pass; the test asserts the link) loses a method `run`; a new class of another name, unlinked, has a `run` at or over the floor. The two are linked at their score.
  - `the_container_compared_is_the_one_directly_around`: `Outer.Inner.run` on the old side and `Wrapper.Inner.run` on the new, no class linked. The two `run` are linked at their score. And `Outer.Inner.run` against `Outer.Other.run`, the two `Outer` unlinked: not linked.

  The existing `a_class_is_not_linked_by_its_name` (two unlinked classes both named `Reader`, their `read` linked) and `a_moved_and_rewritten_function_is_linked_by_its_name` stay as they are: they are the guards for the cases that must not change.

- [ ] **Step 2: Run them.** `cargo test -p sorcerer-leyline-history --lib matching::referenced` Expected: the first test and the second half of the fourth FAIL (the pairs are linked today); the others pass. Record which failed.

- [ ] **Step 3: Add the rule to `name_round`.** A pair is skipped when both definitions have a parent that is not their file's module, neither parent has a link (`old_link` of the old one's, `new_link` of the new one's), and the parents' names differ; a parent's name is `bare_name` of its `own`, with its own file's language. The doc comment of `name_round` gains the rule in a sentence, as rule 7.

- [ ] **Step 4: Run the tests of step 2.** Expected: all pass.

- [ ] **Step 5: Raise the version.** `EVENTS_VERSION` is 7, with a line in its comment in the form of the others: `7: the round by name does not link two definitions whose containers are both unlinked and differently named.` Move the pin in `changing_the_events_version_recomputes` from 6 to 7.

- [ ] **Step 6: The two documents.** `docs/store.md`: the version is "now 7", with the note for 7. `docs/json.md`: the sentence about a guess from the name (near line 325) gains the condition, in plain words: when each of the two is inside a container and neither container was linked, the containers must have the same name.

- [ ] **Step 7: Check and commit.** Run what Global Constraints lists. Then:

```bash
git add -A crates/leyline-history docs/json.md docs/store.md
git commit -m "history: the round by name asks that two unlinked containers share a name"
```

---

## After the task

The controller's, in this order:

1. The review of the task, which is the review of the branch: on the most capable model, against this plan and the design.
2. The code is frozen and tagged `frozen-name-round-containers` (local; not pushed). Then, once:
   - Django (3,000 commits), httpx (1,499) and Olifant (1,038) indexed from nothing, and every event compared with the stores of the engine on `main` (`target/two-limits/frozen/`): the six pairs the design names are `created` and `deleted` again, and nothing else differs. Anything else that moves stops the work.
   - `origin` for Django Q14, `changed` for Django Q18 and `changes` for httpx Q17 still equal their keys.
   - The ignored corpus tests.
3. A short outcome, `docs/plans/2026-12-09-name-round-containers-outcome.md`; an entry in `docs/decisions.md`; rule 7 added to section 9.1 of the two engine limits' design with a pointer here.

## Rulings made in this plan

Each is the planner's, and the owner's to reverse.

1. **One task, and its review is the branch's review.** The change is one condition and its tests. Cost if wrong: a second reader would have caught what one missed.
2. **A container's name is read with `bare_name`,** so a prefix and an ordinal are ignored as rule 3 ignores them for the definition itself. Cost if wrong: `_Reader` and `Reader` count as one name for this rule; a few more links than a strict comparison would make.
3. **The container compared is the one directly around the definition.** Cost if wrong: two `Inner` classes inside unrelated outer classes count as the same container.
4. **No new reading by the two readers.** Every pair that stays linked was already judged. Cost if wrong: none known; the comparison of events shows any pair that was not.
