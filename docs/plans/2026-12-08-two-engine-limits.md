# Two Engine Limits: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A definition written inside an `if`, `try` or `with` statement is a definition; and a definition deleted in a commit is linked, as a guess, to one created in it under the same name when their code is alike enough and nothing else linked either.

**Architecture:** Part 1 is language data: seven node kinds join Python's `transparent`, and one new key lets a constant be captured under those statements without class attributes becoming constants. Part 2 is a second round at the end of the matcher's last pass, fed by one new key of language data (the prefixes a name may lose) and one new constant. Between the parts the controller measures part 2's pairs on real histories; part 2 is built only if that measurement passes.

**Tech Stack:** Rust, the existing crates. No new dependency.

**Spec:** `docs/design/2026-12-08-two-engine-limits.md` ("the design"). Section numbers below are its. Where a ruling of this plan (last section) differs from the design's words, the ruling holds; the design is amended with the outcome.

## Global Constraints

- The freeze is lifted for these and no more: `languages/python/language.toml`, `languages/python/tags.scm`, `crates/montjoie-history/src/matching/referenced.rs`, `crates/montjoie-history/src/params.rs`, and `crates/montjoie-history/src/matching/state.rs` only to read the language's data. Still frozen: every other file under `matching/` (`State::link` and `mod.rs` among them), every other constant of `params.rs`, `likeness.toml`, `tests.toml`, `deps.toml`, `POSITIONS_VERSION`, everything under `languages/haskell/`.
- A hash moves only for a module or class that holds a definition this change makes visible. `crates/montjoie-lang/tests/pinned_hashes.rs` and every other pin are the check: a pin that moves is updated in the same commit with its cause in the commit message, and a pin that moves for any other cause stops the task (status BLOCKED, with the pin named).
- No language's or indexer's name, and no literal `_` standing for Python's convention, in any file under `crates/*/src` except `crates/montjoie-lang/src/registry.rs` (`scripts/check-language-neutral.sh` must pass). Tests may name languages.
- No test and no builder runs the real indexer, `npm`, `npx` or any installer.
- A store built under the old language data or under `EVENTS_VERSION` 5 is rebuilt, never read as it is. The tests that hold this today stay green: `a_store_is_kept_under_the_same_language_data_and_extracted_again_under_other` (`crates/montjoie-history/tests/lineage.rs`), `a_store_built_under_other_language_data_answers_as_a_fresh_one` (`crates/montjoie-cli/tests/language_data.rs`), and the fingerprint test of `params.rs`.
- Each task ends with `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` clean, `scripts/check-language-neutral.sh` passing and `cargo test --workspace` passing (run it in the background; it takes several minutes). The ignored corpus tests are the controller's (see the checkpoints).
- Commits end with the trailer the builder's own session specifies.

## Review Focus

1. **A statement that holds a definition and other code, or a definition and nothing else:** the module's own hash does not hold the definition's code, and an edit inside the definition moves the definition's hash and not the module's. Test in Task 1.
2. **A name written in several branches and again at top level:** ordinals follow source order (`f`, `f#2`, `f#3`), so a top-level definition that stands after a twin inside a statement gains an ordinal it did not have. Test in Task 1.
3. **An assignment inside a statement inside a class body, and one inside a function inside a statement:** neither is a constant. Test in Task 2.
4. **A name that is nothing but prefix (`_`, `__`), and an empty prefix in the data:** the name is compared whole; an empty prefix fails at start-up with the key named. Tests in Task 3.
5. **A commit with no vote at all, a name deleted once and created twice, a name deleted as a function and created as a class, a class deleted with its methods:** the round runs without votes; two of a name on one side link nothing; kinds must agree; the class is not linked, and its methods are candidates each on their own. Tests in Task 4.

---

## Part 1

### Task 1: Definitions inside `if`, `try` and `with`

**Files:**
- Modify: `languages/python/language.toml` (the `transparent` line)
- Modify: `docs/json.md` (the `definitions` entry of `defs`), `README.md` only if it says what a definition may sit inside
- Test: `crates/montjoie-lang/tests/extract_python.rs`, and any pin that moves

