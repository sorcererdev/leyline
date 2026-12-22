# Meeting the monorepo's rules, part 2: three operating systems. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> to implement this plan task by task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The gates and every test pass on Linux, macOS and Windows in CI, the code that
asks the operating system lives in one crate, and the dependency half and `setup` work
on Windows.

**Architecture:** A new crate, `sorcerer-leyline-platform`, holds every question put to
the operating system; the monorepo's check refuses such code anywhere else. The shell
scripts that stand in for programs in tests become one Rust program in the testkit that
does what a small file beside it says. CI runs on the three systems from the first task,
so every later task has a Windows result to answer to.

**Tech stack:** Rust 1.98.1 (pinned), cargo, GitHub Actions hosted runners
(`ubuntu-latest`, `macos-latest`, `windows-latest`), `dunce` and `windows-sys` from
crates.io, `libc` (already a dependency).

**Spec:** `docs/design/2026-12-20-monorepo-rules-part2-three-systems.md`

## Global constraints

- **No answer moves on Linux or macOS.** Not one byte of any command's output, and no
  expected text in a test changes except where this plan names it.
- **No test is weakened.** A test keeps every assertion it has. A test that cannot run
  on a system asks the platform crate, prints `not run on this system: <why>` and
  returns; each such test is added, by name and system, to the list at the end of this
  plan in the same commit.
- **What a machine merely lacks is not "cannot".** A missing right to make a symbolic
  link, or a missing tool, makes a test say it did not run, and makes it fail when
  `LEYLINE_REQUIRE_TOOLS=1`.
- **The platform crate answers needs, not "which system".** It has no function that
  says which operating system this is. A caller never branches on the system.
- **The check's forms** appear nowhere under `crates/` outside
  `crates/leyline-platform/`: `cfg(…)`, `cfg!(…)`, `cfg_attr(…)` naming `unix`,
  `windows` or `target_os`; `std::os::`; `os::unix`, `os::windows`; `.canonicalize(`;
  `"HOME"`; `process_group`; `Command::new("kill"`.
- Every function of the platform crate says in its comment what it answers on Unix and
  on Windows. Where the monorepo's platform folder has the same need, the name and the
  behaviour are the monorepo's (the builder is handed copies of its files to read).
- The existing gates hold at every commit: `cargo fmt --all --check`;
  `cargo clippy --offline --workspace --all-targets -- -D warnings`;
  `scripts/check-language-neutral.sh`; `scripts/check-mod-rs.sh`;
  `LEYLINE_REQUIRE_TOOLS=1 cargo test --offline --workspace --no-fail-fast`.
  No function is longer than 100 lines.
- No language name in any file under `crates/*/src` except the lang crate's
  `registry.rs`.
- A builder runs no installer, no `npm`, no `npx`, never `leyline setup`, nothing on the
  network, and never the real indexer. New crates from crates.io are named in this plan;
  any other needs the owner's word.
- A builder never pushes and never uses `git stash`, `git reset`, `git clean`,
  `git rebase` or a checkout of another branch. Cargo runs with
  `CARGO_TARGET_DIR=<the main checkout>/target`.
- Every commit ends with the owner's `Signed-off-by` line, then the co-author line, both
  written by hand.
- No personal name and no home path in any committed file.
- **Windows is seen only in CI.** After each task marked "CI round", the one who runs
  the build pushes `three-systems`, waits for the run and reads it. What fails on a
  system goes back to that task's builder with the log lines. A Windows fix is proven by
  the run, not locally.

## Review focus

Each line has its test in the task named.

1. A program on `PATH` that exists under two extensions on Windows (`x.exe` and
   `x.cmd`): the first of `PATHEXT`'s order is found, as the system would run it.
   (Task 3.)
2. Stopping a run whose program started a child of its own: the child is gone too, on
   every system. (Task 5.)
3. A path the user gives through a symbolic link or with `..`: answers name files as
   they did before `canonical` replaced the standard call. (Task 2.)
4. A stand-in asked its version while its folder is being removed, or run when the
   file that says what it does is missing: it fails with a message, it does not hang.
   (Task 6.)
5. A commit that holds a name Windows cannot hold, read on Windows by a command that
   exports nothing (`defs`, `changed`, `city`): answered as on Unix, the name escaped.
   (Task 11.)

## File structure

- `crates/leyline-platform/` (new): `src/lib.rs` (modules only), `src/paths.rs`,
  `src/dirs.rs`, `src/files.rs`, `src/process.rs`, `src/testing.rs`.
- `scripts/check-platform.sh` (new): the monorepo's check, the folder changed.
- `.gitattributes` (new).
- `crates/leyline-testkit/src/bin/leyline-stand-in.rs` (new), `build.rs` (new),
  `src/stand_in.rs` (new): the program, how it is built, and the functions that write
  an instance of it.
- `.github/workflows/ci.yml`: `check` on three systems; a new job `deps-real`.
- Every file the check names today (44) changes; the list is the check's own output.

---

### Task 1: Line endings, and CI on three systems

