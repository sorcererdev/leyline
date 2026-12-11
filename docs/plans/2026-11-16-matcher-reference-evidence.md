# Matcher: Links From What the Users of a Name Did — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a last matcher pass that links a renamed-and-rewritten definition, as a marked guess, when the definitions that used its old name use its new one; and measure the result on facts and links that nobody who worked on the matcher has seen.

**Architecture:** The pass is one new module of `sorcerer-leyline-history`'s matcher, run after every existing pass on what they left unmatched. The measurement is three pieces: the acceptance harness in `leyline-cli/tests/corpus.rs` learns four verdicts and a second fact file; fresh facts are written blind before the matcher changes and registered by hash; an ignored test lists the links one engine makes and another does not, for labelling. Tuning runs through a `tuning` cargo feature so the shipped binary never reads the environment.

**Tech Stack:** Rust (workspace as it is: tree-sitter, gix, rusqlite, rayon, clap). No new dependency.

**Spec:** `docs/design/2026-11-16-matcher-reference-evidence.md` (called "the design" below; "the main design" is `docs/design/2026-11-14-engine-m1-lineage-and-diff.md`).

## Global Constraints

- The pass runs **last**: after `similar()` and `follow()`. It takes only definitions no earlier pass linked. No link, score or event the engine makes today may change within a commit.
- Every link the pass makes is a guess (`guess: Some(score)`); it supplies no rename; its links are never witnesses.
- `REFERENCED_FLOOR` starts at `0.2`; `WITNESS_SPREAD` starts at `16` and is never above 16; a whole vote is `720720`; `EVENTS_VERSION` becomes `5`. `SIMILARITY_THRESHOLD`, `MIN_SIZE`, `SKELETON_FLOOR`, `MODULE_OVERLAP`, `SIMILAR_CANDIDATES` do not change.
- Nothing in the pass knows a language: `scripts/check-language-neutral.sh` stays clean.
- Before every commit: `scripts/check-language-neutral.sh`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` all pass.
- **Held-out secrecy.** A commit is in the held-out half when the first hex digit of its hash is `8` to `f`, in the tuning half when `0` to `7`. Until Task 9: nobody reads `target/heldout/`, and nobody runs the engine's `lineage` or `diff` on a held-out commit to look at the answer, except through the two harness tests that print only counts. Implementers of Tasks 3 to 7 are told this in their brief. Merge commits are in neither half for labelling.
- Corpora under `target/corpora/` are read-only; every store used against them lives under `target/`.
- No personal names in any tracked file. Plain language in docs.
- Work happens on branch `matcher-reference-evidence`; it is merged into `main` locally and `main` is pushed at the end (the project's standing rule; no pull request).
- Commits by the controller end with `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`; subagents use the trailer their own session gives.

## Review Focus

Inputs the design implies and no golden path covers. Each has a named test in the task that owns the code.

1. **A witness that is itself a guess.** A caller linked by similarity that swapped the names must give no vote. (Task 4, `a_guessed_link_is_no_witness`.)
2. **The only witness is a file's own text.** An import or export list that swapped the names, with no other user in the commit, is a witness like any other. (Task 4, `a_file_shell_is_a_witness`.)
3. **A name that is not an identifier.** A renamed Haskell operator, or a definition whose bare name never occurs in any identifier list, gets no vote and nothing panics. (Task 4, `an_operator_name_gets_no_vote`.)
4. **Two unmatched definitions of one bare name in one container.** The same-place lookup takes the first free one in source order, and the second is not then linked "elsewhere". (Task 5, `two_of_one_name_in_one_place_take_source_order`.)
5. **Pairs given by the caller at a merge.** An end a given pair already holds is not taken, and a given guessed pair is no witness. (Task 5, `given_pairs_are_respected_and_guessed_ones_are_no_witness`.)

---

## File Structure

| File | Responsibility |
|---|---|
| `crates/leyline-history/src/matching/referenced.rs` (new) | The pass: names, witnesses, votes, candidates, linking |
| `crates/leyline-history/src/matching/similar.rs` | Gains `pair_score`: pass 3's score for one pair |
| `crates/leyline-history/src/matching/mod.rs` | Calls the pass; `MatchWork.referenced`; the no-change debug check |
| `crates/leyline-history/src/params.rs` | Two constants, their accessors, the `tuning` feature, version 5 |
| `crates/leyline-history/tests/matching.rs` | The pass's behaviour, one commit at a time |
| `crates/leyline-history/tests/generated_histories.rs` | A generated edit that exercises the pass |
| `crates/leyline-cli/tests/corpus.rs` | Four verdicts, the held-out fact file, `fresh_facts_are_well_formed`, `list_new_links` |
| `crates/leyline-cli/tests/history.rs` | One scripted history through the binary, golden output |
| `crates/leyline-cli/tests/corpus-expected/` | Existing facts (all `tune`), `heldout.sha256`, and after Task 9 the two held-out fact files |
| `docs/measurements/2026-11-16-reference-evidence/` (new) | Tuning labels, held-out link labels, the tables behind the constants |
| `docs/plans/2026-11-16-matcher-reference-evidence-outcome.md` (Task 9) | What was measured |

---

### Task 1: The harness learns four verdicts and a second fact file

**Files:**
- Modify: `crates/leyline-cli/tests/corpus.rs`
- Modify: `crates/leyline-cli/tests/corpus-expected/httpx-lineage-facts.toml`, `olifant-lineage-facts.toml` (every `set` becomes `"tune"`; the header's last line becomes `# All of these are tuning facts since 16 November 2026: the held-out half has been read.`)