**Interfaces:**
- Produces: `transparent = ["module", "block", "decorated_definition", "expression_statement", "if_statement", "elif_clause", "else_clause", "try_statement", "except_clause", "finally_clause", "with_statement"]`. No code changes: `addressable_parent` already reads the list.

- [ ] **Step 1: Failing tests** in `extract_python.rs`:
  - `finds_addressable_definitions` (existing): its expected list gains `("windows_only", "function", Some(""))` between `Shop.Till.ring` and `top#2`.
  - `a_definition_inside_each_statement_is_addressable`: one source with a function or class in each of `if`, `elif`, `else`, `try`, `except`, `finally` and `with` at module level, seven names; every one is a definition with parent `""`, in source order.
  - `twins_take_ordinals_in_source_order`: `try: def f` / `except: def f` / then a top-level `def f` give `f`, `f#2`, `f#3`, each with the lines of its own writing.
  - `a_method_inside_a_statement_is_the_class_s_member`: `class C:` with `if X:` holding `def m(self)`: `C.m`, parent `C`.
  - `a_function_inside_a_statement_inside_a_function_is_no_definition`.
  - `a_statement_s_definition_is_not_in_the_module_s_own_code`: two sources that differ only inside the body of a function in a top-level `if`: the function's `shape` differs, the module's `shape` and `skeleton` are equal, and its `tree` differs (corrected in the build: `tree` covers everything inside a definition). And a source whose `if` holds an import and a class: editing the import moves the module's `shape` and not the class's.
  - `a_class_attribute_inside_a_statement_stays_in_the_class`: `class C:` with `if X: rate = 2`: no definition `C.rate` and no constant `rate` (it guards Task 2 as well).
- [ ] **Step 2:** Run them; they fail on the missing definitions.
- [ ] **Step 3:** Change the `transparent` line to the value above.
- [ ] **Step 4:** Run the whole suite. For every other test that now fails, decide by the rule of Global Constraints: the pin moved because its source holds a definition inside one of the seven statements (update it, and list it in the report with the statement and line), or for another cause (stop).
- [ ] **Step 5:** `docs/json.md`: where `definitions` is described, say that a definition may sit inside an `if`, `try` or `with` statement at module level or in a class body, that a name written in more than one branch gets ordinals in source order, and that a function inside a function is still no definition.
- [ ] **Step 6: Commit** `lang: a definition inside an if, try or with statement is a definition`.

### Task 2: Constants inside those statements

**Files:**
- Modify: `crates/montjoie-lang/src/config.rs` (the key), `crates/montjoie-lang/src/rules.rs` (`check_config`), `crates/montjoie-lang/src/extract.rs`
- Modify: `languages/python/language.toml`, `languages/python/tags.scm`
- Modify: `docs/json.md`
- Test: `crates/montjoie-lang/tests/extract_python.rs`, `crates/montjoie-lang/src/config.rs` (its tests), any pin that moves

**Interfaces:**
- `LanguageConfig` gains `#[serde(default)] pub top_level_only: Vec<String>`: definition kinds that are definitions only as members of the module, reached through transparent nodes, and never as members of a container. `check_config` checks it as it checks `containers`.
- In `extract`, a candidate whose kind is in `top_level_only` and whose addressable parent is not the module is not a definition (it is dropped exactly as a candidate with no addressable parent is).
- Python: `top_level_only = ["constant"]`, and the first pattern of `tags.scm` becomes `(expression_statement (assignment left: (identifier) @name) @definition.constant)`.

- [ ] **Step 1: Failing tests:**
  - `a_constant_inside_a_module_level_statement_is_a_definition`: `try: HAS_X = True` / `except ImportError: HAS_X = False` give `HAS_X` and `HAS_X#2`, kind `constant`, parent `""`; and one nested two statements deep (`if A:` holding `try: Y = 1`) gives `Y`.
  - `an_assignment_in_a_class_is_no_constant`: `class C: rate = 2`, and the same inside an `if` in the class body: the definitions are the module and `C`, as today.
  - `an_assignment_in_a_function_is_no_constant`, with the function at top level and with it inside an `if`.
  - `finds_addressable_definitions` is unchanged by this task (its `Shop.rate` is still absent).
  - In `config.rs`: `top_level_only_is_checked`, with `#[should_panic(expected = "top_level_only: tags.scm captures no definition.constnt")]`: the key joins the list `check_config` already checks `containers` by.