**Files:**
- Create: `.gitattributes`
- Modify: `.github/workflows/ci.yml`
- Modify: `crates/leyline-cli/src/rename/write.rs` (three tests' expected keys),
  `crates/leyline-history/tests/folder.rs`
  (`the_excludes_file_of_the_repository_configuration_applies`)

**Interfaces:**
- Produces: a `check` job that later tasks keep green on Linux and macOS and make green
  on Windows.

- [ ] **Step 1:** `.gitattributes` holds `* text=auto eol=lf` under a comment saying
  why (the tests compare files of the repository byte for byte).
- [ ] **Step 2:** In `ci.yml`, `check` gains
  `strategy: { fail-fast: false, matrix: { os: [ubuntu-latest, macos-latest, windows-latest] } }`,
  `runs-on: ${{ matrix.os }}`, `defaults: { run: { shell: bash } }` and
  `continue-on-error: ${{ matrix.os == 'windows-latest' }}` with a comment that Task 14
  removes it. ruff is installed with `pipx install ruff==0.15.4` on each. ormolu
  0.9.0.0 comes from the release's `ormolu-x86_64-linux.zip`,
  `ormolu-aarch64-darwin.zip` or `ormolu-x86_64-windows.zip` by `runner.os` and
  `runner.arch`, unpacked into a folder added to `GITHUB_PATH`; `ormolu --version` is
  run. The three scripts run only where `runner.os == 'Linux'`. `corpus` is not touched.
- [ ] **Step 3:** The three tests of `rename/write.rs` that compare a map of files
  (`every_file_is_written`, `a_failed_move_puts_the_files_back`,
  `a_failed_first_move_says_nothing_was_written`) build their keys with `/` whatever
  the system: the helper that lists the files joins the path's parts with `/`.
- [ ] **Step 4:** `the_excludes_file_of_the_repository_configuration_applies` writes the
  path into the configuration file as git reads it: inside double quotes, each `\` and
  `"` escaped.
- [ ] **Step 5:** The gates pass locally. Commit.
- [ ] **Step 6 (CI round):** Expected: Linux and macOS green; Windows shows 9 failing
  tests (the 13 of the spike less these four) and clippy's five unused helpers in
  `crates/leyline-cli/tests/folder.rs`.

### Task 2: The platform crate: paths and the user's folders

**Files:**
- Create: `crates/leyline-platform/Cargo.toml`, `src/lib.rs`, `src/paths.rs`,
  `src/dirs.rs`; `scripts/check-platform.sh`
- Modify: `crates/leyline-history/src/repo.rs`, `src/folder.rs`;
  `crates/leyline-deps/src/home.rs`; `crates/leyline-cli/src/defs.rs`, `src/main.rs`;
  the `Cargo.toml` of each crate that now depends on the platform crate

**Interfaces:**
- Produces, in `sorcerer_leyline_platform`:
  - `paths::canonical(path: &Path) -> io::Result<PathBuf>`: `dunce::canonicalize`.
  - `dirs::user_cache_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>`:
    on macOS `Library/Caches` under home; elsewhere on Unix `XDG_CACHE_HOME` when
    absolute, else `.cache` under home; on Windows `%LOCALAPPDATA%` when absolute. A
    variable that is unset, empty or relative tells nothing.
  - `dirs::user_home(env: …) -> Option<PathBuf>`: `HOME` when set, not empty and
    absolute; on Windows, failing that, `%USERPROFILE%`.
  - `dirs::git_config_home(env: …) -> Option<PathBuf>`: where git looks for its own
    files on every system: `XDG_CONFIG_HOME` when set and not empty, else `.config`
    under `user_home`. (Not named `user_config_dir`: the monorepo's function of that
    name answers `%APPDATA%` on Windows, which is not where git looks.)
  - `user_cache_dir`'s comment says where it differs from the monorepo's function of
    the same name: on macOS, which the design keeps as it is until part 4.
- New dependency: `dunce = "1"` (platform crate only).

- [ ] **Step 1: The failing tests,** in the platform crate. `canonical` of a path
  through a link and of one with `..` equals the standard answer on Unix; on Windows
  (gated inside the crate) its answer does not start with `\\?\`. `user_cache_dir`,
  `user_home` and `git_config_home`, each with a table of environments: every row of
  `home.rs`'s existing tests, plus on Windows `LOCALAPPDATA` set, unset and relative,
  and `USERPROFILE` without `HOME`.
- [ ] **Step 2:** The crate, taking the workspace's lints and licence. `lib.rs` holds
  `pub mod` lines only.
- [ ] **Step 3:** Each of the 8 `.canonicalize(` calls in code becomes
  `paths::canonical`. `home.rs`'s `home` keeps its signature and its `LEYLINE_HOME`
  rule and takes the rest from `user_cache_dir`. `repo.rs`'s global ignore file comes
  from `git_config_home`, joined with `git/ignore`.
- [ ] **Step 4:** `scripts/check-platform.sh`: the monorepo's script with
  `$adapter = "crates/leyline-platform/"`, its comment rewritten for Leyline. It is not
  yet a gate. Run it; record in the commit message how many lines it refuses (201
  before this task).
- [ ] **Step 5:** The gates and the whole suite pass: 2,129 passed and 66 ignored
  without the tools, plus this task's tests. Commit.

### Task 3: The platform crate: files, links and names

**Files:**
- Create: `crates/leyline-platform/src/files.rs`
- Modify: `crates/leyline-cli/src/rename/write.rs`;
  `crates/leyline-history/src/folder.rs`, `src/repo.rs`, its `Cargo.toml` (`libc`
  leaves); `crates/leyline-deps/src/runner.rs` (`is_executable`, `on_path`, `link`)

**Interfaces:**
- Produces, in `files`:
  - `create_new_private(path: &Path) -> io::Result<File>`: write, `create_new`; mode
    `0600` on Unix; on Windows no more than the folder gives.
  - `create_new_plain(path: &Path) -> io::Result<File>`: the same with mode `0644`.
  - `open_no_link(path: &Path) -> io::Result<File>` and
    `refused_link(e: &io::Error) -> bool`: a link at the last component is refused and
    never read through, on both systems.
  - `is_executable(path: &Path) -> bool`: a regular file with an executable bit; on
    Windows a regular file whose extension is one of `PATHEXT`'s.
  - `program_on(dir: &Path, name: &str) -> Option<PathBuf>`: the file `dir` holds for
    the program `name` that can be run: `name` itself on Unix; on Windows `name` with
    each extension of `PATHEXT` in its order (when `PATHEXT` is unset: `.COM;.EXE;.BAT;.CMD`).
  - `os_str_of(bytes: &[u8]) -> Option<&OsStr>`: any bytes on Unix; on Windows only
    UTF-8.
  - `link_helper(target: &Path, at: &Path) -> io::Result<PathBuf>`: a symbolic link on
    Unix. On Windows it answers an error this task's caller turns into today's
    message; Task 9 gives it a body.
- New dependencies of the platform crate: `libc = "0.2"` on Unix, `windows-sys` on
  Windows (the builder picks the features it uses).

- [ ] **Step 1: The failing tests,** in the platform crate, each on every system unless
  it says otherwise: a private file is created and a second `create_new_private` of the
  same path fails; `open_no_link` reads a file, and refuses a link to a file with an
  error `refused_link` knows (the test makes the link with `testing::link_to` and says
  it did not run where the machine may not make one); `is_executable` and `program_on`
  with a folder holding `x` and, on Windows, `x.cmd` and `x.exe` under a given
  `PATHEXT` (the first of its order wins: Review focus 1); `os_str_of` of `b"a\xff"` is
  `Some` on Unix and `None` on Windows.
- [ ] **Step 2:** `files.rs`, and `testing::link_to(target: &Path, link: &Path) -> io::Result<()>`
  in a new `src/testing.rs` (`#[doc(hidden)] pub mod testing`), as the monorepo's
  `link_to`.
- [ ] **Step 3:** The call sites. `write.rs`'s `created` uses `create_new_private`.
  `folder.rs` uses `open_no_link` and `refused_link`. `repo.rs`'s name from bytes uses
  `os_str_of`, and its `write_new` uses `create_new_plain`. `runner.rs` uses
  `is_executable`, looks for a program in each `PATH` folder with `program_on`, and
  links helpers with `link_helper`. Every gated twin (`#[cfg(not(unix))]`) goes.
- [ ] **Step 4:** The gates and the whole suite pass, with the same counts plus this
  task's tests. `scripts/check-platform.sh` refuses no line in any `src` folder except
  the two `cfg!(unix)` refusals (`runner.rs`, `setup.rs`), which Task 9 removes, and the
  gated tests inside `src`. Commit.
- [ ] **Step 5 (CI round).**

### Task 4: Tests of the history and lang crates, and of rename's writer

**Files:**
- Modify: `crates/leyline-history/tests/folder.rs`, `repo.rs`, `index_tree.rs`,
  `walk.rs`, `folder_commit.rs`; `crates/leyline-lang/tests/extract_rust.rs`,
  `tests/corpus/rust/impls.rs`, `tests/corpus/rust/defs.rs`;
  `crates/leyline-cli/src/rename/write.rs` (its tests);
  `crates/leyline-platform/src/testing.rs`

**Interfaces:**
- Produces, in `testing` (each `#[doc(hidden)]`, each saying what it does per system):
  `folder_named_not_utf8(parent: &Path) -> Option<PathBuf>`;
  `set_mode(path: &Path, mode: u32) -> io::Result<()>` and
  `mode_of(path: &Path) -> io::Result<Option<u32>>` (`None` where files have no mode);
  `forbid_listing`, `allow_listing`, `forbid_writing`, `allow_writing`
  `(dir: &Path) -> io::Result<()>`; `can_hold_name(dir: &Path, name: &str) -> bool`
  (tries it and removes it); `user_home_vars(home: &Path) -> Vec<(&'static str, OsString)>`,
  the variables that make `home` the user's home for a child.

- [ ] **Step 1:** In the five history test files and in the tests of `write.rs` every
  gate goes and every refused form
  is replaced by a `testing` or `paths` call. A test that needs a link calls
  `testing::link_to` and follows the rule for what a machine lacks. A test that needs a
  mode returns early where `mode_of` answers `None`. A child's `"HOME"` comes from
  `user_home_vars`.
- [ ] **Step 2:** The Rust samples that name a system. In `extract_rust.rs` (lines
  455-531 today) and `corpus/rust/impls.rs`, `#[cfg(unix)]` and `#[cfg(windows)]`
  become `#[cfg(feature = "slash")]` and `#[cfg(feature = "backslash")]`: the samples
  stay two definitions gated differently, which is what they test. In
  `corpus/rust/defs.rs` the two `.canonicalize()` calls become `.to_path_buf()`. If a
  recorded hash or count depends on either file, stop and report it instead of
  changing the record.
- [ ] **Step 3:** The gates pass. On macOS the files pass with the counts they have
  today: history's `folder.rs` 36, `repo.rs` 21, `index_tree.rs` 12, `walk.rs` 17,
  `folder_commit.rs` 7; `extract_rust.rs` 24; `write.rs` 12. The check refuses nothing
  in the history and lang crates, nor in `write.rs`. Commit.
- [ ] **Step 4 (CI round).**

### Task 5: Starting a program so that stopping it stops all it started

**Files:**
- Create: `crates/leyline-platform/src/process.rs`
- Modify: `crates/leyline-deps/src/runner.rs`, `src/setup.rs` (where a child is started
  and killed)

**Interfaces:**
- Produces, in `process`, as the monorepo's:
  - `start(command: Command) -> io::Result<Running>`: the program starts in a group of
    its own (a process group on Unix, a job object on Windows).
  - `Running::{take_stdin, take_stdout, take_stderr, try_wait, id, stop, stop_group}`;
    `stop_group` ends everything the program started and waits for the program.
  - `ended_by_signal(status: ExitStatus) -> bool`: never on Windows.
  - `base_environment(env: &dyn Fn(&str) -> Option<OsString>) -> Vec<(OsString, OsString)>`:
    what a program needs in its environment to start at all, taken from `env`: nothing
    on Unix; on Windows `SystemRoot` when set. Task 9 adds to it only what a failing
    run shows.
  - `testing::is_running(pid: u32) -> bool`.

- [ ] **Step 1: The failing test** (Review focus 2), in the platform crate, on every
  system: a program that starts a child of its own and waits is started with `start`;
  after `stop_group` neither runs (`is_running`). The program is the test binary
  itself run again with an argument, so that no shell is needed.
- [ ] **Step 2:** `process.rs`.
- [ ] **Step 3:** The runner and `setup` start their programs with `start` and stop
  them with `stop_group` where they call `child.kill()` today; `by_signal` becomes
  `ended_by_signal`; the isolated child's environment is `PATH` plus
  `base_environment`.
- [ ] **Step 4:** The gates and the suite pass. `stop.rs`, the runner's "slow" tests and
  `live.rs`'s tests of an interrupt during a run pass unchanged: an interrupt still
  stops the indexer. Commit.
- [ ] **Step 5 (CI round).**

### Task 6: The stand-in program

**Files:**
- Create: `crates/leyline-testkit/build.rs`,
  `crates/leyline-testkit/src/bin/leyline-stand-in.rs`,
  `crates/leyline-testkit/src/stand_in.rs`
- Modify: `crates/leyline-testkit/src/lib.rs` (the four indexers), its `Cargo.toml`

**Interfaces:**
- Produces, in the testkit:
  - `StandIn::new(dir: &Path, name: &str) -> StandIn`, steps added in order, then
    `.write() -> PathBuf`: copies the built program to `dir/name` with the system's
    extension for a program, writes beside it the file that says what it does, and
    gives the program's path.
  - The steps, each a method. Text arguments may hold `{cwd}` and `{cwd_parent}`, which
    the program replaces when it runs.
    - `version(text)`: when any argument is `--version`, print `text` and end with 0.
      `version_first(text)`: the same when the first argument is.
    - `log(file)`: append the line `run`.
    - `copy_index(dir)`: to the path after `--output`, copy `dir/<key>.scip`; the key
      as the testkit's comment on `fake_indexer` says today (`.fake-index.pyi`,
      `.fake-index-when.pyi`, `.fake-index-edited.pyi`). `copy_index_plain(dir)`: the
      first of the three only. `copy_file(file)`, `write_output(bytes)`,
      `copy_argument(from, to)` (by position).
    - `fail_if_listed(list_file, why)`, `fail_while(file)`, `fail_then(file)`: the
      rules of `picky_indexer` and of `then_indexer`, printing the two lines
      `  currentFilepath: '<path>',` and `  error: <why>`, and ending with 1.
    - `if_exists(path, steps)`, `unless_exists(path, steps)`.
    - `stderr(text)`, `stdout(text)`, `stderr_file(file)`, `stderr_repeat(text, times)`,
      `both_repeat(out, err, times)`, `exit(code)`, `sleep_ms(n)`.
    - `end_as_by_a_signal()`: on Unix the program kills itself with `SIGKILL`.
    - `write_pid(file)`: written to `file.part`, then renamed. `wait_for(file, asks,
      watch_parent)`: asks every 50 ms; ends with 1 when the folder of `file` is gone,
      when `watch_parent` and the parent is gone, or after `asks`.
    - `record_arguments(file)`, `record_cwd(file)`, `record_environment(file)`,
      `record_listing(dir, file)`, `record_exists(path, file)`, `copy_tree(to)`,
      `touch(file)`.
    - `run_other(program)`: run it with the same arguments and end as it ends.
    - `write_stand_in(at, other: &StandIn)`: make the folders, and write the other
      stand-in there (for the installer). `read_line_or(text, code)`.
    - `drop_own_right_to_run()`: for the one test that needs it (Task 7).
  - `helper_program(dir: &Path) -> PathBuf`: a stand-in that does nothing, for the
    places that pass `/bin/sh` as `LEYLINE_NODE` today.
  - `fake_indexer`, `waiting_indexer`, `picky_indexer`, `failing_indexer`: the same
    signatures and promises, no gate, built on `StandIn`.
- A later task that meets a script no step covers adds the step here, with its test.

- [ ] **Step 1:** `build.rs` compiles `src/bin/leyline-stand-in.rs` with the compiler
  cargo names (`RUSTC`), for cargo's `TARGET`, into `OUT_DIR`, and passes the path on
  with `cargo:rustc-env`. The file uses the standard library only. It is also the
  testkit's binary target, so fmt and clippy read it.
- [ ] **Step 2: The failing tests,** in the testkit, one for each step above, each
  running a written stand-in and looking at what it printed, wrote and returned. Among
  them (Review focus 4): a stand-in whose file is missing ends with a message on its
  error output and a code that is not 0; `wait_for` ends with 1 within a second of its
  folder being removed.
- [ ] **Step 3:** The program and `stand_in.rs`. The form of the file is the builder's;
  it is private to the testkit.
- [ ] **Step 4:** The four indexers on `StandIn`. Their callers do not change.
- [ ] **Step 5:** The gates and the whole suite pass with the counts of before plus
  this task's tests: every test that used the four shell stand-ins passes on the Rust
  one. Commit.
- [ ] **Step 6 (CI round):** the testkit's own tests pass on Windows.

### Task 7: Tests of the dependency crate

**Files:**
- Modify: `crates/leyline-deps/tests/runner.rs`, `tree.rs`, `stop.rs`, `through.rs`
  (and `tests/common/` as needed)

- [ ] **Step 1:** Every script becomes a `StandIn`; every `/bin/sh` passed as a helper
  becomes `helper_program`; every gate and refused form goes, by a `testing` call.
  `runner.rs`'s test of the child's environment (`record_environment`) expects `PATH`
  and what `process::base_environment` gives, and nothing else; its `ls $PATH` becomes
  `record_listing`.
- [ ] **Step 2:** Tests that return early, each added to the list: those that need a
  run ended by a signal (`killed`, `noisy-killed`, `quiet-killed`: 4 tests), where
  `ended_by_signal` can never answer yes; `unstartable` where files have no mode.
- [ ] **Step 3:** On macOS the four files pass with the counts they have today:
  `runner.rs` 47, `tree.rs` 65, `stop.rs` 1, `through.rs` 26. The gates pass. Commit.

Windows is expected to fail here until Task 9: the runner still refuses there.

### Task 8: Tests of the CLI that use stand-ins

**Files:**
- Modify: `crates/leyline-cli/tests/common/stand_ins.rs`, `common/history.rs`,
  `deps.rs`, `folder.rs`, `folder_reach.rs`, `folder_questions.rs`, `questions.rs`,
  `cli.rs`, `history.rs`, `city.rs`

- [ ] **Step 1:** As Task 7, Step 1. The expected texts that hold `/bin/sh`
  (`node: found at /bin/sh`, six places in `deps.rs`) are built from the helper's path
  instead. The test of a standard output that cannot be written
  (`a_stdout_that_cannot_be_written_is_an_error`) takes its output from a new
  `testing::unwritable_stdout() -> Option<Stdio>`.
- [ ] **Step 2:** The five helpers of `folder.rs` that clippy called unused on Windows
  are used again, since their tests exist there now.
- [ ] **Step 3:** On macOS each file passes with the count it has today: `deps.rs` 53,
  `folder.rs` 27, `folder_reach.rs` 52, `folder_questions.rs` 36, `questions.rs` 35,
  `cli.rs` 57, `history.rs` 57, `city.rs` 31. The gates pass. Commit.

### Task 9: The dependency half on Windows

**Files:**
- Modify: `crates/leyline-deps/src/runner.rs`, `crates/leyline-platform/src/files.rs`,
  `src/process.rs`; tests in `crates/leyline-deps/tests/runner.rs`

**Interfaces:**
- Produces: `files::link_helper` on Windows (a hard link, or a command file naming the
  helper by its full path: the builder's choice, always the same way);
  `testing::front_as_npm_writes(target: &Path, dir: &Path, name: &str) -> io::Result<PathBuf>`,
  the small file npm puts in front of a program on this system.

- [ ] **Step 1: The failing tests,** on every system: an indexer reached through
  `front_as_npm_writes` in front of a stand-in is found on `PATH` by its bare name, is
  asked its version and gives an index; stopped while it waits, neither the front nor
  the stand-in runs after.
- [ ] **Step 2:** The refusal `running an indexer isolated needs a unix system` goes.
  The runner runs a `.cmd` as the system runs it.
- [ ] **Step 3:** The gates and the suite pass on macOS. Commit.
- [ ] **Step 4 (CI round, expected more than once):** the dependency crate's tests and
  the CLI's `deps.rs` pass on Windows. Each failure is diagnosed from the log before a
  change is made.

### Task 10: `setup` on Windows, and its tests

**Files:**
- Modify: `crates/leyline-deps/src/setup.rs`, `crates/leyline-deps/tests/setup.rs`,
  `crates/leyline-cli/src/setup.rs`, `src/doctor.rs` as needed

- [ ] **Step 1:** `tests/setup.rs`: the installers and the indexers they write become
  `StandIn`s (`write_stand_in`, `read_line_or`, `both_repeat`); gates and refused forms
  go.
- [ ] **Step 2:** `setup` no longer refuses on Windows. The installer and the installed
  program are found with `files::program_on` (so `npm` finds `npm.cmd`, and
  `node_modules/.bin/scip-python` finds its `.cmd`).
- [ ] **Step 3:** The gates and the suite pass on macOS with `setup.rs`'s 21 tests.
  Commit.
- [ ] **Step 4 (CI round).**

### Task 11: Hostile file names

**Files:**
- Modify: `crates/leyline-testkit/src/lib.rs`; `crates/leyline-cli/tests/cli.rs`,
  `history.rs`, `city.rs`, `rules.rs`; `crates/leyline-history/src/repo.rs` (the export)

- [ ] **Step 1:** The testkit's `git` passes `-c core.protectNTFS=false -c
  core.protectHFS=false`, so a commit built in the index may carry any name.
- [ ] **Step 2:** The six tests (`a_name_that_could_break_the_page`,
  `control_characters_cannot_reach_the_terminal_from_show_or_stderr`,
  `control_characters_in_paths_cannot_forge_rows_or_reach_the_terminal`,
  `a_hostile_file_name_is_escaped_in_human_output_and_exact_in_json`,
  `diff_escapes_a_hostile_file_name`, `awkward_paths`): what each asserts about
  history is asserted from a commit built in the index, on every system (Review focus
  5). What needs the file on disk runs where `testing::can_hold_name` says yes, and is
  listed otherwise. No assertion is dropped on Unix.
- [ ] **Step 3: A failing test, then the code:** an export of a commit that holds a
  name the system cannot hold, or one `files::os_str_of` refuses, fails with a message
  that names the file (lossily where it must), and does not panic. Two tests: the
  function that makes the message, given a name, on every system; and the export
  itself where `testing::can_hold_name` says the system refuses the name. The second
  is listed for Unix, which refuses no name a commit can carry.
- [ ] **Step 4:** The gates and the suite pass on macOS. Commit.
- [ ] **Step 5 (CI round).**

### Task 12: `rename`'s tests and the corpus tests

**Files:**
- Modify: `crates/leyline-cli/tests/rename.rs`, `common/corpora.rs`, every
  `*_corpus.rs`; `crates/leyline-platform/src/testing.rs`

**Interfaces:**
- Produces, in `testing`: `start_in_group(command: &mut Command) -> io::Result<Child>`
  and `stop_group_of(child: &mut Child)`, for the test that ends a test runner and all
  it started.

- [ ] **Step 1:** Gates and refused forms go from the files above. Tests of modes kept
  by `rename` return early where `mode_of` answers `None`, and are listed. The corpus
  tests stay `#[ignore]`; they now exist on every system.
- [ ] **Step 2:** On macOS `rename.rs` passes with its 115 tests, and every step of
  CI's `corpus` job passes when run locally. The gates pass. Commit.
- [ ] **Step 3 (CI round).**

### Task 13: The live command's tests, and `city --watch` on Windows

**Files:**
- Modify: `crates/leyline-cli/tests/live.rs`, `common/watching.rs`;
  `crates/leyline-cli/src/live/` as the diagnosis says;
  `crates/leyline-platform/src/testing.rs`

**Interfaces:**
- Produces, in `testing`: `interruptible(command: &mut Command)`, then
  `interrupt(child: &Child) -> io::Result<()>` and `terminate(child: &Child) -> io::Result<()>`
  (the interrupt and the request to end that a terminal or a supervisor sends);
  `limit_open_files(command: &mut Command, n: u64) -> bool` (`false` where a process
  has no such limit to lower).

- [ ] **Step 1:** Gates and refused forms go from the two files. `heedless` and
  `holding` become `StandIn`s. `watch_with_open_files` returns early where
  `limit_open_files` answers `false`, and is listed.
- [ ] **Step 2 (CI round, evidence first):** for the three tests that fail on Windows
  (`staging_is_not_a_change`, `the_engine_s_own_writes_give_no_answer`,
  `writes_where_the_engine_does_not_look_give_no_answer`), a temporary commit makes the
  command print each event it hears and whether it counted, to its error output, and
  the tests print that output when they fail. The run is read. The temporary commit is
  reverted before any fix.
- [ ] **Step 3:** The cause is written into the commit message of the fix. If Windows'
  backend cannot be made to answer as the others, stop: the choice is the owner's.
- [ ] **Step 4: Two new tests, on every system:** a file another program holds open
  for writing is read again after the quiet time and is not an error; a store is made
  again while the command runs.
- [ ] **Step 5:** The gates and the suite pass on macOS; `live.rs` has 53 tests: the 51
  it had (not 50, as first counted) and the two new ones. Commit.
- [ ] **Step 6 (CI round, expected more than once).**

### Task 14: The gate, the real indexer on each system, and the documents

**Files:**
- Modify: `.github/workflows/ci.yml`, `README.md`, `docs/json.md`,
  `docs/decisions.md`

- [ ] **Step 1:** `scripts/check-platform.sh` refuses nothing. It joins `check` (Linux
  only) and the list of gates in the README.
- [ ] **Step 2:** `continue-on-error` leaves `check`. The job runs `cargo fmt --all
  --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test
  --workspace` with `LEYLINE_REQUIRE_TOOLS=1` on the three systems.
- [ ] **Step 3:** A new job `deps-real` on `macos-latest` and `windows-latest`: the
  pinned toolchain, ruff, `scripts/fetch-corpora.sh` with the corpora's cache,
  `cargo build --release --workspace --all-targets` (its log is read for warnings),
  `leyline setup`, `leyline doctor`, then
  `cargo test --release -p sorcerer-leyline --test deps_corpus -- --ignored --nocapture`
  with `LEYLINE_REQUIRE_TOOLS=1` and no `LEYLINE_SCIP_PYTHON`, so that setup's copy is
  the one used. Its timeout is set after the first run, at three times what it took.
- [ ] **Step 4:** The documents say what is true on Windows: where the user's folder
  is on each system; that a working folder is read as its bytes are, so a checkout
  that converts line endings shows every converted file as changed in formatting; that
  tests which make links need the right to. `docs/decisions.md` gains a section for
  this part, which records for part 4 that the monorepo's `user_cache_dir` answers
  another place on macOS.
- [ ] **Step 5 (CI round):** `check` green on three; `deps-real` green on two; the
  pinned counts of the demonstration are the same numbers on Linux, macOS and Windows;
  as many tests exist on Windows as on Linux, and each that returned early is on the
  list below.

---

## Around the tasks

The one who runs the build does these; no builder does.

- **Before Task 1:** on the development machine, with its load read, the times the
  suite reports for the history of httpx and of Django, the dependency half on httpx,
  and a save to the page. They are the "before" of the design's proof 6.
- **After Task 14:** the same times again, the release build read for warnings, every
  step of CI's `corpus` job run locally, the whole-branch review, and the outcome
  document, `docs/plans/2026-12-20-monorepo-rules-part2-three-systems-outcome.md`.
- Merging into `main` and pushing `main` wait for the owner's word.

## Tests that return early, by system

Filled in by the tasks. Each line: the test, the system, and what the system can never
do.

- `export_writes_regular_files_only` (history, `tests/repo.rs`): Windows; files have no
  mode, so the check that no exported file is executable does not run. Every other
  assertion runs.
- `a_path_that_is_not_utf8_is_counted` (history, `tests/folder.rs`): Windows and macOS;
  the file system keeps no file name that is not UTF-8.
- `a_non_utf8_path_is_skipped_and_counted` (history, `tests/index_tree.rs`): Windows (a
  path must be UTF-8); macOS only if git refuses the path, which the git of the
  development machine does not (Task 14's run: the test ran there in full).
- `a_temporary_file_takes_the_files_mode_and_never_an_existing_name` (CLI,
  `rename/write.rs`): Windows; files have no mode, so the mode taken is not checked. The
  rest runs.
- `a_temporary_file_is_made_for_its_owner_alone` (CLI, `rename/write.rs`): Windows; files
  have no mode, so the owner's rights are not checked. The rest runs.
- `a_temporary_file_that_cannot_be_written_leaves_none` (CLI, `rename/write.rs`): Windows;
  a folder cannot be closed to writing there.
- `a_mode_is_set_and_read_where_files_have_one` (platform, `testing.rs`): Windows; files
  have no mode, so the mode read back is not checked.
- `a_folder_cannot_be_listed_after_forbid_listing_and_can_after_allow_listing`
  (platform, `testing.rs`): Windows; listing rights are in access lists, which
  `forbid_listing` does not touch.
- `a_folder_cannot_be_written_in_after_forbid_writing` (platform, `testing.rs`): Windows;
  a folder cannot be closed to writing there.
- `a_folder_named_not_utf8_is_made_or_not_offered` (platform, `testing.rs`): macOS and
  Windows; the file system keeps no folder name that is not UTF-8.
- `a_program_ended_by_a_signal_says_so_where_the_system_has_signals` (platform,
  `process.rs`): Windows; the system has no signals, so a stopped program ends with an
  exit code and `ended_by_signal` is checked only to be `false`.
- `end_as_by_a_signal_ends_the_program_as_a_signal_would` (testkit, `tests/stand_in.rs`):
  Windows; the system has no signals, so the stand-in ends with 1 and that is checked
  instead.
- `drop_own_right_to_run_takes_the_right_from_its_own_copy_alone` (testkit,
  `tests/stand_in.rs`): Windows; files have no mode, so the modes are not checked. The
  step runs and the stand-in's output is checked.
- `a_signal_sent_to_a_program_ends_it_where_the_system_can_send_one` (platform,
  `process.rs`): Windows; a signal cannot be sent to one process there.
- `a_terminate_during_a_run_stops_the_indexer_and_its_child` and
  `a_hangup_during_a_run_stops_the_indexer_and_its_child` (CLI, `tests/deps.rs`):
  Windows; a terminate or hangup signal cannot be sent to one process there. The tests
  ask `send_signal` and say so through `cannot_here`. `tests/deps.rs` runs on every
  system since its stand-ins moved (Task 8).
  (`an_interrupt_during_a_run_stops_the_indexer_and_its_child` and
  `an_interrupt_during_setup_stops_the_installer_and_its_child` were here until the fix
  wave after the final review: they now interrupt through `testing::interrupt`, which
  Windows can send, and run on every system.
  `a_second_interrupt_at_once_leaves_no_indexer`, in `tests/live.rs`, was here until
  Task 13 for the same reason.)
- `a_hangup_ignored_at_start_stays_ignored_during_a_run` (CLI, `tests/deps.rs`): Windows;
  a program cannot start with a signal ignored there. The test asks `ignored_at_start`
  and says so through `cannot_here`.
- `a_run_ended_by_a_signal_says_so` (deps, `tests/runner.rs`): Windows; the system has
  no signals, so no run is ended by one. A probe stand-in decides it
  (`common::a_signal_can_end_a_program`); a probe that ends any other way fails the test.
- `a_signalled_run_is_not_remembered` and
  `a_failing_run_with_no_error_output_removes_the_file` (deps, `tests/tree.rs`): Windows;
  the system has no signals, so no run is ended by one. Decided by the same probe.
- `a_run_that_could_not_be_started_is_not_remembered` (deps, `tests/tree.rs`): Windows;
  files have no mode, so a program cannot take away its own right to run. It returns
  after the first run, before its assertions.
- `a_damaged_setup_copy_is_skipped` (deps, `tests/runner.rs`): Windows; files have no
  mode, so a copy cannot lose its right to run and that part does not run. The parts with
  a directory, and with a file that is not a program, where the program should be run
  first, on every system.
- `a_damaged_copy_is_replaced` (deps, `tests/setup.rs`): Windows; files have no mode, so
  the copy's program cannot lose its right to run and that part does not run. The parts
  before and after it run, among them a file that is not a program at the program's
  place.
- `write_stand_in_writes_in_a_folder_whose_name_is_not_text` (testkit,
  `tests/stand_in.rs`): macOS and Windows; it returns where `folder_named_not_utf8`
  answers `None`, which it does on both (on Linux it makes the folder, and a failure to
  run there fails the test).
- `doctor_reports_the_setup_copy_and_the_helpers` (CLI, `tests/deps.rs`): Windows; files
  have no mode, so the setup copy cannot lose its right to run and the part that checks
  `doctor` on such a copy does not run. The parts before and after it run.
- `a_hostile_file_name_is_escaped_in_human_output_and_exact_in_json` and
  `diff_escapes_a_hostile_file_name` (CLI, `tests/history.rs`),
  `a_name_that_could_break_the_page` (CLI, `tests/city.rs`) and `awkward_paths` (CLI,
  `tests/rules.rs`): Windows; the file system cannot hold the names (a line break, `<`
  and `>`, a tab), so the half that makes the commit from files on disk does not run.
  The half that makes the same commit in git's index, and asserts all the same, runs on
  every system.
- `an_export_names_a_file_this_system_cannot_hold` (history, `tests/repo.rs`): the half
  with a name of a line break, Linux and macOS, where the file system holds that name;
  the half with a name that is not UTF-8, Linux and macOS, where such a name is a path.
  The half with a name too long for the file system (1,003 bytes) runs on every system
  (it would say it did not run only on a file system that holds such a name).
- `a_file_keeps_its_mode` (CLI, `tests/rename.rs`): Windows; files have no mode, so the
  modes the rename keeps are not checked. The rename and the bytes it writes are checked
  on every system.
- `a_planted_interpreter_is_not_run` (CLI, `tests/deps_corpus.rs`, ignored): Windows;
  it plants shell scripts named `python3` and `python` and makes them programs by their
  mode, which files do not have there: it asks `mode_of` after planting and returns
  before the commit. That reason is narrower than the property: on Windows a planted
  `python.exe` or `python.cmd` is a program by its name alone, and this test plants
  neither. What `cmd.exe` does with a bare name in the tree is covered on every system
  by `a_program_the_tree_holds_is_never_run_for_a_helper`; what a real indexer's node
  does there is not proven (node may look in the current folder for a bare name, and
  whether it reads `NoDefaultCurrentDirectoryInExePath` cannot be checked here). It
  cannot be run today: the pinned indexer does not start on Windows, and `deps-real`
  runs this file on macOS only. An unproven security property on Windows.
- `many_directories_are_followed_with_few_open_files` (CLI, `tests/live.rs`): Windows; a
  process has no limit on open files to lower. It asks `limit_open_files` (through
  `watch_with_open_files`) and says so through `cannot_here`.
- `a_reading_that_failed_leaves_it_listening` (CLI, `tests/live.rs`): Windows; files have
  no mode, so a file cannot be closed to reading by its mode. It asks `mode_of` after
  `set_mode` and returns before the file is moved into the tree.
- `sigterm_during_a_run_leaves_nothing` (CLI, `tests/live.rs`): Windows; a program cannot
  be asked to end short of being killed. `testing::terminate` answers `Unsupported`, and
  the test says so through `cannot_here`. It reaches that return on Windows since the
  waiting stand-in's path carries the system's extension for a program (Task 13); before,
  it failed waiting for the indexer to begin.
- `a_folder_that_can_no_longer_be_listed_counts` (CLI, `src/live/source.rs`): Windows;
  listing rights are in access lists, which `forbid_listing` does not touch. It gives the
  right back and returns before its assertion.
- `a_program_asked_to_end_ends_where_the_system_can_ask` (platform, `testing.rs`):
  Windows; as above. It checks that nothing was sent: the child still runs.
- `the_limit_on_open_files_holds_where_a_process_has_one` (platform, `testing.rs`):
  Windows; a process has no limit on open files to lower.
- `the_load_average_is_said_where_the_system_keeps_one` (platform, `testing.rs`): Windows;
  the system keeps no load average.
- `whole_an_ordinary_repository_has_one_watch` (CLI, `src/live/source.rs`): Linux; the
  watching backend there (inotify) does not hear a whole tree from one watch but watches
  each directory apart. It asks `Hearing::of_backend()` and says so through
  `cannot_here` (Task 14's fix round; before, it returned with a plain line).
- `a_name_stored_decomposed_is_the_path_git_has` (CLI, `tests/folder.rs`): where the file
  system does not keep a decomposed name that the composed one also opens: Linux and
  Windows, whose file systems keep a name as given and do not fold the two forms. It runs
  in full on macOS.
- `a_name_differing_in_case_is_the_path_git_has` (CLI, `tests/folder.rs`) and
  `a_working_directory_named_in_other_letter_case_is_followed` (CLI, `tests/live.rs`):
  on a file system that keeps names apart by letter case: the hosted Linux runner's. They
  run in full on macOS and Windows, whose usual file systems fold letter case. (The second
  also returns, by chance, where the temporary folder's name has no lower-case letter.)
- `case_only_rename` (CLI, `tests/rules.rs`): where git or the file system refuses
  `git mv -f util.py Util.py`, a rename that differs by letter case alone, or cannot hold
  the new name beside the old. On the hosted runners it runs in full on all three
  systems: the check job's lists of early returns name it on none (the run of the final
  review's head). On Linux, whose file system keeps letter case apart, the rename is an
  ordinary one (Task 14's second fix round; before, it returned with a plain line).

Calls of `cannot_here` that return early on none of the three systems (checked in Task
14, so that every call in the workspace is accounted for here):

- `a_program_cannot_write_to_the_unwritable_stdout` (platform, `testing.rs`) and
  `a_stdout_that_cannot_be_written_is_an_error` (CLI, `tests/cli.rs`): they return where
  `unwritable_stdout` answers `None`, which it does on none of the three.
- `an_interrupt_during_a_run_leaves_nothing` (CLI, `tests/live.rs`) shares its helper
  with `sigterm_during_a_run_leaves_nothing`; the interrupt is sent on every system, so
  it never returns early.
- `cannot_here_only_prints` (platform, `testing.rs`) is the test of `cannot_here`
  itself: it prints `a_test: not run on this system: files have no mode here` on every
  system and returns nothing early. That line is in every run's list of tests that
  returned early, and stands for no test.