**Interfaces:**
- Produces:
  - `enum Outcome { Correct, Missed, WrongGuess, WrongUnmarked }` and `struct Verdict { outcome: Outcome, detail: String }`, replacing the two booleans.
  - `Fact` gains `edited: String` (`""`, `"yes"` or `"no"`), read from an optional key `edited`.
  - `read_facts(corpus)` returns the facts of `<corpus>-lineage-facts.toml` followed by those of `<corpus>-lineage-facts-heldout.toml` when that file exists in `tests/corpus-expected/` or, if `LEYLINE_HELDOUT_DIR` is set, in that directory instead. Every fact of the second file must have `set = "held-out"`, and no fact of the first may.
  - Env `LEYLINE_FACTS_REPORT=1`: `labelled_facts_hold` prints every line and asserts nothing about pins or counts (for judging another engine against the same facts).
  - Ignored test `fresh_facts_are_well_formed`.

The verdict rules (design 9.4), with `brought` as today:

| Fact | Correct | Missed | Wrong |
|---|---|---|---|
| `continues` | `from`'s lineage at the first parent is `to`'s at the commit | `to` was created by a brought commit, and `from`'s lineage is on no definition of the commit | anything else: `to` continues something other than `from`, or `from`'s lineage is on another definition |
| `created` | `to` was created by a brought commit | never | `to` continues something |
| `deleted` | as `deleted_verdict` today | never | as today |

A wrong answer is `WrongUnmarked` exactly where today's code sets `unmarked_wrong_link`, and for a `continues` fact also when `from`'s lineage is on another definition and `unmarked(events of that lineage, brought)`; otherwise `WrongGuess`. A fact whose address does not exist is a panic naming the fact, not a verdict: `fresh_facts_are_well_formed` is where that is caught.

- [ ] **Step 1: Write the failing unit tests** (no corpus needed; build `Ev` lists by hand as `a_deleted_fact_whose_definition_was_linked_on_is_judged` does). Extract the `continues` decision into `fn continues_verdict(same: bool, to_events: Option<&[Ev]>, from_events: &[Ev], from_holder: Option<&str>, to: &str, brought: &BTreeSet<String>) -> Verdict` so it can be tested:

```rust
#[test]
fn a_continues_fact_the_engine_split_is_missed() {
    // `to` created by c1, `from`'s lineage deleted by c1 and on no definition.
    let v = continues_verdict(false, Some(&[ev("c1", "created", "a.py:new", None, None)]),
        &[ev("c1", "deleted", "a.py:old", None, None)], None, "a.py:new", &brought(&["c1"]));
    assert_eq!(v.outcome, Outcome::Missed);
}

#[test]
fn a_continues_fact_linked_elsewhere_by_a_guess_is_a_wrong_guess() {
    let to = [ev("c1", "renamed", "a.py:new", Some("a.py:other"), Some(0.6))];
    let v = continues_verdict(false, Some(&to), &[ev("c1", "deleted", "a.py:old", None, None)],
        None, "a.py:new", &brought(&["c1"]));
    assert_eq!(v.outcome, Outcome::WrongGuess);
}

#[test]
fn the_same_with_no_guess_mark_is_wrong_unmarked() {
    let to = [ev("c1", "renamed", "a.py:new", Some("a.py:other"), None)];
    let v = continues_verdict(false, Some(&to), &[ev("c1", "deleted", "a.py:old", None, None)],
        None, "a.py:new", &brought(&["c1"]));
    assert_eq!(v.outcome, Outcome::WrongUnmarked);
}

#[test]
fn from_carried_to_another_definition_is_wrong_not_missed() {
    // `to` is created, but `from`'s lineage lives on at a third address, by a guess.
    let from = [ev("c1", "renamed", "a.py:third", Some("a.py:old"), Some(0.7))];
    let v = continues_verdict(false, Some(&[ev("c1", "created", "a.py:new", None, None)]),
        &from, Some("a.py:third"), "a.py:new", &brought(&["c1"]));
    assert_eq!(v.outcome, Outcome::WrongGuess);
}
```

Add one test that `read_facts` refuses a `tune` fact in the held-out file and a `held-out` fact in the first file (point `LEYLINE_HELDOUT_DIR` at a temp directory; factor the reader as `read_facts_from(first: &Path, heldout: Option<&Path>)` so the test passes paths and touches no environment).

