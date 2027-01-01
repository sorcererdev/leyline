# Meeting the monorepo's rules, part 4, languages from the core, stage A: outcome

31 December 2026. The design is `docs/design/2026-12-31-monorepo-rules-part4-languages.md`,
the plan `docs/plans/2026-12-31-monorepo-rules-part4-languages-stage-a.md`. Built on the
branch `languages` by a builder for each of ten tasks, each reviewed, and one more builder
for a race in the live tests that CI showed on Linux; then a review of the whole branch, one
round of fixes, a review of those, and one test corrected for Windows. CI was read after
the pushes the ledger names. `main` was taken in at the end: the remote's `main` had not
moved from the base, and the local `main` held two document commits, merged in `04d82a0`.
The commit that adds this document changes documents only. Stage A is the grammars; stage
B, the platform functions, gets its own plan.

## What changed

1. **No grammar is compiled into Leyline.** The eight grammar crates are gone from
   `crates/leyline-lang/Cargo.toml` and from `Cargo.lock`. Each of the nine languages
   gets its grammar from the monorepo's core crate, `sorcerer-core`, required at exactly
   0.17.1, as a shared library loaded at run time by the core's own loading.
2. **A language's data and a language ready to parse are two types.** `Language` holds
   what the files in `languages/` say and needs no grammar; `all`, `by_name` and
   `for_path` answer it and fetch nothing. `Ready` (`domain/ready.rs`) is the data with
   its grammar, its compiled tags query, its attach rules and its checked likeness. Every
   function that parses takes a `&Ready`, and outside leyline-lang a `Ready` can only be
   had through the port. Every check of Leyline's files against a grammar moved from the
   first lookup to the moment a language is made ready; a file that fails it still panics
   and names the file.
3. **leyline-lang has a port and an adapter.** The port `Grammars`
   (`ports/grammars.rs`) gives a language's `Ready`, or a `NoGrammar` that says which
   language and why. The adapter `CoreGrammars` (`adapters/core_grammars.rs`) is the only
   file of the workspace's product code that names the core; the testkit's program that
   builds the tests' grammars names it too. It takes each grammar's pin from the core's
   shipped language of the same name, assembled over an empty temporary folder, never the
   repository's own language folder, and makes each language ready once for the value.
4. **The port is threaded through every crate that parses,** from the inside out:
   history, deps, dupes, record, then the command line. Each use case that parses takes
   the port as a type parameter after its other ports. Each asks for its languages
   serially, before its parallel work, and asks only for the languages of the files it
   parses. The store and the city needed no change.
5. **The command line makes one grammars value for the process** (`grammars_in_force`
   in `crates/leyline-cli/src/adapters/env.rs`) and lends it to every use case, to the
   working folder, to both threads of `city --watch` and to `doctor`. Making it cannot
   fail, so a command that parses nothing (`doctor`, `--help`) runs without any grammar.
6. **Where a grammar comes from.** By default, the core's way: the user's cache, shared
   with the monorepo's other tools, then the download from the monorepo's release for the
   core's version, then `git` and a C compiler. Before a fetch, Leyline writes one line
   to stderr, once per language per process, with a write that ignores a closed stderr:
   `leyline: fetching the <language> grammar (first use on this machine)`.
   With `LEYLINE_GRAMMARS` naming a folder, a grammar is loaded only from that folder and
   nothing is fetched or built; a grammar not there fails, naming the folder and the
   language. Empty, the variable is as if unset.
7. **A grammar that cannot be had stops the command,** with nothing on stdout, exit 1,
   and `leyline: the <language> grammar could not be had: <why>` on stderr. Each crate's
   error type carries the `NoGrammar` with its words unchanged: history's `Error`,
   dupes' `GatherError` and record's `RecordError` each gained a variant, deps goes
   through history's, and the command line's `Error` has its own.
8. **Two guards added after the review of the whole branch.** A relative
   `LEYLINE_GRAMMARS` is refused, and a relative value of the cache variables is ignored,
   so a repository being read cannot supply a grammar. When any of git's repository
   variables is set, the core is handed the pin with no address: only the download is
   tried, and a failure says the build from source was not tried and why.
9. **`doctor` says where each language's grammar is,** and fetches nothing. After a
   language's indexer lines, one line indented by two spaces: `grammar: there (<path>)`,
   `grammar: not on this machine (fetched at first use)`, `grammar: not in <folder>`, or
   `grammar: not known (<why>)`. In JSON, a `grammar` object, the last key of each
   language, with `state` (`there`, `absent` or `unknown`), `path` and `why`. It reaches
   the adapter through a new port of the command line, `GrammarStates`.
10. **The parsing library went from `tree-sitter` 0.27 to 0.25,** the core's, locked at
    0.25.10. Three calls had other shapes; no behaviour was rewritten.
