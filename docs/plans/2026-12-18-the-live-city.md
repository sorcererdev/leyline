# The live city: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `leyline city --watch [PATH]` keeps running, makes the city's description again
after each change to the working folder or to HEAD, and serves the page on this machine,
where the open page redraws in place.

**Architecture:** The command makes each answer the way `leyline city --json` does, by
calling the same code with a fresh environment, and keeps the latest one in memory. A
small server on the loopback address gives out the page, the latest answer's bytes, and a
stream of short messages that say which answer is current and what state the command is
in. The page fetches an answer when a message names a newer one and draws it in place of
the one it holds. With `--deps` a second thread has the indexer run for HEAD while
answers without the reach go on. Where the folder's text comes from is one interface with
the disk as its only implementation.

**Tech Stack:** Rust (crates `sorcerer-leyline`, `sorcerer-leyline-city`,
`sorcerer-leyline-history`, `sorcerer-leyline-deps`, `sorcerer-leyline-testkit`); three
new crates from crates.io, `notify`, `ctrlc` and `tiny_http`, and `getrandom`, which is
in `Cargo.lock` already; one HTML page with its script; `node` for the page-script test.

**Spec:** `docs/design/2026-12-18-the-live-city.md`, approved by the owner on 18 December
2026 with seven decisions. The owner approved this plan the same day, with its calls 1
and 2 and the new crates. It adds to the city of a change and to reading code in the
city, both built.

## Global Constraints

- "The page showing something `leyline city` would not show for the folder as it then
  stands, once the saves have stopped." must not happen.
- "A definition shown as removed because a file was caught half written or with a
  bracket left open." must not happen.
- "An answer shown as current when it is not, and the page not saying so" must not
  happen.
- "The repository's code reaching anything but a browser on the same machine that was
  given the address the command printed." must not happen.
- "Answers piling up behind a burst of saves" must not happen.
- "The command writing into the working tree." must not happen.
- The description's format does not change (decision 4): its `version` stays 1 and no
  key is added, removed, renamed or reordered. What belongs to the stream travels
  beside the description, never in it.
- `leyline city` without `--watch` gives the same stdout, stderr, exit code and
  `city.json` as before, byte for byte, and so does every other command. For
  `city.html` see the plan's call 1.
- The repository gains no code of its own that differs by operating system (decision
  5): no new `cfg(unix)`, `cfg(windows)` or `cfg(target_os)` under `crates/*/src`,
  but for a stand-in indexer in the testkit, which stands beside three that are
  `#[cfg(unix)]` today. A test may be `#[cfg(unix)]` where it needs the stand-in
  indexers or sends a signal, as tests are today.
- The page sets text with `textContent` only, never `innerHTML`. The page that
  `leyline city` writes to a file still names no other origin and uses no network.
- No language name in any file under `crates/*/src` except the lang crate's
  `registry.rs`, and no literal there that stands for one language's convention
  (`scripts/check-language-neutral.sh`).
- The engine installs and fetches nothing. No test runs an installer or the real
  indexer; a test that needs the real indexer is `#[ignore]` and is run by the
  controller only.
- No function over 100 lines of code, tests included (`clippy::too_many_lines`); no
  `#[allow]` or `#[expect]` for it. No `mod.rs` holds code (`scripts/check-mod-rs.sh`).
- Every commit is signed off, with the sign-off line before the co-author line.
- Gates, all five before each commit: `cargo fmt --all --check`;
  `cargo clippy --offline --workspace --all-targets -- -D warnings`;
  `scripts/check-language-neutral.sh`; `scripts/check-mod-rs.sh`;
  `LEYLINE_REQUIRE_TOOLS=1 cargo test --offline --workspace --no-fail-fast`.
  The one exception to `--offline`: the step of a task that adds a crate runs
  `cargo fetch` once.
- No test waits a fixed time for something to happen. A test waits for a state by
  asking for it again until it holds, and fails with the last state seen after 30
  seconds. Only a test that something does *not* happen may watch for a fixed second.
- No behaviour changes but what this plan names.

## The plan's calls

Decisions the design leaves open, made here. Each is the owner's to overturn. The first
two depart from the design's own words and are put to the owner with the plan.

1. **The written page's script changes; what it shows and does does not.** The design
   says `leyline city` without the option is unchanged byte for byte. That holds for
   everything the command writes but the script inside `city.html`. One script must be
   able to draw a second description in place, and today's computes everything once.
   Two scripts, one for the file and one for the live page, would be 1,200 lines kept
   twice. So the script is made able to draw again, every existing test of the page
   passes unchanged, and the file's page still uses no network: the live part is a
   separate piece of script that only the server adds.