- [ ] **Step 2: Run them, see them fail to compile.** `cargo test -p sorcerer-leyline --test corpus continues_verdict` — FAIL (no `Outcome`).
- [ ] **Step 3: Implement.** `Outcome`, `Verdict`, `continues_verdict`, `read_facts_from`, the `edited` key, the report mode. `labelled_facts_hold` prints per corpus and set one line `correct C, missed M, wrong guess G, wrong unmarked U of N`, and for the held-out set the same per kind (`continues edited`, `continues not edited`, `created`, `deleted`). It asserts `U == 0` always; pins and counts unless in report mode. `FACT_COUNTS` becomes `[("httpx", 30, 0), ("olifant", 32, 0)]` meaning (tune, held-out); a held-out count of 0 means "no held-out file expected". The five `PINNED_FAILURES` all get set `"tune"`.
- [ ] **Step 4: Write `fresh_facts_are_well_formed`** (ignored; needs the corpora). For every held-out fact: the commit has exactly one parent; its first hex digit is `8` to `f`; `to` is listed by `defs --at <commit>` and `from` by `defs --at <commit>^`; no existing tune fact has the same commit and the same `from` or `to`; a `continues` fact has `edited` of `yes` or `no`, any other has none; no commit carries more than two facts. It prints, per corpus, only counts: facts by kind and by `edited`, and each failure as `fact N: <which rule>` with no address. It fails if any rule is broken; it does not fail on a quota shortfall, it prints it against `24 continues (12 edited, 12 not), 8 created, 8 deleted`.
- [ ] **Step 5: Run everything.** `cargo test -p sorcerer-leyline --test corpus` PASS; `cargo test --release -p sorcerer-leyline --test corpus -- --ignored labelled_facts_hold --nocapture` PASS, printing `httpx tune: correct 27, missed 3, wrong guess 0, wrong unmarked 0 of 30` and `olifant tune: correct 30, missed 2, wrong guess 0, wrong unmarked 0 of 32` (the five pinned facts are all misses); `fresh_facts_are_well_formed` PASS printing zero facts.
- [ ] **Step 6: Commit.** `test: four verdicts for a labelled fact, and a second file for facts held out`

---

### Task 2: Fresh facts, written blind (controller-run; no product code)