11. **The tests' grammars are built from source by a script.**
    `scripts/test-grammars.sh` runs the testkit's new program `leyline-test-grammars`,
    which calls the core's own fetch and build for Leyline's nine languages into
    `target/test-grammars`, in the core's cache layout. `.cargo/config.toml` points
    `LEYLINE_GRAMMARS` at that folder for cargo, a value already set winning. Every test
    gets its grammars from there, and with the folder missing a test fails naming the
    script. The script is the second thing in the project that uses the network.
12. **The pins are held.** Each `languages/<name>/SOURCES` keeps the grammar's revision,
    and a test (`crates/leyline-testkit/tests/grammar_pins.rs`) holds it to the core's
    pin. Json, markdown and toml had no revision written; rust's file named the revision
    the crate was published from, which is not in the grammar's repository, and now names
    the core's pin, the tag `v0.24.2`, with one line saying so.
13. **CI** builds the tests' grammars on each system before the tests, cached on the
    system and the hash of `Cargo.lock`. In `corpus` (Linux) and in each `deps-real` job
    (macOS, Windows), one step, `A grammar's first use, fetched for real`, runs the release
    program with an empty cache and no variable: the line on stderr, the answer, and a
    second run on a new store that prints no such line and the same answer.
14. **The layer check** refuses `sorcerer_core::adapters` in `domain/`, `ports/` and
    `usecases/`. Its test gained seven cases; it has 160.
15. **`scripts/record-answers.sh` refuses to run** unless `LEYLINE_GRAMMARS` names, as an
    absolute path, a folder that is there, so a recording never fetches.
16. **Documents.** `NOTICE` lost the lines of the grammars, which Leyline no longer ships,
    and kept those of the two queries taken from other projects and the nvim-treesitter
    licence file kept with the Python query. Each `SOURCES` says the grammar is loaded
    from the core at its pin. `README.md` says what a first run needs, where the cache is
    on each system, what `LEYLINE_GRAMMARS` does and that the script comes before the
    first `cargo test`. `docs/layers.md`, `docs/decisions.md`, `docs/json.md` and one
    sentence of `docs/store.md` were brought up to date.

In figures, from the base `f176282` to `8eb6aff`, before the merge of `main` and before
this document: 20 commits of the build after three of design and plan, 211 files changed,
8,025 lines added and 1,283 removed, of which 1,725 changed lines are `Cargo.lock`. Under
`crates/*/src`, 94 files; under `crates/*/tests`, 91. The merge `04d82a0` adds two
document files of the local `main` (243 lines).

## What did not change

- **No identity.** The test of pinned hashes passes with every row as it was. No `.snap`
  file and nothing under `crates/leyline-cli/tests/corpus-expected/` changed.
- **No answer of a command that parses,** where the grammar is had. See "How it was
  proven". What a user sees anew is the line before a fetch, the failure when a grammar
  cannot be had, and `doctor`'s grammar lines.
- **Leyline's rule files** stay in `languages/`. Only the grammar comes from the core.
- **The store, the city and the platform crate.** Nothing under `crates/leyline-store`,
  `crates/leyline-city` or `crates/leyline-platform` changed. The cache folder on macOS
  is still `Library/Caches` under the home folder; it moves in stage B.
- **No command or option.** `setup` is not changed. No test file was deleted.

## New public names

- `leyline-lang`:
  - the modules `ports` and `adapters`, with `adapters::testing` hidden from the
    documentation (`grammars_folder`, `grammars`, `ready`);
  - `Ready`, with `language`, `check_query`, `with_likeness` and `queries_compiled`,
    and `Deref` to `Language`;
  - `Grammars` and `NoGrammar`;
  - `CoreGrammars`, with `from_environment`, `in_folder`, `state` and `folder`, and
    `GrammarState { There, NotThere }`.
  - `parse_file`, `analyze`, `analyze_within`, `likeness_text` and `normalized_text` take
    a `&Ready`; `for_test` takes a `&Ready` and gives one. `bare_name` and `module_names`
    still take a `&Language`.
- `leyline-deps`: `check_queries(&Ready)`, at the root. `config_of` no longer checks any
  query. `deps_at`, `places_at` and `edited_tree`, as use cases and at the root, gained
  the port.
- `leyline-history`: `Error::NoGrammar`. `index_tree`, `index_history`,
  `index_folder_step`, `semantic_diff` and `Folder::read` gained the port.