2. **There is no line of progress during the first answer.** Decision 6 says the page
   shows "the engine's line of progress". The engine has none while it indexes the
   history: it prints one line when it is done. This plan adds none. The page says it
   is working out the first answer and nothing more, for about 15 seconds on httpx and
   85 on Django when nothing is stored. A count of commits as they are indexed is a
   step of its own in the history crate.
3. **The bytes served are `--json`'s.** `GET /answer` gives exactly what
   `leyline city --json` writes to stdout: pretty JSON with a final newline. The page
   fetches it and parses it. The description is never embedded in the live page.
4. **The crates.** `tiny_http` 0.12 for the server, with the stream written by hand on
   the writer it gives; `ctrlc` 3.5 for the interrupt; `notify` 9.0 for watching;
   `getrandom` 0.4 for the token. If one of them cannot do what a task asks, the
   builder stops and reports; it does not swap in another crate.
5. **What is watched is the directories the reading of the folder looked in.** Those
   are the directories the engine's walk entered and the directories of the base's
   files that the reading reads (a file committed under an ignored directory is read
   though the walk does not go there). After each reading the command watches exactly
   those directories, each without its subdirectories, so a build that writes into an
   ignored directory that holds no committed file is never heard. It also watches the engine's ignore file's directory, git's `info`
   directory, and for HEAD: this worktree's `HEAD` file, the shared `packed-refs` and
   everything under the shared `refs`. git's global excludes file, which is outside
   the repository, is not watched.
   On macOS the crate's backend allows few separate places to be watched (a twelfth of
   the process's limit on open files: 21 at the usual 256), so there the working
   directory is watched once with its subdirectories, and an event counts only when a
   watch of the walked directories would have heard it. Which backend is in use is
   read from the crate at run time; the repository gains no code of its own for one
   operating system.
6. **An answer is not made twice, and not sent twice.** After reading the folder, when
   HEAD, the folder's changes, what is held and broken, its files that were not read
   (with the reasons) and those cleared, and the ignore file's bytes are those of the
   last answer made, no answer is made. With the reach in, this
   shortcut is not taken, since files of no language can change what is reached; an
   answer whose bytes equal the current one is then not sent again and keeps its
   number.
7. **Threads, in one process.** One thread makes answers, one has the indexer run
   (only with `--deps`, started after the first answer), and each open stream has one.
   Each answer opens the store afresh.
8. **The interrupt.** On the first interrupt the command stops the indexer if it runs,
   lets the answer in the making finish, and exits 0. A second interrupt ends the
   process at once with exit code 130.
9. **The quiet time is 200 milliseconds** to begin with. Task 6 measures and may set
   another.