- [ ] **Step 2:** Run; they fail.
- [ ] **Step 3:** Add the key, the check and the rule in `extract`; change the pattern and the data.
- [ ] **Step 4: Time it.** Every assignment in every body is now a candidate that extraction discards. Build `--release` before and after this task's change and time `montjoie -C <the main checkout>/target/corpora/django --store <a new file under this worktree's target/> defs --at 5.1 > /dev/null`, three runs each from a new store; report the medians. If the corpus is not there, report that and do not fetch it. If the median after is more than 1.5 times the median before, stop (DONE_WITH_CONCERNS, with the numbers).
- [ ] **Step 5:** The whole suite, with pins by the rule of Global Constraints (here the cause is "a module-level constant inside a statement").
- [ ] **Step 6:** `docs/json.md`: add constants to the sentence of Task 1, and that an assignment in a class body is never one.
- [ ] **Step 7: Commit** `lang: a module-level constant inside a statement is a definition`.

### Checkpoint A (the controller, not a builder)

1. A task review of each task as usual. Then, from a checkout whose `target/` holds the corpora, the ignored corpus tests that need no indexer; every expected file that moves is updated by the controller, each with its cause.
2. Step 5 of section 10, with the release binary of the branch, on Django 5.1 and httpx 0.28.1 against `main`'s: definitions gone (bar: none), added, hashes moved, addresses renumbered; reported beside the counts of 2.1, constants apart.
3. Django's 3,000 commits are indexed from nothing into a new store under `target/`, in the background, and timed (step 9). This store, built with part 1 alone, is the baseline of everything below.
4. **The measurement before part 2** (steps 1 to 4 of section 10):
   - Throwaway code under `spikes/2026-12-name-evidence/` lists every pair rules 1 to 5 of 9.1 give, on the engine with part 1, over the Django and httpx histories: commit, both addresses, kind, the score the matcher's own functions give, both texts, the commit's message. The pairs of classes that rule 2 leaves out are listed apart.
   - Two fresh model sessions each judge every pair from the two texts and the message, without the scores and without each other's verdicts: the same definition carried on, or another thing under the same name. A pair on which they differ counts as wrong.
   - **Bar: of the pairs at or above 0.25, at most one in ten wrong.** Fewer than ten such pairs, or the bar missed: stop, and the list goes to the owner. Tasks 3 and 4 are not started.

---

## Part 2

### Task 3: The prefixes a name may lose

**Files:**
- Modify: `crates/montjoie-lang/src/config.rs`, `crates/montjoie-lang/src/rules.rs` (`check_config`), `crates/montjoie-lang/src/names.rs` (or where the crate keeps its name helpers), `crates/montjoie-lang/src/lib.rs` (the export)
- Modify: `languages/python/language.toml`
- Test: the same files' tests, `crates/montjoie-lang/tests/names_python.rs`

**Interfaces:**
- `LanguageConfig` gains `#[serde(default)] pub name_prefixes: Vec<String>`: what a definition's own name may lose at its front, any number of times, when two names are compared as evidence that one definition carries on another. `check_config` panics on an empty entry with `languages/{name}/language.toml: name_prefixes: a prefix is empty`.
- `pub fn bare_name<'a>(lang: &Language, own: &'a str) -> &'a str`: `own` without a trailing `#<digits>` ordinal, then with every leading occurrence of any entry of `name_prefixes` removed, longest entry first, repeated until none fits. If that would leave nothing, the name without its ordinal is returned whole.
- Python: `name_prefixes = ["_"]`. Haskell's file is not touched; the default is empty.