- `leyline-dupes`: `GatherError::NoGrammar`. `definitions` and `definitions_with` gained
  the port; the latter's lookup now answers `&'static Language`.
- `leyline-record`: `RecordError::NoGrammar`, for which `helps_to_try_again` is `true`.
  `LocalRecord::record_change`, `record_change` and `definitions_in` gained the port;
  `definitions_in` now returns a `Result`. `leyline-record` does not re-export
  `Grammars`, `NoGrammar` or `CoreGrammars`, so a caller names them through leyline-lang.

## New packages and their licences

`Cargo.lock` held 239 packages at the base and holds 373 at the head: 143 added and 9
removed, 134 more in all.

- **Removed:** `tree-sitter` 0.27.2 and the eight grammar crates, `tree-sitter-haskell`
  0.24.1, `-javascript` 0.25.0, `-json` 0.24.8, `-md` 0.5.4, `-python` 0.25.0, `-rust`
  0.24.2, `-toml-ng` 0.7.0 and `-typescript` 0.23.2 (which served both tsx and
  typescript).
- **Added:** `tree-sitter` 0.25.10 in task 1, in place of 0.27.2; then in task 2
  `sorcerer-core` 0.17.1 and the 141 packages it brings, among them `reqwest`, `hyper`,
  `rustls`, `ring`, `tokio`, `libloading`, `which`, `chrono`, `sha2`, the `icu_` family,
  the `windows-` family and the `wasm-bindgen` family. Task 8 removed the eight grammar
  crates and added nothing.

The licence of each added package, read from the `license` field of its `Cargo.toml` in
the local registry copy (no package has only `license-file`):

| Licence | Packages |
|---|---|
| MIT OR Apache-2.0 | 46 |
| MIT | 21 |
| Unicode-3.0 | 18 |
| Apache-2.0 OR MIT | 9 |
| Unlicense OR MIT | 3 |
| ISC | 3 |
| Apache-2.0 OR ISC OR MIT | 2 |
| Apache-2.0 | 2 |
| MIT/Apache-2.0 | 1 |
| MIT OR Apache-2.0 OR Zlib | 1 |
| Apache-2.0 OR BSL-1.0 | 1 |
| Apache-2.0 AND ISC | 1 |
| CDLA-Permissive-2.0 | 1 |
| BSD-3-Clause | 1 |
| Not in the local registry, so not read | 33 |

Outside MIT, Apache-2.0, either of the two, Unlicense or MIT, BSD-2-Clause,
BSD-3-Clause, ISC, Zlib and Unicode-3.0:

- `webpki-roots` 1.0.12: CDLA-Permissive-2.0.
- `ring` 0.17.14: Apache-2.0 AND ISC, both terms at once.
- `ryu` 1.0.23: Apache-2.0 OR BSL-1.0.
- `rustls` 0.23.49 and `hyper-rustls` 0.27.11: Apache-2.0 OR ISC OR MIT.
- `lru-slab` 0.1.3: MIT OR Apache-2.0 OR Zlib.
- `serde_urlencoded` 0.7.1: `MIT/Apache-2.0`, the old way of writing MIT OR Apache-2.0.
- With no licence read, because the package is not in the registry copy of the
  development machine, a Mac: `android_system_properties` 0.1.7, `bumpalo` 3.20.4,
  `iana-time-zone-haiku` 0.1.2, `js-sys` 0.3.109, `wasm-bindgen` 0.2.132 with
  `-futures` 0.4.82, `-macro`, `-macro-support` and `-shared` 0.2.132, `web-sys`
  0.3.109, `web-time` 1.1.0, `windows` 0.62.2, `windows-collections` 0.3.2,
  `windows-core` 0.62.2, `windows-future` 0.3.2, `windows-implement` 0.60.2,
  `windows-interface` 0.59.3, `windows-link` 0.101.0, `windows-numerics` 0.3.1,
  `windows-result` 0.4.1, `windows-strings` 0.5.1, `windows-sys` 0.52.0,
  `windows-targets` 0.52.6, `windows-threading` 0.2.1, the eight `windows_<target>`
  0.52.6 crates, and `winsafe` 0.0.19.

Which packages the product links and which only the tests' program: `sorcerer-core` is
a normal dependency of leyline-lang, which the program links. The testkit's program
depends on the core and on leyline-lang and adds no package of its own (`tempfile` was
already in the lock). So every added package comes in through the core, which the product
links. Which of them a build for one system compiles, given the core's features and each
package's system conditions, cannot be told without cargo.

## Where the result differs from the design and the plan

Each is for the owner to accept or reverse.

1. **`doctor` has a third state, "not known".** The plan gives two. `state` returns a
   `Result`, since with no cache folder, or a language the core does not ship, there is
   no path to give (rulings 10 and 13). With a relative `LEYLINE_GRAMMARS` every line
   says "not known". The JSON has three keys, `state`, `path` and `why`, where the plan
   names two.
2. **A failed first command leaves an empty store file.** The plan says "leave no store
   behind". The command line opens the store before it parses, as it always has, and the
   test proves the store holds nothing a later command reads (ruling 11).
3. **`Ready` had no `Deref` until task 8.** The plan's transition, each type derefing to
   the other, does not compile (ruling 4). The end state is the design's.
4. **`crates/leyline-lang/tests/pinned_hashes.rs` changed**, where the plan says it
   stays byte for byte: one import and three lines of its `check`, which must now take a
   `Ready`. No row moved (ruling 5).
5. **Two guards the design does not have:** a relative `LEYLINE_GRAMMARS` refused, and
   git's variables keeping the core from building from source (rulings 19 and 20). Both
   came from the review of the whole branch; the second answers a fault of the core.
6. **The tests start the program through one helper,** where the design says each of 13
   test files sets the variable. `crates/leyline-cli/tests/common/program.rs` names the
   tests' folder when it makes the command, and a guard test refuses any other way to
   start the program in the command line's tests. The command line's own unit tests use
   the folder through a `cfg(test)` branch in `env.rs`.
7. **`tempfile` is a product dependency of leyline-lang.** Each process that parses, or
   runs `doctor`, makes and removes one empty folder to have the core's shipped languages
   alone (ruling 12).
8. **The testkit depends on leyline-lang,** to list Leyline's languages. **`FakeIndex::new`**
   in deps' test adapter still takes a `Language` and makes it ready itself, where the
   plan moves tests to `testing::ready`: about 200 call sites otherwise.
9. **Files outside the plan's lists:** `docs/store.md` (one untrue sentence) and
   `scripts/record-answers.sh` (ruling 18). `docs/json.md` was added to task 10's list.
   `languages/python/LICENSE-tree-sitter-python` stays: the Python query is derived from
   that project's.
10. **The design's sentence on the cache is inexact.** It says `.cache` in the home
    folder; the core takes `XDG_CACHE_HOME` first. The code and the README are right; the
    design was left as written.
11. **In the libraries the port is `G: Grammars + ?Sized`.** In the command line it is a
    plain type parameter, as the design's call 11 says, after a step in task 4 that used
    `&dyn Grammars` (rulings 6 and 8).

## How it was proven

The design names seven proofs. Proofs 4 and 7 and the final runs of the others are on
the final tree, `04d82a0`.

1. **Identities.** The test of pinned hashes passes with its rows unchanged. The two
   recordings of `scripts/record-answers.sh`, made from the release program at the base
   (`bbecc5c`, documents only above `f176282`): 306 entries (919 files) without an
   indexer, 347 entries (1,061 files) with the real indexer on httpx. Each was recorded
   again after task 1 (`942077d`, the parsing library at 0.25), after task 7 (`5408507`,
   the port threaded) and after task 8 (`fb9b40a`, the grammars loaded from the script's
   folder). Each time the diff against the base printed nothing. On the final tree both
   were recorded again and compared with the base: the diff printed nothing, for each.
2. **The counts.** At the base, on the development machine, a Mac, with
   `LEYLINE_REQUIRE_TOOLS=1`: 2,726 passed, 0 failed, 74 ignored. After each task: 2,726;
   2,728; 2,740; 2,744; 2,752; 2,755; 2,762; 2,769; 2,770 after task 8's fixes; 2,780
   after task 9, after task 10 and after the race fix; 2,787 after the round of fixes,
   always 0 failed and 74 ignored. The Windows correction added no test; the language
   crate alone gave 362 passed, 0 failed, 1 ignored. On the final tree: 2,787 passed, 0 failed,
   74 ignored, with the ten crates compiled from this tree.
   Formatting and clippy with warnings as errors pass at every task. The tests added,
   by kind:
   - **The pins:** 2 tests, `grammar_pins.rs`.
   - **The two types:** `tests/ready.rs` (4 left of 5) and unit tests of `Ready` and the
     port, among them that eight threads get one `Ready` and that each language's data
     fingerprint is the one it was.
   - **A counting port in each crate,** `tests/grammars_asked.rs` in history (4), deps
     (4, with `deps_queries.rs` and a unit test), dupes (2) and record (3), and unit
     tests in the command line's `usecases/show.rs` (2), its follow loop (1) and its
     failure words (4): a use case on one language asks for that one and no other, a
     stored file asks for nothing, and a refusing port is the use case's error.
   - **The adapter:** `crates/leyline-lang/tests/core_grammars.rs` (5, all in folder
     mode) and 10 unit tests: a library in the folder loads, an empty folder fails and
     names itself and is written nothing, data answers with no grammar, the folder mode
     never hands the core a source it could fetch, the note is said once, a relative
     folder is refused, git's variables are watched and named.
   - **Through the program,** `crates/leyline-cli/tests/grammars.rs` (6): a grammar not
     in the folder stops what parses and nothing else; a repository's own language folder
     changes nothing; three of `doctor`; a relative folder refused and a planted library
     not loaded.
   - **`doctor`:** 7 unit tests of its words, its use case and its adapter.
   - **The guard,** `crates/leyline-cli/tests/program_starts.rs` (1).
   - Four tests went with what they tested, the transitional adapter and its `Deref`.
   The test files changed, by kind:
   - **Moved to the tests' grammars:** a test that called a changed function hands it
     `testing::grammars()`, and a test that parses gets its language from
     `testing::ready` or the port. No assertion's claim changed. This is most of the 79
     changed test files.
   - **Started through the one helper:** every place the command line's tests start the
     program, in about twenty files and the shared helpers.
   - **`doctor`'s expected output** in `tests/order.rs` and `tests/deps.rs` gained the
     grammar line and the `grammar` key, the paths computed as the tests compute other
     paths of the machine.
   - **Rests in the live tests** (`live.rs`, `common/watching.rs`, `live_corpus.rs`):
     two tests that raced on Linux, and seven more where the same window was found by
     reading, wait for the command to be at rest before the action they are about. One
     gained a check of an answer's own store writes in the round of fixes.
   - **One expectation pinned:** record's `grammars_asked.rs` asserts that
     `helps_to_try_again` is `true` for `NoGrammar`, the answer the owner has yet to give.
   - **`pinned_hashes.rs`:** the three lines of difference 4.
   - **`language_data.rs`** gets its test language's grammar through a small port of its
     own.
3. **CI's corpus job.** It passed in every run read, also in the two where a `check` job
   failed. On the pushed head `8eb6aff`, run 53032845534: all six jobs passed.
4. **Speed**: below.
5. **A release build of the workspace, all targets,** had no warning at the base and
   after tasks 1, 7 and 8, and on the round of fixes. On the final tree: none.
6. **The checks** refuse nothing at every task: language names, `mod.rs`, platform,
   layers and the layer check's own test (160 cases).
7. **The network.** In task 8's fixes, two test programs were run with the variable
   naming a folder that is not there: in the command line's tests all 57 failed, each
   naming `scripts/test-grammars.sh`; in its unit tests 80 failed the same way and 140
   passed. The cache folder `~/.cache/sorcerer` did not exist before or after, here or
   after any suite. On the final tree the whole suite was run with the
   variable naming a folder that is not there (never unset, which would fetch): 948
   tests passed, which need no grammar, 1,839 failed and 74 were ignored. 1,838 of the
   failures name `scripts/test-grammars.sh` in their own output; the last, a test of
   record that starts copies of its own test program, failed because those copies failed
   that way. No line about fetching was printed, the folder was not made, and the cache
   folder did not exist before or after. That no connection is opened rests on those
   and on the reading that folder mode cannot fetch; no tool watched the network.

Beyond the seven:

- **The sources against the crates.** After task 2 the script ran on the Mac and built
  the nine grammars with `cc` in 19 s. Each fetched source folder (`parser.c`,
  `scanner.c`, the headers, typescript's `common/`) was compared byte for byte with the
  grammar crate's copy: identical for all nine. So the rust tag holds the grammar the
  crate held, though the crate's publishing revision is not in the grammar's repository.
- **CI.** Run 52972880615 on `656983d`: all six jobs passed, and the script built the
  nine grammars on each system. Run 53008871707 on `6723b97`: five jobs passed, and the
  grammars loaded as shared libraries on all three systems; `check` on Linux failed in
  two live tests (see the lessons). Run 53020359880 on `7ac8f7d`: the three `check` jobs
  passed, with the two Linux tests; `corpus` passed; `deps-real` on Windows passed;
  `deps-real` on macOS was cancelled by the host after exactly 15 minutes with no step
  run and no log. Run 53031524282 on `32522bb`, the round of fixes: `check` on Windows
  failed in the one unit test the review of the round had already found by reading
  (`LOCALAPPDATA` relative leaves no cache folder there); the jobs read besides passed.
  Run 53032845534 on `8eb6aff`, that test corrected: all six jobs passed, the three
  `check` jobs, `corpus` and `deps-real` on macOS and on Windows.
- **The first use, for real.** In run 53020359880 the step ran on Linux (`corpus`) and on
  Windows (`deps-real`): seven "fetching" lines, exit 0, seven libraries in a fresh
  cache, every one downloaded prebuilt from the monorepo's release with no source
  checkout, and a second run silent with the same answer. On macOS the job ran in run
  53032845534, on `8eb6aff`, with the same result: seven lines, seven libraries
  downloaded prebuilt, a silent second run. So the first use is proven on the three
  systems, in CI. It has not been run on the development machine.
- **The live tests,** three times in a row after the round of fixes: 53 passed each time.
- **Teeth.** Each counting test was seen to fail with the use case made to ask too much.
  The relative-folder test failed, the planted library loaded, with the refusal turned
  off; the store-writes check failed with the watcher's filter of the store's files
  broken; the Windows correction failed with relative cache values kept. Each break was
  put back before the commit.
- **By reading.** The review of the whole branch read every `src` change of the crates,
  the workflow, the scripts, the documents and the core's loading. It found no path that
  parses without the port, swallows a missing grammar or half fills a store, and judged
  folder mode unable to fetch, by the core's own source.

## Speed

The reports the suite prints, on a release build on the development machine, each three
times, the middle kept, with the load read before each report and no sleep in the span.
"Before" is the base, read with the load between 3 and 9; "now" is the final tree,
`04d82a0`, read after waiting twenty minutes for the machine to go quiet.

| | Before | Now |
|---|---|---|
| The facts of httpx, from nothing | 0.688 s | 0.593 s |
| The facts of Olifant, from nothing | 0.611 s | 0.641 s |
| Indexing the history of httpx | 19.15 s | 18.45 s |
| Indexing the history of Olifant | 55.13 s | 53.72 s |
| A lineage on httpx, the median of 50 | 0.108 s | 0.047 s |
| `diff` on httpx from an empty store, history indexed | 19.56 s | 18.67 s |
| `diff` on httpx, both stores empty, two indexer runs | 34.61 s | 32.77 s |
| `diff` on httpx, warm | 1.277 s | 1.217 s |
| The dependency graph, both ends | 0.199 s | 0.187 s |
| The meanings, both ends, both passes | 0.342 s | 0.335 s |
| `changed` on Django, history indexed | 3.8 s | 3.7 s |
| The city of Django | 2.97 s | 2.94 s |
| `city --watch` on Django, the first answer, nothing stored | 87.8 s | 84.5 s |
| `city --watch` on Django, a save to its answer, the middle of five | 2.983 s | 3.020 s |

Nothing is a tenth slower. Two figures are slower at all: the facts of Olifant by 4.9%
(0.630, 0.641 and 0.641 s, where the base gave 0.611, 0.639 and 0.562 s) and a save to
the live city's answer by 1.2%. The lineage is more than twice as fast and the facts of
httpx 14% faster, both short commands that no longer check every language at the start.
The machine's load was 2.5 when the runs began and between 3.3 and 7.0 through their
nineteen minutes, the higher readings just after the runs' own heavy reports.

The start of a command that parses one file: `defs` on a repository of one Python file,
41 runs of each release program, taken in turn, the load about 5.5. With a new store,
which parses the file: 69.3 ms at the base, 14.5 ms now. With the store warm, which
parses nothing: 67.3 ms at the base, 8.5 ms now. At the base the first lookup of any
language checked every language's files against its grammar; now a language is checked
when it is first parsed.

An earlier reading, after task 8 (`fb9b40a`), taken just after the recordings with the
load falling from 10.8 to 4.5, had the facts of Olifant 13.8% slower (0.695 s) and
indexing httpx's history 6.3% slower. It was not believed, as the design says of a figure
a tenth slower on a loaded machine; the table above is its repeat.

## What rests on reading and not on a run

- **The default mode in tests.** No test may fetch, so no test runs a grammar's first use
  in the user's cache. The note's write that ignores a closed stderr, the load with a git
  variable set (traced through the core's source: an empty address is refused before
  `git` can start), and a second try after a temporary folder could not be made rest on
  reading and unit tests of the decisions. The CI step runs the default mode for real.
- **`doctor`'s two default-mode lines**, "not on this machine" and "not known" outside a
  relative folder, were never printed by the program; a unit test words hand-made states.
- **The three product lines** of `grammars_in_force` outside tests have no unit test;
  only the CI step runs them.
- **The race on Linux.** The diagnosis is by reading the watcher's code; one CI run
  (`7ac8f7d`) has the two tests passing. Five of the rests answer windows inferred from
  the code, not seen.
  `live_corpus.rs`'s change was compiled, not run.
- **Record's corpus tests,** which need a corpus that is not on the development machine,
  were compiled, not run.
- **Everything on Windows and Linux** rests on CI.

## Known limits

- **A grammar library is code that runs inside Leyline.** One downloaded is trusted as
  far as GitHub's https and the monorepo's release are. One in the cache is trusted by its
  name: the core's key is a 64-bit hash that does not hold the address, and the cache is
  shared with the monorepo's other tools, so trust in a cached file is trust in every tool
  that writes there.
- **A first run needs the network,** or `git` and a C compiler.
- **The monorepo may have moved** since the design read it at `512df04c5e`. It is read
  again before part 5.
- **The program grows** by the core and what it needs: a client for https, the loader,
  and the core's code that Leyline does not call.
- **A failure the core remembers lasts the process.** In `city --watch`, a failed
  download on a machine with no compiler, or a library that would not load, holds until
  the command is started again. The note is said once per value, so a later fetch that
  succeeds after one that failed is not announced.
- **Under a git hook with no download,** a first use fails; it says to run once outside
  the hook or to set the folder. With no compiler as well, it says both.
- **A copy of the cache** works only from a machine of the same system, processor and
  grammar format.
- **A new caller of record's public functions on `main`** would merge without a conflict
  and not compile: three functions gained a parameter.
- **Folder mode lets the core sweep** its `.tmp-` files over a day old from the folder.
- **The adapter relies on the core's hidden `user_dir_vars`** for the names of the cache
  variables. The core is pinned exactly.
- **The guard reads text,** and only the command line's tests. `leyline_path()` is public.
- **Three copies** of "make each language ready once" stand, in history, dupes and record.
- **The CI step** is copied in two jobs, and the grammar step compiles the testkit in
  debug even on a cache hit.
- **`scripts/record-answers.sh`** refuses a `D:\…` path in Git Bash. Nothing calls it.
- **A stage of the build is not a stage of history:** the deps commit was never built
  alone. Four commits of the round of fixes were remade with corrected messages before
  they were pushed; their trees are the same.

## Smaller notes that stay

From the tasks' reviews, each judged by the review of the whole branch as able to stay:
`every_language_is_shipped_by_the_core` asserts only a count (the real check is the
panic in `pins()`); `Ready::unregistered` leaks one small allocation in tests; no test of
a refusal from `semantic_diff`'s own ask or from `index_folder_step`; history's diff count
includes the inner index's asks; `(readies, sources)` passes as one tuple; deps'
`deps_queries.rs` counts declared queries, not checks done; record's old-text-only refusal
and a `NoGrammar` through `cut_anew` are untested; the four-field tuple alias `Readied`;
one of `failure.rs`'s tests is weak; the follow-loop test counts readings, not asks; the
adapter's test compares sizes where the program's test compares bytes; `doctor`'s
expected "there" paths come from the code under test, since the key cannot be computed
without the core; `usecases/doctor.rs` says it makes nothing, which is true of the use
case; the CI log cannot say why a download failed when the build then succeeds; on
Windows the step sets only `LOCALAPPDATA`, the one variable the core reads there; the
reworded first entry of Python's `SOURCES` is true; `rested` accepts a number at least
`n`; `at_rest`'s doc does not say it assumes nothing counted is heard during the rest; one
unread event stream left open in a live test; one live test can be satisfied on Linux by
an owed reading, weaker and never falsely failing; nearly every reader still writes
`.language().config`, where `Ready` now derefs to `Language`.

Left out of the round of fixes on purpose: re-exports of the new names from
`leyline-record` (its surface is the remote's); merging the three copies of the helper;
the CI step copied in two jobs and the debug compile on a cache hit; the design's sentence
that says `.cache` where the core takes `XDG_CACHE_HOME` first; the script's refusal of a
`D:\…` path.

## Lessons of the build

- **Two types that deref to each other do not compile.** Every method call on either
  fails, since the compiler works out the whole chain first. The plan's transition rested
  on it; task 3 stopped and showed it in a twelve-line program.
- **Speed can uncover a race.** The live tests on Linux had raced all along: a watcher
  there owes one more reading after it first watches a directory, about 200 ms later.
  Before this branch each command took about 0.3 s longer to start, compiling nine
  grammars' queries, and covered the window; the live test program went from 31.3 s to
  13.3 s. The fix is in the tests: wait for rest before the action, never one look after.
- **A rule that no test fetches must hold in the test itself.** After task 8 the tests
  had the tests' folder only from cargo's settings; outside cargo, or with the variable
  empty, they would have fetched. One helper that names the folder and a guard that
  refuses any other way closed it.
- **The instrument of proof can break the rule it proves.** The recordings script ran
  the program in the mode that fetches; it was set by hand each time until it refused.
- **A child process takes its parent's variables.** The core's `git` acts on the user's
  repository when git's variables are set, as under a hook. It was seen in throwaway
  repositories, with no network.
- **A test written on one system holds that system's rules.** A unit test assumed the
  cache folder always has a fallback; on Windows it has none.
- **A licence and an attribution are the owner's to drop.** A builder removed one on good
  evidence beyond the brief; it was restored and put on the owner's list. Documents, too,
  must not credit the owner with what the owner did not decide.
- **A shell's heredoc can eat a commit's words:** a sign-off lost its brackets, and two
  subjects were run as commands. A commit is never amended by a builder; the messages
  were remade before the push.

## Rulings made in the build

Each was made by the one who ran the build, where the design and the plan left a choice.
They are the owner's to confirm or reverse. The cost if wrong follows each, as the ledger
gives it.

Before the tasks:

1. Task 10 keeps each `Grammar:` line with its revision and rewrites only the
   `Crate used:` line, which the pin test does not read. *Nothing.*
2. `main` is taken into the branch before the final proofs, not between tasks. *A late
   conflict in record or lang if the remote changes where they parse.*

Task 1:

3. The tip commit's message alone was amended before any push, to mend a sign-off.
   *Nothing.*

Task 3:

4. Until task 8 `Ready` has no `Deref`, but a `language()`; task 8 adds the `Deref`.
   *Some `.language()` calls to tidy.*
5. `pinned_hashes.rs` may change in its `check` alone; no row moved. *Nothing: the rows
   are the proof.*

Task 4:

6. The command line's `RepoView` took `&dyn Grammars` for a while, filled by the two
   adapters that build it. *A small rework in task 7.*

Task 5:

7. The deps commit, never built alone, is kept; history is not rewritten. *A bisect step
   that may not compile.*

Task 7:

8. `RepoView` takes the port as a type parameter, not `&dyn`, as the design's call 11
   says. *About 78 mechanical mentions in 26 files.*
9. The counting test of the command line is a unit test, since its use cases cannot be
   reached from `tests/`. *Nothing.*

Task 8:

10. `CoreGrammars::state` returns a `Result`: with no cache folder, or a language the
    core does not ship, there is no path to give. *The ledger gives no cost; it made
    ruling 13 needed.*
11. "Leave no store behind" is read as "the store holds nothing a later command reads".
    *An empty store file after a failed first command.*
12. The empty folder the adapter assembles over is removed at once, not kept; the core
    keeps no reference to it. *The ledger gives no cost.*

Task 9:

13. When `state` fails, `doctor` says `grammar: not known (<why>)`, and in JSON
    `{"state": "unknown", "why": …}`. *A call for the owner; no cost given.*

The race on Linux:

14. The fix is in the tests, by a builder after task 10's, never two at once; every
    similar look after a command is audited. *If wrong, the tests stay flaky on Linux and
    CI says so.*

Task 10:

15. The nvim-treesitter licence file and its `NOTICE` line, deleted beyond the brief, are
    restored, and the question goes to the owner. *One unneeded file and line, if the
    owner agrees with the builder.*
16. `docs/decisions.md` holds only the owner's two decisions under the owner, and a
    README sentence on the cargo settings is corrected. *Nothing.*

After the review of the whole branch:

17. The fetching note ignores a closed stderr and is said once per language per process.
    *Nothing lost.*
18. `scripts/record-answers.sh` refuses to run without a grammar folder. *A developer
    sets one variable.*
19. A relative `LEYLINE_GRAMMARS` is refused and relative cache variables are ignored.
    *A developer who set a relative value meets one clear error.*
20. With any of git's repository variables set, the core gets the pin with no address,
    and a failure says why. *A failed first use under a hook where the download fails.*
    Where the core's own reason is its refusal of the empty address, the words say no
    prebuilt library that loads here could be downloaded; this departure was accepted.
21. Proofs 4 and 7 are run by the one who ran the build, with the final proofs. *None
    given.*
22. Minors taken into the round: a failed temporary folder not kept as an error, two
    README sentences, a comment, the guard also refusing `cargo_bin!`, the earlier
    one-line fixes, `helps_to_try_again` pinned as it is, and the check of an answer's
    own writes. *None given: each small.*
23. Left, with why: the five items under "Smaller notes that stay" left out on purpose,
    and every triage line marked "leave". *Each a later change.*
24. The four commits of the round were remade with corrected messages, same trees,
    before any push. *Nothing: the old commits stay in the reflog.*
25. The local `main`'s two document commits are merged into the branch only after its
    last push, and the branch is not pushed with them without the owner's word. *None
    given.* A first merge was taken back off the branch so that the Windows test fix
    could be pushed alone, and made again after.
26. The Windows test is corrected by the round's own builder, though the method allows
    no second round: a test that fails on Windows keeps CI red. *One more builder round
    and push.*

## What is left

- **The design's twelve calls, for the owner to check:** two types, so a missing grammar
  is a compile error; a grammar that cannot be had stops the command; `LEYLINE_GRAMMARS`
  for users as well as tests; the adapter never reads a repository's language folder; a
  line before a fetch; `doctor` reports grammars and fetches none; the core at exactly
  0.17.1 with a test of the pins; one CI step on each system does the real fetch; two
  stages and two merges; on macOS the cache folder moves (stage B); the port a type
  parameter; the stricter rule on names and the core's own ports left to part 5.
- **The build's calls, for the owner to check:**
  - `helps_to_try_again` is `true` for a missing grammar; in folder mode trying again
    never helps, and a caller that loops on it will loop;
  - an empty store file after a failed first command;
  - `doctor`'s third state, "not known";
  - the nvim-treesitter licence file and its `NOTICE` line kept, though the evidence
    says they were never needed;
  - record's public functions gained a parameter;
  - a relative `LEYLINE_GRAMMARS` refused;
  - git's variables keep the core from building from source;
  - `tempfile` a product dependency of leyline-lang;
  - the shared cache trusted by file name;
  - `.cargo/config.toml` puts `cargo run` inside the repository in folder mode;
  - the `cfg(test)` branch in the command line's `env.rs`;
  - the rulings and the differences above.
- **What needs the owner's word:**
  - the first run on the development machine that downloads a prebuilt grammar from the
    monorepo's release and loads it (CI has done it on macOS; this machine has not);
  - reporting the core's fault with git's variables to the monorepo;
  - the merge into `main` and the push.
- **`docs/demo.md`** shows `doctor` without the grammar lines. It was left alone on
  purpose.
- **Stage B,** the four platform functions from the core and the cache folder's move on
  macOS, gets its own plan.
- **Not examined:** speed on Linux and Windows. The review of the whole branch did not
  judge the licences, a hostile machine, or the core's own choices, and sampled the
  mechanical test changes rather than reading each.