10. **What the command prints.** On stdout, the address and nothing else. On stderr,
    one line for each answer that could not be made (the engine's message), and one
    when the indexer starts and one when it ends. The lines every command prints for
    each answer (`indexed history: …`, `working folder: held …`, `running … on …`)
    are not printed when watching.
11. **Only the indexer's own process is stopped,** not what it started, as at the
    budget today.
12. **An edit to the engine's ignore file costs a full indexing of the history,** as it
    does for every command today, since the stored lineages depend on it. The page
    says a newer answer is being worked out meanwhile.
13. **The fixed labels** are those of Task 4 and Task 5.
14. **A reading of the folder never takes in what the engine made for a tree.** While
    the indexer runs, its export of the tree and its scratch directory stand in the
    dependency directory, which is inside the working folder when the store is put
    there. A reading that walked into them would show the export's files as added
    definitions for as long as the run lasts. So an entry of the dependency directory
    that has exactly the name the engine gives such a directory, and is not in the
    base, is not read; and the file of an indexer's errors there is not heard as a
    change.

After the whole-branch review (19 December 2026) the controller ruled these, and the
fix wave built them:

15. **The wait for quiet has a ceiling.** The wait of call 9 ends when 200 milliseconds
    have passed with nothing more heard, or 2 seconds have passed since the first thing
    heard since the last reading, whichever is first. A file written without pause in a
    watched directory would otherwise hold every answer back while the page says it
    follows the folder. Cost: while such writing goes on the folder is read every 2
    seconds, and a burst longer than that gives more than one answer.
16. **The system's limit of watches ends the command.** This replaces what call 5 said
    of a refused watch. When the limit refuses a directory that a good reading looked
    in, the command ends with one line on stderr and exit code 1, and the page says the
    command has stopped: going on half-blind breaks the first and third lines of the
    design's "must not happen". The wide watch after a failed reading does not end it
    (the state `failed` already says the page is not current). Cost: near its limit a
    machine cannot run the command on a large repository until the limit is raised.
17. **The answering thread cannot end unnoticed.** When it ends or unwinds and the
    command was not asked to stop, the command stops with one line on stderr and exit
    code 1. No write to stderr on the answering or the reach thread may fail the thread:
    their errors are ignored (a closed pipe).
18. **`SIGTERM` and `SIGHUP` end the command as the interrupt does** (`ctrlc`'s
    `termination` feature; no new package). This adds to call 8. A hangup therefore
    ends it under `nohup` too.
19. **The backend of Windows takes the whole-tree path of call 5,** like FSEvents: one
    watch per directory there keeps a directory from being renamed. Nothing on Windows
    is tested either way until part 2.
20. **`GET /` carries a Content-Security-Policy:** `default-src 'none'; script-src
    'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors
    'none'; base-uri 'none'; form-action 'none'`. The three headers of Task 1 are on
    every response as before; the written `city.html` carries no policy.

Task 1's and Task 3's text below give `answer::make` a `with_reach: bool`. As built it
takes the source of the reading, the last mark and a check of HEAD's commit (calls 6 and
14 and Task 3's review changed it); the code and `docs/json.md` are the record.

## Review Focus

1. A save made the way editors make it, by writing a temporary file and renaming it
   over the old one: one answer, with the new text, and nothing shown removed. (Task 2)
2. A directory made and filled at once, before the command watches it: its files are in
   the next answer. (Task 2)
3. A tab closed while its stream is open, and twenty streams opened and closed: the
   command goes on answering and holds no thread for a stream that is gone. (Task 2)
4. A linked worktree, where `.git` is a file and HEAD lives elsewhere, and a commit
   made when the refs are packed: the commit is seen. (Task 2)
5. A line of code holding the text that closes a `script` element, or U+2028: it
   reaches the panel as text through the fetch as it does from the file. (Task 5)

---

### Task 1: The command serves the answer

**Files:**
- Modify: `crates/leyline-cli/Cargo.toml` (`tiny_http = "0.12"`, `ctrlc = "3.5"`,
  `getrandom = "0.4"`)
- Modify: `crates/leyline-cli/src/main.rs` (`Command::City`, its arm, `Env.quiet`)
- Modify: `crates/leyline-cli/src/index.rs`, `crates/leyline-cli/src/deps.rs` (the
  lines of progress are not written when `env.quiet`)
- Create: `crates/leyline-cli/src/live.rs`, `crates/leyline-cli/src/live/answer.rs`,
  `crates/leyline-cli/src/live/board.rs`, `crates/leyline-cli/src/live/serve.rs`
- Create: `crates/leyline-cli/tests/common/watching.rs`, `crates/leyline-cli/tests/live.rs`

**Interfaces:**
- Produces, in `Command::City`, after `code_limit`:
  ```rust
  /// Keep running: watch the working folder against HEAD and serve the page on this
  /// machine. PATH as for the command without it.
  #[arg(long, value_name = "PATH", num_args = 0..=1,
        conflicts_with_all = ["a", "b", "path", "out", "json"])]
  watch: Option<Option<String>>,
  /// The port to listen on, on the loopback address; a free one when not given.
  #[arg(long, value_name = "PORT", requires = "watch")]
  port: Option<u16>,
  ```
- Produces, in `main.rs`: `Env` gains `pub quiet: bool`, false from `Env::new`. When it
  is set, `Env::resolve` does not print its two `working folder:` lines, `index_revs`
  prints nothing, and `deps::asked` prints no `running …` line.
- Produces, in `live.rs`:
  `pub struct Wanted<'a> { pub path: Option<&'a str>, pub port: Option<u16>, pub deps: Option<DepsArgs>, pub code_limit: Option<u64> }`
  and `pub fn run(cli: &Cli, wanted: &Wanted) -> Result<String, Failure>`, which
  returns the empty string when the command is stopped.
- Produces, in `live/answer.rs`:
  `pub(crate) struct Answer { pub head: CommitId, pub text: String }` and
  `pub(crate) fn make(cli: &Cli, wanted: &Wanted, with_reach: bool) -> Result<Answer, Failure>`:
  a fresh `Env::new(cli)` with `quiet` set, then `city::run(&mut env, "HEAD", WORKTREE, ..)`
  with `as_json: true`, `out: None`, and `deps` only when `with_reach`.
- Produces, in `live/board.rs`: `pub(crate) struct Board`, shared by the threads: the
  state, the current answer's number, time and bytes, the reach's state, and the
  message below. Later tasks call it to say an answer is being worked out, was made,
  failed, or that the reach's state changed; a stream waits on it for the next
  message.
- **The server's contract**, which Tasks 2, 3 and 5 rely on:
  - The address, printed on stdout with a newline and flushed before the first answer
    is begun: `http://127.0.0.1:PORT/?t=TOKEN`. `TOKEN` is 32 lowercase hexadecimal
    digits from `getrandom`, made for this run.
  - `GET /?t=TOKEN`: 200, `text/html; charset=utf-8`. Until Task 5 the body is the one
    line `the live city`.
  - `GET /answer?t=TOKEN`: 200, `application/json`, the current answer's bytes and the
    header `Leyline-Answer: N`; 404 with an empty body while no answer has been made.
  - `GET /state?t=TOKEN`: 200, `application/json`, the message and a newline.
  - `GET /events?t=TOKEN`: 200, `text/event-stream`: `data: MESSAGE` and an empty
    line, at once and again each time the message changes; flushed each time. When
    the message has not changed for 15 seconds the command writes a comment, a colon
    and an empty line, which a page does not see: it is how the command learns that a
    client has gone.
  - The message is one line of JSON with these keys in this order: `state` (`first`,
    `following`, `working`, `failed`), `number` (the current answer's, counted from 1,
    or `null`), `made` (seconds since 1970 when it was made, or `null`), `reach`
    (`null` without `--deps`, else `working`, `in`, `failed`), `reason` (the first
    line of the engine's message for a reach that failed, without `leyline: `, else
    `null`), `error` (the engine's message for an answer that could not be made, as
    the command would print it, else `null`).
  - Refused, checked in this order: a `Host` that is not `127.0.0.1:PORT`, 403; an
    `Origin` header that is not `http://127.0.0.1:PORT`, 403; a method that is not
    `GET`, 405; a `t` that is missing or wrong, 403; any other path, 404.
  - Every response carries `Cache-Control: no-store`, `Referrer-Policy: no-referrer`
    and `X-Content-Type-Options: nosniff`, and none carries
    `Access-Control-Allow-Origin`.
- Produces, in `tests/common/watching.rs`:
  `pub struct Watching { pub address: String, pub port: u16, pub token: String, .. }`;
  `pub fn watch(h: &History, args: &[&str]) -> Watching` and
  `pub fn watch_env(h: &History, args: &[&str], env: &[(&str, OsString)]) -> Watching`
  (start `leyline city --watch` with the store and environment `run_in_env` uses, read
  the first line of stdout); `pub fn get(&self, path_and_query: &str, headers: &[(&str, &str)]) -> Reply`
  (`Reply { status: u16, headers: Vec<(String, String)>, body: Vec<u8> }`, written on
  `std::net::TcpStream`); `pub fn state(&self) -> Value`;
  `pub fn settled(&self, after: u64) -> Value` (asks for the state until it is
  `following` with a `number` above `after` and a `reach` that is not `working`);
  `pub fn answer(&self) -> (u64, String)`; `pub fn interrupt(self) -> (i32, String)`
  (unix: sends the interrupt with the `kill` program, returns the exit code and
  stderr). Dropping a `Watching` kills the process.

In this task the command makes one answer at the start and serves it; it does not yet
watch.

- [ ] **Step 1: Write the tests** in `tests/live.rs`, with the made history
  `tests/city.rs` uses:
  - `the_answer_served_is_the_command_s`: the folder edited before the start;
    `settled(0)`; the body of `/answer` equals the stdout of `city --json` byte for
    byte; `Leyline-Answer` is `1`; the state's `number` is 1, `reach` and `error` are
    `null`.
  - `with_a_path_only_what_is_under_it`: `--watch src` serves the bytes of
    `city HEAD WORKTREE src --json`.
  - `the_address_is_on_this_machine_and_carries_a_token`: the first line of stdout is
    `http://127.0.0.1:` a port, `/?t=` and 32 hexadecimal digits; two runs give two
    tokens.
  - `what_does_not_belong_is_refused`: `Host: example.test` and `Host: localhost:PORT`
    403; `Origin: http://example.test` 403; no `t` and a wrong `t` 403, for each of
    the four paths; `POST` 405; `/other` 404; a good request carries the three headers
    and no `Access-Control-Allow-Origin`.
  - `watch_takes_no_revision_and_writes_no_file`: `--watch` with `--json`, with
    `--out d`, with two revisions, and `--port 1` without `--watch`: exit 2 each.
  - `a_first_answer_that_cannot_be_made_is_said`: `--code-limit 1`: the state becomes
    `failed`, `number` is `null`, `error` equals the stderr of `city --code-limit 1`
    without its final newline, `/answer` is 404, and the command is still running.
  - `a_port_in_use_is_refused`: `--port` of a port the test holds: exit 1,
    `leyline: cannot listen on 127.0.0.1:PORT: ` and the system's reason.
  - `outside_a_repository_it_fails_as_city_does`: exit 1, the same stderr as `city`,
    nothing on stdout.
  - `an_interrupt_ends_it` (`#[cfg(unix)]`): after `settled(0)`, `interrupt()` gives
    exit code 0 within 5 seconds.
  - In `serve.rs`, a unit test that the listener's own address is a loopback address.
- [ ] **Step 2: Run them; they fail** (`--watch` is not an option).
- [ ] **Step 3: Add the three crates and run `cargo fetch`.** Read each crate's own
  documentation in the registry before using it.
- [ ] **Step 4: Implement.** `live::run`: `Env::new(cli)` first, so that what can never
  be answered fails before anything is printed; bind; print the address; make the one
  answer on its own thread; serve until interrupted. Each stream is served on its own
  thread and ends when writing to it fails.
- [ ] **Step 5: Run the tests and the gates, then commit.**
  Subject: `city --watch: the command serves the answer on this machine`

### Task 2: Answers follow the folder and HEAD

**Files:**
- Modify: `crates/leyline-cli/Cargo.toml` (`notify = "9.0"`)
- Modify: `crates/leyline-history/src/folder.rs` (`Folder::walked`),
  `crates/leyline-history/src/repo.rs` (`Repo::git_dir`)
- Modify: `crates/leyline-cli/src/main.rs` (`Env::attach`)
- Create: `crates/leyline-cli/src/live/source.rs`, `crates/leyline-cli/src/live/follow.rs`
- Modify: `crates/leyline-cli/src/live.rs`, `crates/leyline-cli/src/live/answer.rs`
- Test: `crates/leyline-history/tests/folder.rs` (or the file that tests `Folder::read`),
  `crates/leyline-cli/tests/live.rs`

**Interfaces:**
- Consumes: Task 1's `answer::make`, `Board`, `Watching`.
- Produces: `Folder::walked(&self) -> &[String]`: the directories the walk entered,
  relative to the work directory with `/` between parts, `""` for the root, sorted,
  each once. `Repo::git_dir(&self) -> PathBuf`: this worktree's own git directory.
  `Env::attach(&mut self, folder: Folder)`: gives the environment the folder that
  `resolve(WORKTREE)` would otherwise read.
- Produces, in `live/source.rs`, the design's one seam:
  ```rust
  /// Where the working folder's text comes from, and what says it may have changed.
  pub(crate) trait Source {
      /// The folder as this source has it, read against `base`.
      fn read(&mut self, repo: &Repo, base: &CommitId, options: &Options)
          -> Result<Folder, sorcerer_leyline_history::Error>;
      /// Waits until something may have changed and `quiet` has then passed with
      /// nothing more; false when `stop` was set first.
      fn changed(&mut self, quiet: Duration, stop: &AtomicBool) -> bool;
  }
  /// The disk: the only source.
  pub(crate) struct Disk { .. }
  ```
  `Disk::read` calls `Folder::read` and then watches what call 5 names. It drops what
  it hears about the store's own files, the dependency file's, and any name ending in
  `.lock` under the git directories.
- `answer::make` takes `source: &mut dyn Source`, reads the folder through it and
  attaches it, and returns `Ok(None)` when call 6's shortcut applies.
- Produces, in `live/follow.rs`: the loop of the thread that makes answers, with
  `pub(crate) const QUIET: Duration = Duration::from_millis(200);`: say an answer is
  being worked out; make it; publish it, or say it failed and keep the one before;
  wait on `changed`.

- [ ] **Step 1: Write the tests.** In the history crate: `walked` on a folder with a
  nested directory, an ignored directory and a directory holding `.git`: the first is
  listed, the other two are not, the root is `""`. In `tests/live.rs`, each comparing
  `/answer` after `settled(n)` with the stdout of `city --json` run then:
  - `each_settled_answer_is_the_command_s`: in turn a body edited, a definition added,
    one removed, a file renamed, a commit made (`from` is then the new commit); the
    number rises each time.
  - `a_burst_gives_few_answers`: fifty files written within a second: the number rises
    by 2 at most.
  - `a_broken_file_removes_nothing`: a file saved with a bracket left open: the answer
    names it under `held` and no change is `removed`.
  - `a_save_by_rename_is_one_edit`: a temporary file written beside and renamed over.
  - `a_new_directory_is_seen`: a directory made and a file written in it at once.
  - `writes_where_the_engine_does_not_look_give_no_answer`: with `build/` in
    `.gitignore`, two hundred files written into `build/` while one source file is
    edited: the edit's answer arrives; afterwards, writes into `build/` alone leave
    the number as it is for one second.
  - `an_edit_to_an_ignore_file_is_a_change`: a new file is in the answer; naming it in
    `.gitignore` takes it out.
  - `a_failed_answer_keeps_the_last`: with `--code-limit` between a small and a large
    edit: after the large one the state is `failed` with the engine's message,
    `number` and `/answer` are still the small edit's; a smaller edit is answered and
    the state is `following`.
  - `a_checkout_and_a_commit_in_a_linked_worktree_are_seen`: the command runs in a
    worktree made with `git worktree add`; a commit there, and one after
    `git pack-refs --all`, each give an answer from the new commit.
  - `staging_is_not_a_change`: `git add` of an edited file leaves the number as it is
    for one second.
  - `an_empty_repository_is_answered_once_it_has_a_commit`: started where HEAD is
    unborn the state is `failed`; after the first commit it is `following`.
  - `streams_come_and_go`: twenty streams opened and dropped, one left open: the open
    one receives the message of the next answer, as `data:` and an empty line.
  - `the_engine_s_own_writes_give_no_answer`: with `--store` in a directory of the
    working folder that is not ignored: the number stays for one second after it
    settles.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Add `notify`, run `cargo fetch`, implement.** Things heard while an
  answer is made are kept, so that exactly one more answer follows.
- [ ] **Step 4: Run the tests and the gates, then commit.**
  Subject: `city --watch: answers follow the folder and HEAD`

### Task 3: With `--deps`, the reach beside the answers

**Files:**
- Modify: `crates/leyline-deps/src/runner.rs`, `crates/leyline-deps/src/tree.rs`,
  `crates/leyline-deps/src/lib.rs` (stopping runs)
- Modify: `crates/leyline-testkit/src/lib.rs` (`waiting_indexer`)
- Create: `crates/leyline-cli/src/live/reach.rs`
- Modify: `crates/leyline-cli/src/live.rs`, `crates/leyline-cli/src/live/follow.rs`
- Test: `crates/leyline-deps` (the runner's tests), `crates/leyline-cli/tests/live.rs`

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces, in the deps crate: `pub fn stop_runs()`. After it, a run of the indexer
  that is waited for is killed and waited, and is not remembered as a failure, as a
  run ended by a signal is not; its export and scratch directories are removed as
  after any run; and a wait for a tree's lock ends. The wait for the lock asks again
  every `POLL` instead of blocking.
- Produces, in the testkit: `pub fn waiting_indexer(dir: &Path, indexes: &[(&str, Vec<u8>)]) -> PathBuf`
  (`#[cfg(unix)]`, beside `fake_indexer`): as `fake_indexer`, but it writes its process
  id to `DIR/pid` and waits, asking every 50 milliseconds, until `DIR/go` exists.
- Produces, in `live/reach.rs`: the thread that has the indexer run. It begins after
  the first answer. For the HEAD it finds, it makes an answer with the reach
  (`answer::make(.., true)`), which runs the indexer when nothing is stored; on
  success the reach is `in` for that commit, on failure `failed` with the reason. It
  then asks the answering thread for an answer. If HEAD has moved since it began, it
  runs again for the new one; a run is never cut short for that.
- The answering thread asks for the reach (`with_reach`) exactly when the reach is `in`
  for the commit HEAD names; otherwise it answers without and the message's `reach`
  is `working` or `failed`.
- The interrupt calls `stop_runs()`.

- [ ] **Step 1: Write the tests.** In the deps crate: a run stopped by `stop_runs`
  ends within a second, leaves no export or scratch directory, and the next ask runs
  the indexer again. In `tests/live.rs`, in a `#[cfg(unix)]` module, with a package
  and its index as `tests/city.rs`'s `reach` module makes them:
  - `the_answer_comes_first_and_the_reach_after`: with `waiting_indexer`: the state is
    `following` with `reach: "working"` and `/answer` equals `city --json` without
    `--deps`; an edit meanwhile is answered, still without the reach; after `go`, the
    reach is `in` and `/answer` equals `city --deps --json` with the same stand-in.
  - `a_reach_that_cannot_be_had_is_said_and_tried_at_the_next_commit`: with
    `failing_indexer`: `reach: "failed"`, `reason` is the first line of the stderr of
    `city --deps` without `leyline: `; answers equal `city --json`; after a commit the
    indexer is run again.
  - `a_commit_during_a_run_waits_for_it`: a commit while the indexer waits: after `go`
    the stand-in has run twice, and `/answer` equals `city --deps --json`.
  - `an_interrupt_during_a_run_leaves_nothing`: interrupted while the indexer waits:
    exit code 0 within 5 seconds; no `export-*` or `scratch-*` under the dependency
    directory; no process has the id in `DIR/pid`.
  - `the_store_in_the_folder_gives_no_loop`: as Task 2's last test, with the reach in.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the tests and the gates, then commit.**
  Subject: `city --watch --deps: the reach is worked out beside the answers`

### Task 4: The page draws a second description in place

**Files:**
- Modify: `crates/leyline-city/src/page.html`, `crates/leyline-city/src/page.rs`
- Test: `crates/leyline-city/tests/page_script.js`, `crates/leyline-city/tests/page_script.rs`,
  `crates/leyline-city/tests/page.rs`

**Interfaces:**
- Produces, on `window.leylineCity`:
  - `give(description)`: draws `description` in place of the one the page holds.
  - `arrived()`: `{ added: [..], gone: [..], changed: [..] }`, each a sorted list of
    addresses, comparing the blocks and buildings drawn present (not the outlines of
    what was removed, moved or carried) in the description before the last `give` with
    those after it: `added` are addresses only after, `gone` only before, `changed` in
    both with another `kind` or `shape`. So a definition removed is `gone` though its
    outline is drawn, and a removal undone is `added`. All empty before any `give`.
  - `view()`: `{ k, ox, oy, fitted }`, the view in force.
- The script's text of the page, the template in `page.html`, holds one new line that
  is exactly `/*LIVE*/`, inside the script's function and after everything `give`
  needs. `page(description)` removes that line. The embedded description may be
  `null`: the page then draws an empty map and an empty panel until `give`.
- What `give` keeps: the view, unless the page is fitted (it was never moved, or the
  reader last asked for the whole map), in which case it stays fitted to the whole
  map; the panel's width; the list's scroll; and what is chosen, by address. A page
  that held no description is fitted to the first one it is given, whatever was done
  to the empty page. When the chosen address is no longer on the map, nothing is
  chosen and the panel shows the fixed label `no longer on the map` after the address;
  while the label stands the address is still what the reader chose, and a later
  `give` that holds it chooses it again.
- `give` leaves nothing of the description before it: no thing, list entry, sentence
  or note, and no listener twice.

- [ ] **Step 1: Write the steps and tests.** New steps in `page_script.js`, each
  reported and asserted in `page_script.rs` against values computed in Rust from the
  two descriptions:
  - `give_keeps_the_place`: after a zoom, a choice and a wider panel, `give` of a
    second description that still holds the chosen address: `view()`,
    `selected()` and `panelWidth()` are as before, and the panel shows the second
    description's code for it.
  - `give_says_what_arrived`: `arrived()` equals the three lists computed in Rust,
    for a second description that adds a definition, removes one and edits one.
  - `give_clears_a_choice_that_is_gone`: `selected()` is `null` and the label is
    shown.
  - `give_twice_adds_nothing_twice`: after two `give`s, the list holds as many entries
    as the description has changes, the notes as many as its notes, and one wheel
    step changes `view().k` by one step's factor.
  - `give_of_the_same_changes_nothing`: `arrived()` is three empty lists and `view()`
    is unchanged.
  - `a_page_with_no_description_takes_one`: the template with `null`: nothing is
    drawn; after `give`, `drawn()` equals what a page made with that description
    reports.
  - `a_never_moved_page_stays_fitted`: `give` of a description of another size:
    `view().fitted` is true and the whole map is in view.
  In `tests/page.rs`: `page(description)` holds no line `/*LIVE*/`; the existing
  tests are unchanged, with the new label added where the page's own words are
  listed.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** Everything computed from the description moves behind one
  function that `give` and the first drawing both call. Every existing step of the
  page-script test passes unchanged.
- [ ] **Step 4: Run the tests and the gates, then commit.**
  Subject: `city: the page draws a second description in place`

### Task 5: The live page

**Files:**
- Create: `crates/leyline-city/src/live.js`
- Modify: `crates/leyline-city/src/page.rs`, `crates/leyline-city/src/lib.rs`. The
  template `page.html` does not change: the element for the live state is made by
  `live.js` (call 1: the written page may change only in its script), as the first
  child of the panel's header, holding one line for the state's label and one for
  the reach's, with no new rule of style.
- Modify: `crates/leyline-cli/src/live/serve.rs`
- Test: `crates/leyline-city/tests/page_script.js`, `page_script.rs`, `page.rs`;
  `crates/leyline-cli/tests/live.rs`

**Interfaces:**
- Consumes: Task 1's server contract, Task 4's `give`.
- Produces: `pub fn live_page() -> String` in the city crate: the template with `null`
  for the description and the text of `live.js` in place of the `/*LIVE*/` line. The
  server gives it for `GET /`.
- `live.js` opens `new EventSource("events" + location.search)`. For each message it
  writes the labels below into the live element; when the message's `number` is not
  the one the page holds, it fetches `"answer" + location.search`, parses the text,
  calls `give`, and holds the number of the `Leyline-Answer` header. One fetch at a
  time; a message that names a later number while one is under way is fetched after.
  When the stream fails, it writes the last label below; a later message replaces it.
  A fetch that fails changes nothing on the page and is tried again at the next
  message that names a number the page does not hold.
- The page never says it is current when it is not. While the last message names a
  number the page does not hold, a state of `following` or `working` is said as
  `a newer answer is being worked out` (as `working out the first answer` while the
  page holds none), and the reach's label stays as it was; the labels are written
  again when a fetch ends, well or not.
- The fixed labels:
  - `working out the first answer`
  - `following the folder`
  - `a newer answer is being worked out`
  - `the last answer could not be made: ` and the message's `error`
  - `no longer following: the command has stopped`
  - beside the state, with `--deps`: `what the edits reach is shown`;
    `what the edits reach is being worked out`;
    `what the edits reach could not be had: ` and the message's `reason`.

- [ ] **Step 1: Write the steps and tests.** In `page_script.js`, stand-ins for
  `EventSource`, `fetch` and `location`, driven by the step. Steps, asserted in
  `page_script.rs`:
  - `live_first`: before any message, and after a `first` message: the first label,
    nothing drawn.
  - `live_takes_an_answer`: a `following` message with number 1: one fetch of
    `answer` with the page's own query; after it resolves, `drawn()` is the
    description's and the label is the second.
  - `live_fetches_once_at_a_time`: messages for 2 and 3 while 2 is fetched: two
    fetches in all, and the page ends on 3.
  - `live_says_working_failed_and_reach`: each state and each reach value gives its
    label; an `error` or `reason` holding `<b>` is shown as text.
  - `live_says_stopped`: the stream fails: the last label; a message after it: that
    message's label.
  - `live_code_is_text`: a description whose code holds the text that closes a
    `script` element and U+2028 arrives through the fetch and is in the panel as
    text.
  In `tests/page.rs`: `live_page()` names no origin (the list the file's page is held
  to, less `fetch(`), every `fetch(` and `EventSource(` is followed by a string
  literal that begins `"answer"` or `"events"`, and it holds `null` where the
  description goes; `page(description)` holds neither `EventSource` nor `fetch(`.
  In `tests/live.rs`: the body of `GET /` holds `EventSource(` and no description.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the tests and the gates, then commit.**
  Subject: `city --watch: the page follows the stream and says what state it is in`

### Task 6: Real repositories, the times, and the documents

**Files:**
- Create: `crates/leyline-cli/tests/live_corpus.rs`
- Modify: `docs/json.md`, `README.md`
- Modify: `crates/leyline-cli/src/live/follow.rs` (`QUIET`, only if the measurement
  says so)

**Interfaces:**
- Consumes: everything above.
- Produces: ignored tests, each working in a clone of a corpus that the test makes in
  its own temporary directory, with its store there, and each printing its figures:
  - `live_follows_httpx`: the fixed sequence of judgment 1 on real files of
    `target/corpora/httpx` (a body edited, a definition added, one removed, a file
    renamed, a commit made): after each, `/answer` equals `city --json`. Prints
    `save to answer: N ms` for each.
  - `live_times_on_django`: the first answer with nothing stored, then one edited
    definition five times. Prints `first answer: N s` and the five times.
  - `live_left_running`: an edit every 3 seconds for `LEYLINE_LIVE_MINUTES` minutes
    (2 when not set); prints the memory the command holds at the start and the end,
    as the `ps` program gives it (`#[cfg(unix)]`).
  - `live_reach_on_httpx`: with `--deps` and the real indexer: the answer without the
    reach equals `city --json`, the one after equals `city --deps --json`. The
    controller runs this one; the builder does not.
- `docs/json.md`: `--watch [PATH]` and `--port` in the `city` heading, and a part
  "Watching" after "The notes": what is watched, when an answer is made, the server's
  contract and the message, the states and labels, what is refused, the interrupt.
  `README.md`: after the paragraph on `city`, one on `--watch`; the sentence that the
  page "needs no server and no network" stays true of the written page and says so.

- [ ] **Step 1: Write the four tests.** Run the first three; the controller runs the
  fourth.
- [ ] **Step 2: Measure the quiet time.** With `live_follows_httpx`, try 100, 200 and
  400 milliseconds: the time from a save to the answer and the number of answers for
  a fifty-file burst. Keep 200 unless another is better on both; say which in the
  report.
- [ ] **Step 3: Write the documents.**
- [ ] **Step 4: Run the gates, then commit.**
  Subject: `city --watch: real repositories, the times, and the reference`

## After the tasks, by the controller

- A release build of every target read for warnings.
- `live_reach_on_httpx` and `live_times_on_django` with and without `--deps`, with the
  machine's load read before and after; `live_left_running` for an hour.
- The byte comparison of the binary from before the branch with the head's, over the
  70 command lines: stdout, stderr, exit codes, the four stores and the four
  `city.json` the same; `city.html` differs only in its script (call 1).
- The live page opened in a real browser against httpx: an edit arrives, the place is
  kept, the states are said.
- The outcome, with the figures of judgments 7 and 8, and judgment 10 put to the owner.