- [ ] **Step 1: Failing tests:** for Python, `bare_name` of `check`, `_check`, `__check` and `_check#2` is `check`; of `__init__` is `init__`; of `_` is `_` and of `__` is `__`; of `a_b` is `a_b`. For Haskell, `bare_name` of `_f` is `_f` and of `f#2` is `f`. In `config.rs`: `an_empty_name_prefix_is_refused`, with `#[should_panic(expected = "name_prefixes: a prefix is empty")]`.
- [ ] **Step 2:** Run; they fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The whole suite. The language data changed, so stores are rebuilt; no hash and no pin moves by this task. One that does stops it.
- [ ] **Step 5: Commit** `lang: the prefixes a name may lose when names are compared`.

### Task 4: The name as evidence

**Files:**
- Modify: `crates/montjoie-history/src/matching/referenced.rs`, `crates/montjoie-history/src/params.rs`
- Modify: `crates/montjoie-history/src/matching/state.rs` only if the round needs an accessor for the language of a definition's file (one exists for `separator`; follow it)
- Modify: `docs/json.md` (where a `guess` is described)
- Test: the tests of `referenced.rs` and `params.rs`, `crates/montjoie-history/tests/lineage.rs`, any pin that moves

**Interfaces:**
- Consumes: `montjoie_lang::bare_name` (Task 3); `State::pair_score`, `State::free`, `State::same_kind`, `State::link`, as the first round uses them.
- `params.rs`: `pub const NAME_FLOOR: f64 = 0.25;` with a doc comment saying what it guards. It has no tuning variable. `fingerprint()` gains the line `NAME_FLOOR=0x3fd0000000000000` between `WITNESS_SPREAD` and `MAX_FILE_BYTES`. `EVENTS_VERSION` is 6, its comment gaining `6: the last pass ends with a round that links a deleted and a created definition of one name.`
- `referenced()`: the round of 9.1 and 9.2 runs after every link by votes is made, at every depth, and also when there is no vote (today's early return when `votes` is empty must not skip it). The six rules, as the design numbers them:
  1. neither definition has a link;
  2. neither is a module and neither is of a container kind;
  3. `bare_name` of the two own names is equal, each by its own file's language; a definition whose file has no language takes no part;
  4. each is alone: among **all** old definitions without a link (any kind, containers included, modules not), exactly one has that bare name, and likewise among the new. This is counted once, before the round links anything;
  5. `same_kind`;
  6. `pair_score` is `Some(s)` with `s >= NAME_FLOOR`.
  Each pair is linked with `self.link(o, n, Some(s))` and counted in `MatchWork::referenced` with the first round's.

- [ ] **Step 1: Failing tests** in `referenced.rs`, each through the whole matcher as its neighbours are (`with_state`, then `referenced`):
  - `a_moved_and_rewritten_function_is_linked_by_its_name`: old `a.py` holds `def check_tags(configs, **kwargs)`, new `b.py` holds `class Engine:` with `def _check_tags(self)`, bodies written so that the pair is unlinked by every earlier pass and `pair_score` is at least 0.25 and under 0.55 (assert both bounds, so the test says what it tests); after `referenced`, the old is linked to the new with a guess equal to that score.
  - `a_pair_under_the_floor_is_not_linked`: the same names, bodies with nothing in common.
  - `two_created_definitions_of_the_name_link_nothing`: `check_tags` deleted; `_check_tags` created in two classes.
  - `a_function_is_not_linked_to_a_class_of_its_name`.
  - `a_class_is_not_linked_by_its_name`: class `Reader` deleted in `a.py` and created in `b.py`, rewritten so that no earlier pass links it, with a method `read` in both: neither the class nor `read` is linked by the class; and `read`, being alone of its name on each side and alike enough, is linked as its own pair.
  - `a_pair_the_votes_linked_is_left_alone`: a case of the existing vote tests in which the voted new name differs from the old one, plus a created definition bearing the old name: the vote's link stands and the old definition is in no second link.
  - `a_pair_too_small_to_score_is_not_linked`.
  - `the_round_runs_when_nothing_voted`: no user of the name anywhere.
  - `a_language_with_no_prefixes_links_equal_names_only`: Haskell sources, `f` to `f` linked, `f` to `_f` not.
  - In `tests/lineage.rs`, `a_lineage_carries_on_through_a_link_by_name`: a two-commit repository whose second commit does what the first test above does; the lineage of the new method holds the old function's `created` event at the first commit, and at the second an event with the old path and name as `from` and a guess equal to the pair's score (9.5).
  - In `params.rs`: the fingerprint test's list gains `"NAME_FLOOR"` after `"WITNESS_SPREAD"`, and its last assertion becomes `ends_with("NAME_FLOOR=0x3fd0000000000000\nMAX_FILE_BYTES=1048576\nEVENTS_VERSION=6\n")`.
- [ ] **Step 2:** Run; they fail.
- [ ] **Step 3:** Implement the round and the constants.
- [ ] **Step 4:** The whole suite. A history test whose expected events move is updated only when the moved events are a `created` and a `deleted` of one bare name in one commit, now linked; each is listed in the report with the commit and the score. Any other move stops the task.
- [ ] **Step 5:** `docs/json.md`: where `guess` is described, add that a guess may also come from the name: a definition deleted and one created in the same commit under the same name, alike by at least a quarter, with the score as the guess.
- [ ] **Step 6: Commit** `history: a deleted and a created definition of one name are linked as a guess`.

---

## After the tasks

Done by the controller, not by a builder:

1. The whole-branch review, on the most capable model.
2. The code is frozen and tagged `frozen-two-engine-limits` (local; not pushed). Then, once:
   - step 6 of section 10: the Django and httpx histories indexed again with both parts; every event of the baseline store of Checkpoint A is in the new one, except the `created` and `deleted` events of the pairs linked and what follows from a lineage carrying on; the pairs linked are those of the measurement at or above the floor, and no other;
   - step 7: `changed 5.1a1 5.1 tests/model_fields` lists `PersonNoReadImage`, and `origin` of Q14's method gives the key's address and commit;
   - step 8: `spikes/2026-12-question-lists/real.py measure` on stores made again; bars 1 and 2 on the public keys; each answer that differs from 5 December listed with its cause. This runs the real indexer, from the copy `setup` installed;
   - the ignored corpus tests again, expected files updated with causes.
3. `docs/plans/2026-12-08-two-engine-limits-outcome.md`, an entry in `docs/decisions.md`, the main design's 5.1 and the reference-evidence design each given a line that points here, and the design amended by the rulings below that stood.

The model arms are not run again unless the owner asks.

## Rulings made in this plan

Each is the planner's, where the design leaves the matter to the builder or is silent; the owner sees them with the plan.

1. **Constants are captured by a general pattern and a new key, `top_level_only`,** not by patterns spelled out for each depth of nesting. Cost if wrong: every assignment in every function is looked at and discarded; Task 2 times it and stops at 1.5 times.
2. **The key of 9.4 is `name_prefixes`, and a name is never stripped to nothing.** `_` and `__` are compared whole. Cost if wrong: none known.
3. **Links by name are counted with the last pass's other links.** A counter of their own would need `mod.rs`, which stays frozen. Cost if wrong: `index` cannot say how many links the name made; the measurement can.
4. **Builders update the pins of the ordinary suite; the controller updates the expected files of the ignored corpus tests,** at Checkpoint A and after the tasks. Cost if wrong: a corpus pin moves unseen between a task and the checkpoint.
5. **Uniqueness (rule 4) is counted among all unlinked definitions of a side, of any kind.** A deleted function `check` and a deleted class `check` block each other. Cost if wrong: a few pairs the design's words might have linked are not.
6. **`NAME_FLOOR` has no tuning variable.** The design fixes it before the measurement. Cost if wrong: a later tuning needs a code change.
7. **The measurement before part 2 is Checkpoint A, and part 2 does not start if it stops.** Part 1 can then be finished, measured and merged alone. Cost if wrong: none; it is the design's own order.
8. **A definition in a file with no language takes no part in the name round.** Cost if wrong: none known; such a file has no definitions today.