**Files:**
- Create (untracked): `target/heldout/httpx-lineage-facts-heldout.toml`, `target/heldout/olifant-lineage-facts-heldout.toml`
- Create: `crates/leyline-cli/tests/corpus-expected/heldout.sha256`
- Delete: `target/tmp/recon/` (the design's scan and its lists)

**Interfaces:**
- Consumes: Task 1's fact format (`edited` key) and `fresh_facts_are_well_formed`.
- Produces: the two files, and their registered hashes. The tag `base-harness` on the commit this task ends with: the harness of Task 1 with today's matcher.

The controller does not read the fact files. It learns about them only from `fresh_facts_are_well_formed` and from the checkers' counts.

- [ ] **Step 1:** `rm -rf target/tmp/recon`.
- [ ] **Step 2: Dispatch one writer per corpus**, in parallel, each a fresh agent on the most capable model, with this brief and nothing about the matcher:

  > Write labelled lineage facts for the git repository at `<corpus path>` into `<output path>`, in the format of `<existing fact file>` (read its header: it defines `continues`, `created`, `deleted`, and how addresses are listed). Every fact has `set = "held-out"`; a `continues` fact also has `edited = "yes"` when the definition's own text was changed in the commit that renamed or moved it, else `edited = "no"`.
  >
  > Quota: 24 `continues` (12 edited, 12 not), 8 `created`, 8 `deleted`. A `continues` fact is one where the definition's address changed: it was renamed, or moved, or both. Pick `created` and `deleted` facts only where the same commit also removed or added another definition of the same kind in the same file or a file it moved to or from.
  >
  > Rules. Use only commits with exactly one parent whose hash starts with `8`, `9`, `a`, `b`, `c`, `d`, `e` or `f`. Go through them in ascending order of hash (`git rev-list --no-merges HEAD | sort`), examining each in turn; do not pick commits by their message or reputation. At most two facts from one commit. Do not use any definition that appears as `from` or `to` in the existing fact file. Take every address from `<leyline binary> -C <corpus> --store <a store path under target/> defs --at <rev>`, never from the source by eye. `from` is at the commit's parent.
  >
  > In each `note`, cite what in the diff proves the fact. If a fact is a judgement (a replacement that could be read either way), do not include it; move on.
  >
  > You may run `git` (read-only) and `leyline defs`. You must not run `leyline lineage`, `leyline diff` or `leyline index`, read any file under `crates/` other than the existing fact file, or read anything under `target/tmp` or `docs/`. If a quota cannot be filled, stop when the commits run out and say how many of each kind you have. Report only counts and the path, not the facts.

- [ ] **Step 3: Dispatch one checker per corpus**, fresh, with: the fact file, the corpus, the same permitted and forbidden commands, and "For each fact, decide from `git show` alone whether it is right, wrong, or cannot be decided. Write `<path>.check.tsv` with one line per fact: its number, `agree`, `disagree` or `unclear`, and one sentence. Report only the three counts."
- [ ] **Step 4:** If a checker reports any `disagree` or `unclear`, send the writer the fact numbers (not the reasons' content beyond the numbers) to drop and replace by continuing its walk; then re-check the replacements. Repeat until the checker agrees with every fact. At most three rounds; after that, drop what is still disputed and record the shortfall.
- [ ] **Step 5: Validate.** `LEYLINE_HELDOUT_DIR=$PWD/target/heldout cargo test --release -p sorcerer-leyline --test corpus -- --ignored fresh_facts_are_well_formed --nocapture`. Expected: PASS, counts printed. A rule failure goes back to the writer by fact number.
- [ ] **Step 6: Register.** `(cd target/heldout && shasum -a 256 httpx-lineage-facts-heldout.toml olifant-lineage-facts-heldout.toml) > crates/leyline-cli/tests/corpus-expected/heldout.sha256`. Commit it with the counts and any shortfall in the message: `test: register the hashes of the fresh held-out facts`. Tag: `git tag base-harness`. Copy today's binary: `cargo build --release && cp target/release/leyline target/leyline-base`.

---

### Task 3: Pass 3's score for one pair

**Files:**
- Modify: `crates/leyline-history/src/matching/similar.rs`

**Interfaces:**
- Produces: `impl State { pub(super) fn pair_score(&mut self, o: At, n: At) -> Result<Option<f64>, MatchError> }`.
  - `None` (**unscored**) exactly where pass 3 refuses to score: for definitions without members, either end `tiny(.., false)`; for containers, either end `tiny(.., true)`, or only one of the two has members, or the shared members' sizes sum below `MIN_SIZE`.
  - `Some(score)` otherwise: `similarity` of the shingles lifted to `SKELETON_FLOOR` when the skeletons are equal, for definitions; `overlap(..).0` for two containers with members, built from the same `Member` lists `score_containers` builds, under `self.book.current()`.
  - It does not check kinds, thresholds or whether the ends are free.

This is a refactor: `score_containers` and `score_definitions` keep their results. Pull the `Member` construction out of `score_containers` into `fn members(&mut self, old: bool, at: At, base: &Renames) -> Result<Vec<Member>, MatchError>` and use it from both.

- [ ] **Step 1: Write the failing tests** in `similar.rs`'s test module (build a `State` from two small sets of sources the way `passes.rs`'s tests build a `Side`):

```rust
#[test]
fn pair_score_is_what_the_pass_links_at() {
    // Two functions renamed and edited so that pass 3 links them: after `similar()`,
    // the link's guess equals `pair_score` asked on a fresh state before it.
}
#[test]
fn pair_score_of_equal_skeletons_is_at_least_the_floor() { /* >= SKELETON_FLOOR */ }
#[test]
fn a_tiny_end_is_unscored() { /* `x = 1` against a long function: None */ }
#[test]
fn a_container_against_a_definition_without_members_is_unscored() { /* None */ }
#[test]
fn containers_score_by_shared_members() { /* 2 of 3 methods kept by tree: Some(2.0 / 3.0) */ }
```

- [ ] **Step 2:** `cargo test -p sorcerer-leyline-history --lib pair_score` — FAIL (no `pair_score`).
- [ ] **Step 3: Implement** as above.
- [ ] **Step 4:** `cargo test -p sorcerer-leyline-history` PASS, every existing test untouched.
- [ ] **Step 5: Commit.** `refactor(history): pass 3's score can be asked for one pair`

---

### Task 4: Names, witnesses and votes

**Files:**
- Create: `crates/leyline-history/src/matching/referenced.rs`
- Modify: `crates/leyline-history/src/matching/mod.rs` (`mod referenced;`)
- Modify: `crates/leyline-history/src/params.rs`, `crates/leyline-history/Cargo.toml`, `crates/leyline-cli/Cargo.toml`

**Interfaces:**
- Produces, in `params.rs`:
  - `pub const REFERENCED_FLOOR: f64 = 0.2;` `pub const WITNESS_SPREAD: u64 = 16;` with `const _: () = assert!(WITNESS_SPREAD <= 16);`
  - `pub fn referenced_floor() -> f64` and `pub fn witness_spread() -> u64`: the constants, except under cargo feature `tuning`, where `LEYLINE_TUNE_REFERENCED_FLOOR` and `LEYLINE_TUNE_WITNESS_SPREAD`, read once, replace them (a spread above 16 or unparsable value panics at first use). `fingerprint()` writes `REFERENCED_FLOOR` and `WITNESS_SPREAD` from the accessors, after `SIMILAR_CANDIDATES`. `sorcerer-leyline` gets `tuning = ["leyline-history/tuning"]`. `EVENTS_VERSION` is **not** raised in this task.
- Produces, in `referenced.rs`:

```rust
/// One whole vote: the least common multiple of 1..=16.
pub(super) const VOTE: u64 = 720_720;

pub(super) struct Evidence {
    /// Votes per (old bare name, new bare name).
    pub votes: BTreeMap<(String, String), u64>,
    /// The definitions unmatched when the pass starts, modules left out, whose bare
    /// name is gone (old side) or new (new side), by that name, in order.
    pub old_by_name: BTreeMap<String, Vec<At>>,
    pub new_by_name: BTreeMap<String, Vec<At>>,
}

impl State<'_, '_> {
    pub(super) fn evidence(&mut self) -> Result<Evidence, MatchError>;
}
```

Rules (design 8.1, 8.2): a bare name is *gone* when no definition of the new side (linked or not, modules excepted) has it, *new* when none of the old side has. A witness is every pair `(o, n)` with `new_link(n) == Some(Link { other: o, guess: None })`. For a witness, `D` = gone names in `old.identifiers(o)` and not in `new.identifiers(n)`; `G` = new names in `new.identifiers(n)` and not in `old.identifiers(o)`. When both are non-empty and `|D| * |G| <= witness_spread()`, add `VOTE / (|D| * |G|)` to each pair of `D x G`. Empty bare names take no part.

- [ ] **Step 1: Write the failing tests** in `referenced.rs` (a helper `evidence_of(old: &[(&str, &str)], new: &[(&str, &str)]) -> Evidence` that builds the state and runs every pass up to and including `follow()`):

```rust
#[test]
fn one_user_swapping_one_name_gives_a_whole_vote() {
    // old: def fetch_rows(..): <long body A>;  def report(c): return len(fetch_rows(c, "t"))
    // new: def load_table(..): <long, different body B>;  def report(c): return len(load_table(c, "t"))
    let e = evidence_of(OLD, NEW);
    assert_eq!(e.votes.get(&("fetch_rows".into(), "load_table".into())), Some(&VOTE));
    assert_eq!(e.votes.len(), 1);
}
#[test]
fn a_user_that_dropped_two_and_gained_one_gives_half_to_each() { /* VOTE / 2 twice */ }
#[test]
fn votes_from_several_users_add_up() { /* three callers: 3 * VOTE */ }
#[test]
fn a_user_over_the_spread_gives_nothing() { /* drops 5 gone names, gains 4 new: 20 > 16, no votes */ }
#[test]
fn an_old_name_still_defined_takes_no_part() { /* another class keeps a method of that name */ }
#[test]
fn a_new_name_that_already_existed_takes_no_part() {}
#[test]
fn a_class_is_no_witness_to_its_own_method() { /* method renamed and rewritten, no caller: no votes */ }
#[test]
fn a_guessed_link_is_no_witness() { /* the only caller is itself renamed and edited, linked by pass 3 */ }
#[test]
fn a_file_shell_is_a_witness() { /* b.py: `from a import fetch_rows` -> `from a import load_table`, nothing else */ }
#[test]
fn an_operator_name_gets_no_vote() { /* Haskell: (<+>) rewritten as (<++>), a caller updated; no panic, no votes unless the language's identifiers carry it */ }
```

For `an_operator_name_gets_no_vote`, assert what the engine does and say which in the test's comment: if operators appear in `identifiers`, the vote exists and the test is renamed `an_operator_name_votes_like_any_other`. Either is acceptable; a panic or a vote for an empty name is not.

- [ ] **Step 2:** `cargo test -p sorcerer-leyline-history --lib referenced` — FAIL.
- [ ] **Step 3: Implement** `evidence`, the constants, the accessors, the feature. Update `the_fingerprint_names_every_constant_in_order` for the two new lines (`REFERENCED_FLOOR=0x3fc999999999999a`, `WITNESS_SPREAD=16`).
- [ ] **Step 4:** `cargo test -p sorcerer-leyline-history` PASS; `cargo clippy --all-targets --features tuning -p sorcerer-leyline -- -D warnings` clean as well as the plain run.
- [ ] **Step 5: Commit.** `feat(history): what the users of a name did, as votes for a rename`

Note for the reviewer: stores rebuild after this commit because the fingerprint grew, though no lineage changes yet. That is intended.

---

### Task 5: The pass

**Files:**
- Modify: `crates/leyline-history/src/matching/referenced.rs`, `mod.rs`, `crates/leyline-history/src/params.rs`
- Test: `crates/leyline-history/tests/matching.rs`
- Modify: `docs/json.md`, `docs/store.md`, main design sections 6.3 and 10.2

**Interfaces:**
- Consumes: `Evidence`, `VOTE`, `pair_score`, `referenced_floor()`.
- Produces: `impl State { pub(super) fn referenced(&mut self) -> Result<(), MatchError> }`, called in `match_with` between `follow()` and `finish()`; `MatchWork.referenced: u64`, the links the pass made (members carried by a container link not counted); `EVENTS_VERSION = 5` with the comment line `5: a last pass links what every other left, by what the users of a name did.`

The algorithm (design 8.3, 8.4):

1. `let e = self.evidence()?;` Nothing below changes `e`.
2. For each depth of the old side, ascending, among the names with votes:
   - **Same place:** for each still-free `O` in `e.old_by_name[o]` at this depth and each `n` with `votes[(o, n)] > 0`: let `C` be the new end of the link of `O`'s container. The candidate is `(O, N)` for the first still-free `N` among `C`'s children, in source order, with bare name `n`, in `e.new_by_name[n]`, and `same_kind(O, N)`.
   - **Elsewhere:** when `e.old_by_name[o].len() == 1 && e.new_by_name[n].len() == 1`, both free, `same_kind`, the old one at this depth, and they are not a same-place candidate.
   - Score each with `pair_score`. Eligible: `Some(s)` with `s >= referenced_floor()`; or `None`, same place, and `votes >= VOTE`. An unscored candidate's score is `0.0`.
   - Sort eligible candidates by: same place first; votes descending; score descending (`total_cmp`); `order_key` ascending. Link each whose ends are both still free with `self.link(o, n, Some(score))`.
3. Count the links in `MatchWork.referenced`.

In `match_with`, under `cfg(debug_assertions)`: copy `links_old`, `links_new` and `book.current()` before `referenced()`; after it, assert every link that was `Some` is unchanged and the renames are equal.

- [ ] **Step 1: Write the failing tests** in `tests/matching.rs`, in its style (`run(old, new)`, then `r.guess(..)`, `r.created(..)`, `r.is_deleted(..)`, `r.events(..)`). Bodies must be at least `MIN_SIZE` items unless the test is about tiny definitions; where a score must fall in a range, adjust the bodies until it does and keep the range assertion.

```rust
#[test]
fn renamed_and_rewritten_with_its_user_updated_is_a_guess() {
    let r = run(&[("a.py", FETCH_ROWS_AND_REPORT)], &[("a.py", LOAD_TABLE_AND_REPORT)]);
    let g = r.guess("a.py:load_table", "a.py:fetch_rows");
    assert!((0.2..0.55).contains(&g), "{g}");
    assert_eq!(r.events("a.py:load_table"), [Renamed, BodyChanged]);
    // The guess explains nothing: the caller is not `references_updated`.
    assert_ne!(r.events("a.py:report"), [ReferencesUpdated]);
}
#[test]
fn the_same_pair_without_a_user_is_not_linked() { /* drop `report`: created and deleted */ }
#[test]
fn under_the_floor_it_is_not_linked_whatever_the_votes() { /* body replaced outright, three callers: created, deleted */ }
#[test]
fn a_split_vote_is_decided_by_score() { /* the a7092af shape: caller drops two, gains one; the likelier old one is linked, the other deleted */ }
#[test]
fn four_classes_renaming_one_method_pair_by_place() { /* each X.create_semaphore continues X.get_semaphore */ }
#[test]
fn a_tiny_class_renamed_with_its_users_is_a_guess_of_zero() {
    // class RedirectBodyUnavailable(RedirectError): """...""" -> class RequestBodyUnavailable(StreamError): """..."""
    // with `__all__` and one raiser updated.
    assert_eq!(r.guess("a.py:RequestBodyUnavailable", "a.py:RedirectBodyUnavailable"), 0.0);
}
#[test]
fn a_tiny_definition_is_not_linked_elsewhere() { /* the same, the class also moved to b.py with a.py's file not linked to b.py: created, deleted */ }
#[test]
fn a_tiny_definition_needs_a_whole_vote() { /* its only user dropped two names: half a vote, not linked */ }
#[test]
fn moved_renamed_and_rewritten_links_when_each_name_has_one_definition() { /* elsewhere; events [Moved, Renamed, BodyChanged] */ }
#[test]
fn a_class_linked_here_makes_its_methods_same_place() { /* class and one method both renamed and rewritten, users updated: both guesses */ }
#[test]
fn two_of_one_name_in_one_place_take_source_order() { /* Review Focus 4 */ }
#[test]
fn given_pairs_are_respected_and_guessed_ones_are_no_witness() { /* Review Focus 5, through `match_with` */ }
#[test]
fn a_function_is_never_linked_to_a_class() { /* kinds differ: created, deleted */ }
#[test]
fn the_last_pass_takes_nothing_another_pass_linked() {
    // A pair pass 3 links at 0.6 also has votes pointing its new end at another old
    // definition: the pass 3 link stands, with its score.
}
#[test]
fn thousands_renamed_at_once_stay_linear() { /* `grows_linearly` over 500, 1000, 2000 same-named methods, one per class, each renamed and rewritten with one caller each; of: |w| w.walks + w.scored + w.probes */ }
```

- [ ] **Step 2:** `cargo test -p sorcerer-leyline-history --test matching` — the new tests FAIL (created/deleted where a guess is expected).
- [ ] **Step 3: Implement** `referenced`, wire it in, add the debug check, raise `EVENTS_VERSION`, update the fingerprint test's last line (`EVENTS_VERSION=5`).
- [ ] **Step 4: Run the whole suite.** `cargo test`. Some existing tests will now see a guess where they asserted created and deleted. For each: if the new answer is what the design says, change the assertion and say why in the commit message, naming the test; if not, the pass is wrong. Golden files under `crates/leyline-cli/tests` change only by the same rule.
- [ ] **Step 5: Docs.** `docs/json.md`: `guess` is "the score (0 to 1) when a guess linked the definition to its earlier self"; add one paragraph: a guess can rest on a low score, even 0 for a very small definition, when the definitions that used the old name use the new one. `docs/store.md`: version 5 in its list. Main design 6.3: add pass 4 in ten lines or fewer, pointing to the design; 10.2: version 5.
- [ ] **Step 6: Commit.** `feat(history): a last pass links by what the users of a name did`

---

### Task 6: The pass through the whole engine

**Files:**
- Modify: `crates/leyline-history/tests/generated_histories.rs`
- Modify: `crates/leyline-cli/tests/history.rs`

**Interfaces:**
- Consumes: the pass. Fact used: a stored guess under `0.5` can only come from this pass (pass 3 links at 0.55 or more, containers at 0.5 or more).
- Produces: `Shape.low_guesses: u64`, the stored links with a guess under 0.5, printed with the other counts.

- [ ] **Step 1: Write the failing check.** In `generated_histories_keep_the_four_invariants`, after the run: `assert!(shape.low_guesses > 0, "no generated commit exercised the last pass")`. Run: FAIL (the generator makes no such commit, or `low_guesses` does not exist).
- [ ] **Step 2: Add a generated edit:** rename one function, replace about half its body's statements, and rename its uses in every other definition, all in one commit. Give it a share of commits like the other edits. Count `low_guesses` from the store.
- [ ] **Step 3:** `cargo test -p sorcerer-leyline-history --test generated_histories` PASS: the four invariants, the merge-order property and the indexing-order and thread-count checks all hold with the new edit; `low_guesses > 0`.
- [ ] **Step 4: A scripted history with golden output** in `history.rs`, `a_rename_its_users_followed_is_a_guess_in_lineage_and_diff`: commit 1 has a function and two callers; commit 2 renames and rewrites it and updates the callers. Assert `lineage --json` of the new address shows `renamed` and `body_changed` at commit 2 with the same non-null `guess`, and `diff --json` lists the pair under `moved` with that `guess` and both callers under `changed` (not `references_updated`).
  A second, `a_guessed_rename_on_a_branch_survives_the_merge`: the same change made on a branch and merged with an unrelated commit on the other side; `lineage --json` at the merge shows the two events once, at the branch's commit, with the guess, and nothing at the merge.
- [ ] **Step 5: The larger sweep, once.** `cargo test --release -p sorcerer-leyline-history --test generated_histories -- --ignored many_generated_histories_keep_the_four_invariants --nocapture`. Expected: PASS; record the printed counts for the outcome document.
- [ ] **Step 6: Commit.** `test: generated and scripted histories exercise the last pass`

---

### Task 7: Listing the links one engine makes and another does not

**Files:**
- Modify: `crates/leyline-cli/tests/corpus.rs`

**Interfaces:**
- Produces: ignored test `list_new_links`. Inputs by environment: `LEYLINE_BASE_BIN` (a `leyline` binary to compare against; required), `LEYLINE_HALF` (`tune` or `held-out`; required), `LEYLINE_LINKS_OUT` (a directory under `target/`; required). For each corpus it indexes the pinned history twice, once per binary, into stores under `target/`, and writes into the directory:
  - `<corpus>-<half>-pairs.tsv`: `commit<TAB>from<TAB>to`, the links the current engine makes and the base does not, in commits of that half with one parent, sorted by commit then `to`. A link is an event that carries a `from` address different from its own address. A link whose container's link is also in the list is carried, and left out.
  - `<corpus>-<half>-scores.tsv`: the same lines with a fourth column, the guess (`certain` when none).
  - `<corpus>-lost.tsv`: links the base makes and the current engine does not, in **any** commit, same three columns. (Design 9.4, item 3.)
  It prints only the three line counts per corpus, how many lines of `scores` say `certain`, and the number of guessed links in each engine's store over the whole history.

- [ ] **Step 1: Write a unit test for the pure part:** `fn new_and_lost(base: &[LinkRow], current: &[LinkRow]) -> (Vec<LinkRow>, Vec<LinkRow>)` and `fn without_carried(rows: Vec<LinkRow>) -> Vec<LinkRow>`, with `struct LinkRow { commit: String, from: String, to: String, guess: Option<f64> }`:

```rust
#[test]
fn a_member_carried_by_its_container_is_not_listed() {
    let rows = vec![row("c1", "a.py:Old", "a.py:New", Some(0.3)), row("c1", "a.py:Old.run", "a.py:New.run", Some(0.3))];
    assert_eq!(without_carried(rows), vec![row("c1", "a.py:Old", "a.py:New", Some(0.3))]);
}
#[test]
fn new_and_lost_are_the_two_differences() { /* by (commit, from, to); a changed guess alone is neither */ }
```

- [ ] **Step 2:** FAIL to compile. **Step 3:** implement, reading events from each store the way `Indexed` already does. **Step 4:** `cargo test -p sorcerer-leyline --test corpus` PASS; then run it for real on the tuning half:
  `LEYLINE_BASE_BIN=$PWD/target/leyline-base LEYLINE_HALF=tune LEYLINE_LINKS_OUT=$PWD/target/tuning/default cargo test --release -p sorcerer-leyline --test corpus -- --ignored list_new_links --nocapture`
  Expected: PASS; `lost` counts are 0 for both corpora; no `certain` line. A non-zero `lost` count is a defect in Task 5 (the design's non-goal) and goes back there.
- [ ] **Step 5: Commit.** `test: list the links one engine makes and another does not`

---

### Task 8: Tuning, on the tuning half only (controller-run)

**Files:**
- Create: `docs/measurements/2026-11-16-reference-evidence/tuning-labels-httpx.tsv`, `tuning-labels-olifant.tsv`, `tuning.md`
- Modify: `crates/leyline-history/src/params.rs` (the two constants, and the fingerprint test), `PINNED_FAILURES` in `corpus.rs`

**Interfaces:**
- Consumes: `list_new_links`, the `tuning` feature, `LEYLINE_FACTS_REPORT`.
- Produces: the frozen constants, in one commit tagged `frozen`.

- [ ] **Step 1: The widest list.** Build with `--features tuning`; run `list_new_links` on the tuning half with `LEYLINE_TUNE_REFERENCED_FLOOR=0 LEYLINE_TUNE_WITNESS_SPREAD=16` into `target/tuning/f0.00-s16/`.
- [ ] **Step 2: Label.** One fresh labeller per corpus, given only the `pairs` file and the corpus: "For each line, decide from `git show <commit>` alone whether `to` is the same definition as `from`, carried over (renamed, moved, edited, or all three): `right`; a different definition (new code that took its place, or unrelated): `wrong`; or `unclear` if a careful reader could go either way. Add two columns: the label and one sentence. Do not run `leyline`." The result is the labels file. The labeller never sees a score.
- [ ] **Step 3: The grid.** For each floor in `0.00, 0.05, 0.10, 0.15, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50` and each spread in `1, 4, 16`: run `list_new_links` (tuning half) and `labelled_facts_hold` with `LEYLINE_FACTS=tune LEYLINE_FACTS_REPORT=1`. Any pair not yet labelled goes to a fresh labeller before the setting is judged, and is appended to the labels file. Record per setting and corpus: links right, wrong, unclear; tune facts not correct.
- [ ] **Step 4: Choose** (design 9.3). Admissible: every tune fact that is correct today is correct; and in each corpus `wrong / (right + wrong) <= 0.05`. Among admissible settings: the most `right` over both corpora; then the higher floor; then the smaller spread. Write `tuning.md`: the whole table, the chosen row, and the count of unclear pairs.
- [ ] **Step 5: If no setting is admissible, stop.** Report the table to the owner; the plan does not continue past this step without their decision.
- [ ] **Step 6: Freeze.** An implementer sets the two constants and the fingerprint test's expected bytes, and removes from `PINNED_FAILURES` the tune facts that now pass (asserting `labelled_facts_hold` green without report mode). A reviewer checks the values against `tuning.md`. Commit `feat(history): the last pass's constants, as tuned` and tag `frozen`. From here the matcher's source does not change.

---

### Task 9: One measurement (controller-run)

**Files:**
- Create: `crates/leyline-cli/tests/corpus-expected/httpx-lineage-facts-heldout.toml`, `olifant-lineage-facts-heldout.toml` (copied from `target/heldout/`)
- Create: `docs/measurements/2026-11-16-reference-evidence/heldout-links-httpx.tsv`, `heldout-links-olifant.tsv`
- Create: `docs/plans/2026-11-16-matcher-reference-evidence-outcome.md`
- Modify: `corpus.rs` (`FACT_COUNTS` held-out counts, `PINNED_FAILURES` for held-out facts not correct), main design section 11, `docs/decisions.md`, `README.md` if it states the bar's result

- [ ] **Step 1: Check the hashes.** `(cd target/heldout && shasum -a 256 -c ../../crates/leyline-cli/tests/corpus-expected/heldout.sha256)` — both `OK`. Keep the output for the outcome document. Copy the two files into `corpus-expected/`.
- [ ] **Step 2: Judge today's engine on them.** `git worktree add target/base-harness base-harness`, copy the two fact files into its `corpus-expected/`, and there run `LEYLINE_FACTS=held-out LEYLINE_FACTS_REPORT=1 cargo test --release -p sorcerer-leyline --test corpus -- --ignored labelled_facts_hold --nocapture`. Keep the summary lines. Remove the worktree.
- [ ] **Step 3: Judge the frozen engine.** The same command at `frozen` plus the fact files. Keep every line.
- [ ] **Step 4: The new links in the held-out half.** `list_new_links` with `LEYLINE_HALF=held-out` against `target/leyline-base`. If a corpus has more than 60 pairs, take the first 60 of the file. A fresh labeller and then a fresh checker per corpus, briefed as in Task 8 Step 2 (the checker sees the pairs, not the labeller's labels). A pair is `right` or `wrong` when both say so, else `unclear`. Save as the `heldout-links` files.
- [ ] **Step 5: The bars**, per corpus:
  1. correct held-out facts / all held-out facts `>= 0.90`;
  2. no held-out or tune fact is `WrongUnmarked`, and no line of the held-out `scores` file says `certain`;
  3. `wrong / (right + wrong) <= 0.10` over the labelled new links; say so if `right + wrong < 10`.
  And `lost.tsv` is empty for both.
- [ ] **Step 6: Pin and document.** An implementer sets the held-out counts in `FACT_COUNTS` and pins the held-out facts that are not correct, so `labelled_facts_hold` passes as measured; reviewer checks the pins against Step 3's output. Run `report_history_timings` and the full suite. Write the outcome document: the three bars met or not, both engines side by side per kind of fact, guesses before and after per corpus, unclear pairs, the tuning table's chosen row, the timings, the sweep counts, any quota shortfall, and each miss with its pattern. Amend main design section 11 (the new MEASURED lines) and `docs/decisions.md` (the owner's decisions of 16 November: more matcher work; the cap; finished work is merged locally and `main` pushed).
- [ ] **Step 7: Final whole-branch review**, its one fix wave if needed (never to the constants or the pass's rules: a defect there is reported, not tuned around), then merge `matcher-reference-evidence` into `main` locally, run `cargo test` on the result, push `main`, delete the branch. The result is reported to the owner whatever it is.
