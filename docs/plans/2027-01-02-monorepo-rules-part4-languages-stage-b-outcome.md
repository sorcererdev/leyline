# Meeting the monorepo's rules, part 4, languages from the core, stage B: outcome

2 January 2027. The design is `docs/design/2026-12-31-monorepo-rules-part4-languages.md`
("Stage B: the platform functions"), the plan
`docs/plans/2027-01-02-monorepo-rules-part4-languages-stage-b.md`. The owner approved the
plan on 2 January 2027 without its trial of the core's program start, so task 4 was not
built. Built on the branch `languages` by a builder for each of tasks 1, 2, 3 and 5, each
reviewed; then a review of the whole branch, one round of fixes, and a review of those. The
branch was pushed at `8390346` and CI read there once. `main` had not moved from the base
(`2440b4f`), so there was nothing to take in. The commit that adds this document changes
documents only and is not pushed.

## What changed

1. **Two functions are the core's.** `paths::canonical` and
   `paths::set_directory_modified` were the same code in Leyline and in the monorepo's
   core (`sorcerer-core` 0.17.1). Leyline's copies are deleted; the platform crate hands
   the core's on with a `pub use`, under its own names. No caller changed.
2. **The place of the user's cache folder is the core's.** `dirs::user_cache_dir` keeps
   its signature. It passes to the core's function each of `XDG_CACHE_HOME`, `HOME` and
   `LOCALAPPDATA` that is set, not empty, an absolute path and UTF-8, and answers what the
   core answers. Leyline's three own functions for the place are deleted.
3. **On macOS the user's folder moves.** It was `~/Library/Caches/leyline`. It is
   `$XDG_CACHE_HOME/leyline` when that variable is an absolute path, else
   `~/.cache/leyline`, as on Linux. This is where `setup` installs an indexer and where
   `doctor` and every command look for it. `LEYLINE_HOME` still names the folder outright
   and takes any path.
4. **A value that is not UTF-8 tells nothing for the cache folder.** Before, such a value
   gave a folder on the system that read its variable. The core takes text only.
5. **On Windows the data folder reads `LOCALAPPDATA` itself.** It used to call the
   function for the cache folder. So the data folder is unchanged on every system.
6. **A test holds what `Running::try_wait` promises.** A program that exits while a child
   it started runs on is seen to have ended, with its own exit code. No test held this.
   It is one of the two things the core's program start does not do on Windows.
7. **The platform crate depends on the core.** `crates/leyline-platform/Cargo.toml` names
   `sorcerer-core` at exactly 0.17.1 and no longer names `dunce`. `sorcerer_core` is named
   in two files of the crate, `paths.rs` and `dirs.rs`.
8. **The documents.** `README.md` (the user's folder on each system; what a Mac that ran
   `setup` before does), `docs/json.md` (when `doctor`'s `setup` is `null`),
   `docs/decisions.md` (a section dated 2 January 2027), `docs/layers.md` and
   `scripts/layered-crates.txt` (what of the platform crate is the core's).

## What did not change

- No file under `crates/*/src` outside the platform crate, but one comment in
  `crates/leyline-deps/src/adapters/home.rs`. No caller of the platform crate.
- `process::start` with `Running`, `files.rs`, `process/signals.rs`, `stand_in_needs.rs`,
  the home, data and git configuration folders, and every test helper but the one that
  names the cache variables.
- Every answer of the program. Both recordings equal the base's byte for byte (below):
  the recordings name the user's folder with `LEYLINE_HOME`, so the move shows in none.
- `Cargo.lock`: no package is added, removed or changed. One line changes: in the
  platform crate's own list, `dunce` gives way to `sorcerer-core` (which brings `dunce`).
- No public name is added or removed, and no signature changes.
- Windows and Linux, but for the not-UTF-8 rule: the place of the folder is the same.

## What a user must do

On a Mac that ran `setup` before: run `setup` once more. `doctor` says the indexer is not
installed and names the new folder; a command that needs the indexer says to run `leyline
setup`. Nothing reads, moves or removes `~/Library/Caches/leyline`; it can be removed by
hand. One quiet case: if another `scip-python` is on `PATH`, commands use that one until
`setup` is run, as on a new machine; `doctor` shows which is used.

## Where the result differs from the design and the plan

1. **Three of the design's four things are taken, not four.** The design named
   `process::start` with `Running` too, with CI on Windows as the proof, and said that if
   Leyline's tests did not hold on the core's code the function stays Leyline's. The owner
   dropped the trial on 2 January 2027 on what was read of the core's code, so nothing
   ran: `start` stays Leyline's on reading alone. The two differences read are under
   "What rests on reading".
2. **`user_cache_dir` is not deleted.** The design said Leyline's own copies are deleted.
   The function stays as a few lines that filter what reaches the core, because the core
   takes an empty or a relative value and Leyline's rule is that such a value tells
   nothing (the plan's call 2).
3. **The macOS folder is not always `.cache/leyline` under the home.** The design said
   so. The core reads `XDG_CACHE_HOME` first on every Unix system, so a Mac that sets it
   gets that folder (the plan's call 4).
4. **`docs/json.md` changed.** The plan's task 5 named four documents. The review of the
   whole branch found this fifth, which the change had made false on macOS.
5. **The platform crate's line in `scripts/layered-crates.txt`** does not say what the
   core would need for the crate to go, as the design asked; it says part is the core's
   and the rest waits. The list is in this document.
6. **CI was read at `8390346`,** one commit before the branch's head: the head adds this
   document alone.
7. **The run with a developer's own `XDG_CACHE_HOME`** (the plan's proof 6) was made at
   `91a27a0`, before the round of fixes. That round changed comments, documents and one
   row of a table test, none of which reads the environment.

## How it was proven

The base is `main` at `2440b4f`: the suite was 2,882 passed, 0 failed, 79 ignored.

1. **The suite** at `8390346`, run by the one who ran the build after the ten crates were
   cleaned and compiled in this worktree: **2,884 passed, 0 failed, 79 ignored**, no
   warning. Every test of the base passes. Two tests are added:
   - `the_old_folder_on_a_mac_is_not_the_users_folder_and_is_left_alone`
     (`crates/leyline-deps/tests/runner.rs`): with only a home given, the user's folder is
     not under `Library`, and a file put in the old folder is still there afterwards;
   - `a_program_that_ends_while_its_child_runs_is_seen_to_have_ended` (the platform
     crate's `process.rs`): `try_wait` answers the program's exit code 3 while its child
     still runs. Its builder ran it twenty times in a row, and showed that it fails when
     the program waits for its child first.

   The tables of `dirs.rs` gained rows inside tests that were there: the cache folder's
   table now runs on macOS as on Linux, with rows for a home that is not UTF-8 (alone, and
   beside a good `XDG_CACHE_HOME`) and for an `XDG_CACHE_HOME` that is not UTF-8 beside a
   good home, and the Windows table a row for a `LOCALAPPDATA` that is not UTF-8. The five
   tests of `paths.rs` are
   kept and now hold the core's two functions to what Leyline promised of its own.
2. **Both recordings equal the base's, byte for byte.** `scripts/record-answers.sh` on the
   release program built at `8390346`: 306 entries (936 files) without the indexer, 347
   entries (1,061 files) with the real one. `diff -r` against the reference recordings,
   made one document commit before the base, prints nothing for either: every answer,
   every exit status, the `city` answers and the pages.
3. **The release build of the workspace, all targets,** after the ten crates were cleaned:
   no warning.
4. **The checks:** `cargo fmt --all --check`, clippy on all targets with `-D warnings`,
   and the five scripts (language names, `mod.rs`, platform code, the layers and the
   layer check's own test): all pass.
5. **`Cargo.lock` against the base:** no package added, removed or changed.
6. **A developer's own `XDG_CACHE_HOME`.** The whole suite once more (at `91a27a0`) with
   `XDG_CACHE_HOME` naming a new, empty folder: 2,884 passed, 0 failed, 79 ignored, and the
   folder was empty afterwards. `~/.cache/leyline`, the core's grammar cache and the old
   macOS folder were absent before and after. No test reads or writes a developer's
   cache folder: every run of the program in a test names `LEYLINE_HOME`, or removes it
   together with every variable the cache folder is read from. The review of the whole
   branch found the same by reading.
7. **Speed** (below): unchanged.
8. **CI at `8390346`** (one run, read once when it ended): all six jobs passed — `check`
   on Linux, macOS and Windows, `deps-real` on macOS and Windows, `corpus`. It is the
   only compile and run of the lines gated for Windows and for Linux. On macOS the job
   that runs `setup` for real printed `installing scip-python 0.6.8 into` the folder
   `.cache/leyline/indexers/python/scip-python-0.6.8` under the runner's home; `doctor`
   then found that copy "installed by setup", and the dependency half's tests on httpx
   ran with it. `Library/Caches/leyline` is named nowhere in that job's log.

Before CI, the lines no run on the development machine compiles were read twice as their
compilers would read them, warnings included: by the reviewer of each task and by the
reviewer of the whole branch.

## Speed

httpx, `city 0.27.0 0.28.1 --deps --json` with the real indexer, on the development
machine: the base's release program, the new one, the base's again. The load was 6.5 to
7.4 throughout, not quiet, which is why the base is run on both sides; the machine did not
sleep during it.

| | base | new | base again |
|---|---|---|---|
| first run, empty store | 35.058 s | 35.272 s | 35.240 s |
| filled store, three runs | 1.142 / 1.131 / 1.157 s | 1.194 / 1.170 / 1.166 s | 1.160 / 1.148 / 1.159 s |

The new program's middle run is within three in a hundred of the base's two, far inside a
tenth. The answer is 2,980,436 bytes in every run and equal to the base's byte for byte.
Nothing on this path changed but the function that names the user's folder. Speed on
Linux and Windows was not measured.

## What rests on reading and not on a run

- **That the core's `start` would not serve on Windows.** Read in the core's source as
  published and in `process-wrap` 10.0.2, which it is built on; nothing was run.
  - The core's start sets the creation flags to "suspended" alone. Leyline's sets
    "suspended" and "new console process group". Both replace whatever flags the command
    carried. So under the core's the program does not lead a console group of its own: a
    Ctrl-C at the console, or a Ctrl-Break sent to the caller's group, reaches it.
  - The core's `try_wait` answers "still running" while any process is left in the job,
    also after the program itself has exited, and its wait for the job has no limit.
    Leyline's answers the program's own exit and waits five seconds at most for the job.
  - On Unix the core's `stop_group` signals the group also after the program has been
    waited for, when the group's id may name another program's group. Leyline's sends
    nothing then.
- **What Windows does with Ctrl-C for a new console group** is Windows' documented
  behaviour, as Leyline's comments state it. No code read shows it.
- **The Windows side of the new `try_wait` test** was compiled and run by CI alone.

## Known limits

1. **`setup`'s message gives an untrue reason in one rare case.** With no folder to
   install into it says "cannot tell where to install, as HOME is unset or not absolute;
   set LEYLINE_HOME to a folder." For a home that is set, absolute and not UTF-8 the
   reason is wrong; the advice is right. The message is outside the platform crate, which
   this stage was not to leave, and two tests pin its words.
2. **The new `try_wait` test fails slowly.** Against a `try_wait` that answers for the
   whole job it fails after about 60 seconds, when the child ends by itself, with a clear
   message; it does not fail at once.
3. **On Unix a test part that fails between starting its child and writing the two ids**
   leaves that child running for up to 60 seconds. The older tests of the file share
   this. It cannot be closed safely: once the program has been waited for, its group's id
   may name another group.
4. **The test of the old macOS folder bites on macOS only.** On Windows it checks one
   thing less, and on Linux it passed before the change. Its second half, that the old
   folder is left alone, passes by construction: the function touches no file.
5. **Product code builds the core's `MapEnv`,** which the core documents as made for
   tests. The plan named it. At the move the filter belongs in the core, or the core's
   function should take what Leyline has.
6. **One comment line in the test module of `process.rs` is 130 characters long,** and
   three lines of the new section of `docs/decisions.md` are longer than their
   neighbours. The round of fixes left them; nothing checks the width of a comment.

## The platform crate against the core's platform module

For the move. Made by reading both sides on 2 January 2027: Leyline's crate at this
branch, the core as published (`sorcerer-core` 0.17.1) with `process-wrap` 10.0.2. Every
public item of the crate is one row; a struct is one row and each of its public methods
one more. The crate has 72: the core's already, 2; the core has it, the same, 7; the core
has it and differs, 11; the core lacks it, 52.

In the tables `L/` is `crates/leyline-platform/src/`, `C/` is the core's
`src/adapters/platform/`, `CE/` is the core's `src/`, and `PW/` is `process-wrap`'s `src/`,
each under `~/.cargo/registry/src/*/`.

### paths.rs

| Leyline's item (with its signature) | What it does | The core | Notes |
|---|---|---|---|
| `pub use sorcerer_core::adapters::platform::paths::canonical` — `fn canonical(path: &Path) -> io::Result<PathBuf>` (`L/paths.rs:11`) | The absolute path with links and `..` resolved, without Windows' `\\?\` prefix where it can be left out. | **the core's already** | `C/paths.rs:12`, `dunce::canonicalize`. |
| `pub use …::set_directory_modified` — `fn set_directory_modified(dir: &Path, time: SystemTime) -> io::Result<()>` (`L/paths.rs:11`) | Sets a folder's modification time. | **the core's already** | `C/paths.rs:72`; on Windows opens with `FILE_FLAG_BACKUP_SEMANTICS` and `FILE_WRITE_ATTRIBUTES`. |

### dirs.rs

| Leyline's item (with its signature) | What it does | The core | Notes |
|---|---|---|---|
| `pub fn user_home(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>` (`L/dirs.rs:20`) | The home folder: `HOME` when set and not empty; on Windows else `USERPROFILE`; not checked for being absolute. | **lacks it** | The core has no home function. Its `user_cache_dir` and `user_config_dir` read `HOME` inside `xdg_or_home` (`C/dirs.rs:50`, private), and never `USERPROFILE`. |
| `pub fn user_cache_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>` (`L/dirs.rs:46`) | The cache folder, computed by the core's function from the variables that are set, not empty, UTF-8 and absolute. | **has it, differs** | Core: `pub fn user_cache_dir(env: &dyn Env) -> Option<PathBuf>` (`C/dirs.rs:30`). Signature: the core takes its `Env` trait (`CE/ports/env.rs:6`, `var` answers `Option<String>`), Leyline a closure answering `Option<OsString>`. Folder rules are the same (Unix including macOS: `XDG_CACHE_HOME`, else `HOME/.cache`; Windows: `LOCALAPPDATA`). Behaviour differs in filtering: the core takes a value as the `Env` gives it, so a relative `XDG_CACHE_HOME`, `HOME` or `LOCALAPPDATA` is answered (relative), where Leyline skips it (and on Unix falls back from a relative `XDG_CACHE_HOME` to `HOME`). Empty values: `SystemEnv::var` drops them (`CE/adapters/env.rs:14`), but `MapEnv::var` does not (`CE/adapters/env.rs:53-55`), so through a `MapEnv` an empty `XDG_CACHE_HOME` answers `""`, despite the trait's doc (`CE/ports/env.rs:7`). Non-UTF-8: both tell nothing. Leyline's function is already the core's answer behind a filter; the filter (absolute, not empty) is what the core lacks. |
| `pub fn user_data_dir(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>` (`L/dirs.rs:70`) | The folder for data that cannot be rebuilt: macOS `HOME/Library/Application Support`; other Unix `XDG_DATA_HOME`, else `HOME/.local/share`; Windows `LOCALAPPDATA`; each only when absolute. | **lacks it** | The core has only cache and config (`C/dirs.rs:30`, `:41`). `user_config_dir` is a different folder on every system (`XDG_CONFIG_HOME`/`.config`, `APPDATA`) and does not serve. |
| `pub fn git_config_home(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf>` (`L/dirs.rs:104`) | Where git looks for its own files: `XDG_CONFIG_HOME` when set and not empty, else `.config` under `user_home`, on every system. | **has it, differs** | Core: `pub fn user_config_dir(env: &dyn Env) -> Option<PathBuf>` (`C/dirs.rs:41`). Unix: the same rule (`XDG_CONFIG_HOME`, else `HOME/.config`, neither checked for being absolute) for UTF-8 values; differs in that the core drops a non-UTF-8 value (Leyline keeps it as an `OsString`) and, through a `MapEnv`, answers an empty value. Windows: different folder: the core answers `APPDATA`; Leyline answers `XDG_CONFIG_HOME`, else `HOME/.config`, else `USERPROFILE/.config`, because git does not read `APPDATA`. Signature differs as for `user_cache_dir`. |

### files.rs

Nothing in the core's platform module opens, creates or inspects files beyond `canonical`, `set_directory_modified` and `names_ignore_case`, so every row here is **lacks it**.

| Leyline's item (with its signature) | What it does | The core | Notes |
|---|---|---|---|
| `pub fn create_new_private(path: &Path) -> io::Result<File>` (`L/files.rs:18`) | A new file for writing, failing when anything (a link included) is at the path; mode `0600` on Unix. | **lacks it** | |
| `pub fn create_new_plain(path: &Path) -> io::Result<File>` (`L/files.rs:30`) | The same with mode `0644` less the umask on Unix. | **lacks it** | |
| `pub fn create_private_directory(dir: &Path) -> io::Result<()>` (`L/files.rs:54`) | Makes one folder, mode `0700` on Unix, failing when anything is there. | **lacks it** | |
| `pub fn identity_of(path: &Path) -> Option<u128>` (`L/files.rs:80`) | A number that survives a rename and no copy: inode and birth time on Unix, file index and creation time on Windows. | **lacks it** | |
| `pub fn sync_directory(dir: &Path) -> io::Result<()>` (`L/files.rs:125`) | Flushes a folder's names to disk on Unix; does nothing on Windows. | **lacks it** | |
| `pub fn open_no_link(path: &Path) -> io::Result<File>` (`L/files.rs:156`) | Opens for reading, refusing a last component that is a link (`O_NOFOLLOW` on Unix; reparse-point checks and a same-file check on Windows). | **lacks it** | |
| `pub fn refused_link(e: &io::Error) -> bool` (`L/files.rs:167`) | Whether an error is `open_no_link`'s refusal (`ELOOP` on Unix, its own `RefusedLink` on Windows). | **lacks it** | |
| `pub fn held_by_another_program(e: &io::Error) -> bool` (`L/files.rs:183`) | Whether an error is Windows' sharing or lock violation (32, 33); always false on Unix. | **lacks it** | |
| `pub fn is_executable(path: &Path) -> bool` (`L/files.rs:274`) | A regular file with an execute bit on Unix; a regular file ending in a `PATHEXT` extension on Windows. | **lacks it** | `Env::which` (`CE/ports/env.rs:12`, `SystemEnv` uses the `which` crate) searches `PATH` and is outside the platform module; it does not judge one given path. |
| `pub fn program_on(dir: &Path, name: &str) -> Option<PathBuf>` (`L/files.rs:292`) | The program file named `name` in one folder, with `PATHEXT` extensions on Windows, spelled as the folder spells it. | **lacks it** | `Env::which` searches all of `PATH`, not one folder, and gives no control of case or of which folder; it does not serve. |
| `pub fn os_str_of(bytes: &[u8]) -> Option<&OsStr>` (`L/files.rs:405`) | Bytes as a file name: any bytes on Unix, only UTF-8 on Windows. | **lacks it** | |
| `pub fn keeps_name(name: &OsStr) -> bool` (`L/files.rs:435`) | Whether the system keeps a name as written: always on Unix; on Windows not for a trailing dot or space, a `:`, a reserved device name, or non-text. | **lacks it** | The core's `canonical` handles such names inside `dunce` but exposes no test of a name. |
| `pub fn link_helper(target: &Path, at: &Path) -> io::Result<PathBuf>` (`L/files.rs:515`) | Puts a way to run `target` at `at`: a symlink on Unix; a `.cmd` file on Windows (refusing a non-ASCII path); answers what it made. | **lacks it** | The core's `paths::link_to` (`C/paths.rs:49`, `#[doc(hidden)]`, for tests) makes a symlink on both systems; on Windows that needs a right an ordinary user lacks, it answers no path, and it writes no command file. |

### process.rs (and process/signals.rs)

| Leyline's item (with its signature) | What it does | The core | Notes |
|---|---|---|---|
| `pub struct Running` (`L/process.rs:14`), derives `Debug`, private fields `child: Child`, `group: group::Group`, `ended: Option<ExitStatus>` | A started program with what it starts in turn. | **has it, differs** | Core `pub struct Running` (`C/process.rs:16`), derives `Debug`, private fields `child: Box<dyn ChildWrapper>`, `ended`. The same public shape; what its methods do differs on Windows (see `start`, `try_wait`, `stop`, `stop_group`). |
| `pub fn start(mut command: Command) -> io::Result<Running>` (`L/process.rs:36`) | Starts the command in a group of its own: a new process group on Unix; on Windows started suspended, put in a new job, resumed, and leading a new console process group. | **has it, differs** | Core `pub fn start(command: Command) -> io::Result<Running>` (`C/process.rs:25`). Unix: the same (`process_group(0)` in both: `L/process.rs:211`, `PW/std/process_group.rs:85`). Windows: the core wraps in `JobObject` (`C/process.rs:41`), whose `pre_spawn` sets the creation flags to `CREATE_SUSPENDED` alone, because the core registers no `CreationFlags` wrapper (`PW/std/job_object.rs:39-50`, `:68-71`; `PW/windows.rs:64-69`). So the program does not lead a new console process group and Ctrl-C is not turned off for it: a Ctrl-C at the console, or a Ctrl-Break sent to the caller's group, reaches it. Leyline sets `CREATE_SUSPENDED | CREATE_NEW_PROCESS_GROUP` (`L/process.rs:282`). Both overwrite any flags the command carried. Both resume by a thread snapshot and end the program when it cannot be put in the job (`L/process.rs:284-288`; `PW/std/job_object.rs:101-115`). The core's job also gets a completion port (`PW/windows.rs:215-234`); neither sets kill-on-close. |
| `Running::take_stdin(&mut self) -> Option<ChildStdin>` (`L/process.rs:50`) | The piped input, once. | **has it, the same** | Core `C/process.rs:46`; both take the inner `std::process::Child`'s field (`PW/std/core.rs:106`, `:241`). |
| `Running::take_stdout(&mut self) -> Option<ChildStdout>` (`L/process.rs:58`) | The piped output, once. | **has it, the same** | Core `C/process.rs:51`, same reading. |
| `Running::take_stderr(&mut self) -> Option<ChildStderr>` (`L/process.rs:66`) | The piped error output, once. | **has it, the same** | Core `C/process.rs:56`, same reading. |
| `Running::try_wait(&mut self) -> io::Result<Option<ExitStatus>>` (`L/process.rs:75`) | The program's exit without waiting, remembered once seen. | **has it, differs** | Core `C/process.rs:62`, same memo. Unix: the same answer (the core's `ProcessGroupChild::try_wait` does `waitpid(-pgid, WNOHANG)`, which reaps only this process's own children in the group, normally the program alone; `PW/std/process_group.rs:185-205`). Windows: the core answers `None` while any process is left in the job, even after the program itself has exited (`PW/std/job_object.rs:182-201`); Leyline answers the program's own exit (`Child::try_wait`). |
| `Running::id(&self) -> u32` (`L/process.rs:86`) | The first process's id. | **has it, the same** | Core `C/process.rs:70`, the inner `Child`'s id. |
| `Running::stop(&mut self)` (`L/process.rs:99`) | Ends the group and waits for the program, unless the program was already seen to end. | **has it, differs** | Core `C/process.rs:80`. Unix: the same (group sent `SIGKILL`, then a wait for the program; the core's wait also reaps any other own child in the group, `PW/std/process_group.rs:169-182`). Windows: the core terminates the job and then waits for the program and then for the job to be empty with no time limit (`PW/std/job_object.rs:164-179`, `wait_on_job(…, None)`, `PW/windows.rs:341-357`); if `TerminateJobObject` fails its error is ignored and the wait may not end. Leyline terminates the job, waits at most 5 seconds for it to be empty (`L/process.rs:360`, `:379-382`), kills the program alone when the job cannot be ended, then waits for the program. |
| `Running::stop_group(&mut self)` (`L/process.rs:120`) | Ends what the program started, also after the program ended; waits for the program if it was running. | **has it, differs** | Core `C/process.rs:97`. Unix: the core sends `SIGKILL` to the group also after the program was waited for (`start_kill` is unconditional, `C/process.rs:98`), when the group id may name another program's group; Leyline sends nothing then (`L/process.rs:221-223`). Windows: after the program ended, the core terminates the job and returns at once without waiting for its processes to go; Leyline terminates it and waits up to 5 seconds. While the program runs, the core's wait for the job is unbounded and has no fallback kill; Leyline's is bounded with a fallback (as for `stop`). |
| `pub fn ended_by_signal(status: ExitStatus) -> bool` (`L/process.rs:138`) | Whether a signal ended the program (always false on Windows). | **lacks it** | |
| `pub fn base_environment(env: &dyn Fn(&str) -> Option<OsString>) -> Vec<(OsString, OsString)>` (`L/process.rs:159`) | The variables a program needs under an emptied environment: none on Unix; on Windows `SystemRoot`, `ComSpec`, `TEMP`, `TMP` from `env`, plus fixed `PATHEXT` and `NoDefaultCurrentDirectoryInExePath=1`. | **lacks it** | |
| `pub fn on_stop_signal(stop: impl FnOnce() + Send + 'static) -> io::Result<()>` (`L/process.rs:192`, body `L/process/signals.rs:143`, `:199`) | Runs `stop` when the program is asked to stop from outside, then ends as such a program ends (Unix: `SIGINT`, `SIGTERM`, `SIGHUP`, `SIGQUIT` re-raised; Windows: console events through `ctrlc`, exit 130); callable once. | **lacks it** | |

### testing.rs (`#[doc(hidden)] pub mod testing`)

| Leyline's item (with its signature) | What it does | The core | Notes |
|---|---|---|---|
| `pub fn link_to(target: &Path, link: &Path) -> io::Result<()>` (`L/testing.rs:16`) | Makes a symbolic link; on Windows a folder link when `target` is a folder, else a file link. | **has it, the same** | Core `paths::link_to` (`C/paths.rs:49`, `#[doc(hidden)]`). Bodies are the same on Unix (`symlink`) and Windows (`target.is_dir()` chooses `symlink_dir` or `symlink_file`), `L/testing.rs:20-32` against `C/paths.rs:53-65`. |
| `pub fn front_as_npm_writes(target: &Path, dir: &Path, name: &str) -> io::Result<PathBuf>` (`L/testing.rs:50`) | npm's shim in front of a program: a symlink on Unix, a `cmd-shim`-like `.cmd` on Windows. | **lacks it** | |
| `pub fn front_as_npm_writes_for_a_script(script: &Path, dir: &Path, name: &str) -> io::Result<PathBuf>` (`L/testing.rs:85`) | npm's shim in front of a `node` script: a symlink on Unix, a `.cmd` that runs `node` on Windows. | **lacks it** | |
| `pub fn not_run(test: &str, why: &str)` (`L/testing.rs:163`) | Prints why a test does not run, or fails when `LEYLINE_REQUIRE_TOOLS` is set. | **lacks it** | Reads a Leyline variable by name; a core version would need its own variable. |
| `pub fn cannot_here(test: &str, why: &str)` (`L/testing.rs:177`) | Prints why a test can never run on this system. | **lacks it** | |
| `pub fn set_mode(path: &Path, mode: u32) -> io::Result<()>` (`L/testing.rs:188`) | Sets permission bits on Unix; does nothing on Windows. | **lacks it** | The core's private `set_listing` (`C/paths.rs:107`) does this for two fixed modes only. |
| `pub fn mode_of(path: &Path) -> io::Result<Option<u32>>` (`L/testing.rs:211`) | The mode on Unix; `None` for an existing path on Windows. | **lacks it** | |
| `pub fn forbid_listing(dir: &Path) -> io::Result<()>` (`L/testing.rs:231`) | Mode `0o000` on Unix; nothing on Windows. | **has it, the same** | Core `paths::forbid_listing` (`C/paths.rs:96`): `set_permissions(from_mode(0o000))` on Unix, `Ok(())` on Windows (`C/paths.rs:106-116`); Leyline reaches the same call through `set_mode`. |
| `pub fn allow_listing(dir: &Path) -> io::Result<()>` (`L/testing.rs:237`) | Mode `0o755` on Unix; nothing on Windows. | **has it, the same** | Core `paths::allow_listing` (`C/paths.rs:102`), same reading. |
| `pub fn forbid_writing(dir: &Path) -> io::Result<()>` (`L/testing.rs:257`) | Mode `0o555` on Unix; an `Unsupported` error on Windows. | **lacks it** | |
| `pub fn allow_writing(dir: &Path) -> io::Result<()>` (`L/testing.rs:263`) | Mode `0o755` on Unix; nothing on Windows. | **lacks it** | |
| `pub fn can_hold_name(dir: &Path, name: &str) -> bool` (`L/testing.rs:285`) | Whether the file system takes a name, by making and removing the file. | **lacks it** | |
| `pub fn folder_named_not_utf8(parent: &Path) -> Option<PathBuf>` (`L/testing.rs:304`) | Makes `parent/\xff` on Linux; `None` on macOS and Windows. | **has it, differs** | Core `paths::folder_named_not_utf8` (`C/paths.rs:154`). macOS and Windows: both `None`. Linux: when the folder cannot be made, the core answers `None` (`create_dir_all(..).ok()?`, `C/paths.rs:162`), which a test cannot tell from the system's limit; Leyline panics saying what failed (`L/testing.rs:312-313`). Other Unix systems (not Linux, not macOS): both `None`. |
| `pub fn name_not_utf8() -> OsString` (`L/testing.rs:329`) | A non-UTF-8 name in memory: bytes `odd-\xff` on Unix, `odd-` and an unpaired surrogate on Windows. | **lacks it** | |
| `pub fn user_home_vars(home: &Path) -> Vec<(&'static str, OsString)>` (`L/testing.rs:354`) | The variables that make `home` a child's home: `HOME` on Unix; `HOME` and `USERPROFILE` on Windows. | **has it, differs** | Core `dirs::user_dir_vars(home: &Path) -> Vec<(&'static str, String)>` (`C/dirs.rs:61`, `#[doc(hidden)]`). It sets all user folders, not the home alone: Unix `HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`; Windows `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`. On Windows it does not set `HOME`, which Leyline's `user_home` reads before `USERPROFILE`, so an inherited `HOME` would still win. Values are lossy `String`s, where Leyline passes the path's `OsString` unchanged. On Unix it also moves the config and cache folders, which a test that wants only the home moved may not want. |
| `pub fn user_cache_vars() -> &'static [&'static str]` (`L/testing.rs:379`) | The names the cache folder is read from: `XDG_CACHE_HOME`, `HOME` on Unix; `LOCALAPPDATA` on Windows. | **lacks it** | The core's `NO_CACHE_DIR` (`C/dirs.rs:22`, `:25`) names them in a message, not as a list; `user_dir_vars` sets values rather than naming what to unset. |
| `pub fn is_running(pid: u32) -> bool` (`L/testing.rs:406`) | Whether a process runs, by `ps` (zombie not running) on Unix and `tasklist` on Windows; panics when the tool cannot be run or fails. | **has it, differs** | Core `process::is_running` (`C/process.rs:135`, `#[doc(hidden)]`). The same commands and parsing on both systems (`C/process.rs:151-172` against `L/testing.rs:410-436`). It differs in failure: when `ps` cannot be run (Unix), or `tasklist` cannot be run or exits unsuccessfully (Windows), the core answers `false`, and a test checking that a stop worked would pass; Leyline panics. |
| `pub fn unwritable_stdout() -> Option<std::process::Stdio>` (`L/testing.rs:453`) | A standard output every write to fails (an unconnected datagram socket on Unix, this program's file opened read-only on Windows). | **lacks it** | |
| `pub enum Signal { Interrupt, Terminate, Hangup, Quit }` (`L/testing.rs:477`), derives `Debug, Clone, Copy, PartialEq, Eq` | The four stop signals a test sends. | **lacks it** | |
| `pub fn send_signal(pid: u32, signal: Signal) -> io::Result<()>` (`L/testing.rs:496`) | `kill` to one process on Unix; `Unsupported` on Windows. | **lacks it** | |
| `pub fn ended_by(status: ExitStatus, signal: Signal) -> bool` (`L/testing.rs:540`) | Whether a status is how `on_stop_signal` ends on that signal (the signal on Unix, code 130 on Windows). | **lacks it** | |
| `pub fn ignored_at_start(command: &mut Command, signal: Signal) -> io::Result<()>` (`L/testing.rs:565`) | Starts the program with the signal ignored (a `pre_exec` hook) on Unix; `Unsupported` on Windows. | **lacks it** | |
| `pub fn interruptible(command: &mut Command)` (`L/testing.rs:607`) | Nothing on Unix; on Windows sets `CREATE_NEW_PROCESS_GROUP` (replacing other flags). | **lacks it** | |
| `pub fn interrupt(child: &Child) -> io::Result<()>` (`L/testing.rs:637`) | `SIGINT` to the child on Unix; `CTRL_BREAK_EVENT` to its group on Windows, refused once it has ended. | **lacks it** | |
| `pub fn terminate(child: &Child) -> io::Result<()>` (`L/testing.rs:677`) | `SIGTERM` to the child on Unix; `Unsupported` on Windows. | **lacks it** | |
| `pub fn limit_open_files(command: &mut Command, n: u64) -> bool` (`L/testing.rs:693`) | Lowers the child's soft `RLIMIT_NOFILE` on Unix (true); false on Windows. | **lacks it** | |
| `pub fn load_average() -> io::Result<Option<String>>` (`L/testing.rs:740`) | `uptime`'s load averages on Unix; `None` on Windows. | **lacks it** | |
| `pub fn resident_kib(pid: u32) -> io::Result<u64>` (`L/testing.rs:768`) | A process's resident memory in KiB from `ps` or `tasklist`. | **lacks it** | |
| `pub fn start_in_group(command: &mut Command) -> io::Result<Child>` (`L/testing.rs:836`) | Starts a plain `Child` in a group of its own, as `process::start` does, keeping the Windows job by the child's id. | **lacks it** | The core's `start` answers a `Running`, not a `Child`, and keeps no group for a plain `Child`. |
| `pub fn stop_group_of(child: &mut Child)` (`L/testing.rs:856`) | Ends a `start_in_group` child's group and waits for it; safe after it ended, and more than once. | **lacks it** | Near: the core's `Running::stop_group`, which needs a `Running` and differs as above. |
| `pub fn sha256_of(path: &Path) -> io::Result<String>` (`L/testing.rs:884`) | A file's SHA-256 from `shasum -a 256` on Unix or `certutil` on Windows (empty files answered without it). | **lacks it** | |

### stand_in_needs.rs (not a module of the crate)

This file is compiled by path with bare `rustc` and the standard library alone (`L/stand_in_needs.rs:3-8`). Even where the core had a matching function, the stand-in could not call it without a change to how it is built.

| Leyline's item (with its signature) | What it does | The core | Notes |
|---|---|---|---|
| `pub struct Start` (`L/stand_in_needs.rs:15`), private field `id: u32` on Unix only | What is noted of the parent at the very start. | **lacks it** | |
| `Start::note() -> Start` (`L/stand_in_needs.rs:27`) | Keeps the parent's id on Unix; nothing on Windows. | **lacks it** | |
| `pub struct Parent` (`L/stand_in_needs.rs:45`), private fields (id on Unix, an opened process handle on Windows) | The parent, made ready to ask whether it still runs. | **lacks it** | |
| `Parent::watch(start: Start) -> Parent` (`L/stand_in_needs.rs:60`) | On Windows finds the parent in a process snapshot and opens it with `SYNCHRONIZE`. | **lacks it** | |
| `Parent::still_running(&self) -> bool` (`L/stand_in_needs.rs:82`) | Unix: the parent id is unchanged; Windows: a zero wait on the handle does not succeed (true when it could not be opened). | **lacks it** | The core's `process::has_ended(pid)` (`C/process.rs:145`) asks `ps`/`tasklist` about an id; it cannot tell a parent whose id was reused, and does not find the parent. |
| `pub fn end_as_by_a_signal() -> !` (`L/stand_in_needs.rs:102`) | `SIGKILL` to itself on Unix; exit code 1 on Windows. | **lacks it** | |
| `pub fn real_path(path: &Path) -> io::Result<PathBuf>` (`L/stand_in_needs.rs:136`) | `std::fs::canonicalize`, keeping `\\?\` on Windows. | **has it, differs** | Core `paths::canonical` (`C/paths.rs:12`). Unix: the same answer (`dunce::canonicalize` is `std::fs::canonicalize` there). Windows: the core removes the `\\?\` prefix where it can; this keeps it. And the stand-in cannot depend on the core (see above). |
| `pub fn open_for_saving(path: &Path) -> io::Result<File>` (`L/stand_in_needs.rs:147`) | Opens for writing, creating and emptying; on Windows with share mode 0. | **lacks it** | |
| `pub fn drop_right_to_run(path: &Path) -> io::Result<()>` (`L/stand_in_needs.rs:167`) | Clears the execute bits on Unix; checks the file exists on Windows. | **lacks it** | |
| `pub fn copy_link(link: &Path, to: &Path) -> io::Result<()>` (`L/stand_in_needs.rs:188`) | A new link with the same target text as `link`; on Windows of the kind of what `link` leads to. | **lacks it** | The core's `link_to` (`C/paths.rs:49`) takes a target, not a link to copy, and on Windows chooses the kind by `target.is_dir()` read from the current folder when the target text is relative, not by what the link leads to. |

### What the core would need for the crate to go

**Creating files and folders.** The core would need `create_new_private`, `create_new_plain` (create-new with Unix modes `0600` and `0644`) and `create_private_directory` (mode `0700`).

**Opening a file without following a link.** The core would need `open_no_link` with its Windows reparse-point and same-file checks, `refused_link` to recognise the refusal, and `held_by_another_program` for Windows sharing and lock violations.

**File identity and durability.** The core would need `identity_of` (inode or file index with birth time) and `sync_directory` (a folder flush on Unix, nothing on Windows).

**Finding and placing programs.** The core would need `is_executable` and `program_on` (one folder, `PATHEXT`, folder's spelling), and `link_helper` (symlink on Unix, `.cmd` on Windows); `Env::which` searches `PATH` as a whole and does not replace them.

**Names.** The core would need `os_str_of` (bytes to a name) and `keeps_name` (Windows' dropped dots and spaces, streams, device names).

**The user's folders.** The core would need a home function (`user_home`, with `USERPROFILE` on Windows), a data folder (`user_data_dir`, with macOS's `Library/Application Support`), a git config folder that is `XDG_CONFIG_HOME`/`.config` on Windows too (its `user_config_dir` answers `APPDATA` there), and, for `user_cache_dir`, either the filter for empty and relative values in the core itself or an `Env` that applies it (and `MapEnv::var` dropping empty values, as the trait's doc says). Taking `OsString` values, or a closure, would be needed where Leyline keeps non-UTF-8 values (`git_config_home`).

**Starting a program (Windows).** The core's `start` would need to set `CREATE_NEW_PROCESS_GROUP` along with `CREATE_SUSPENDED` (through process-wrap's `CreationFlags` wrapper, which process-wrap says it keeps, `PW/std/job_object.rs:34-35`).

**Waiting and stopping.** The core's `try_wait` on Windows would need to answer the program's own exit rather than the job's emptiness; `stop` and `stop_group` on Windows would need a bounded wait for the job (Leyline: 5 seconds) and a fallback kill of the program when the job cannot be ended; `stop_group` on Unix would need to send nothing once the program has been waited for.

**Stop signals.** The core would need `on_stop_signal` (catching the four Unix signals and re-raising them, and the Windows console events with exit 130), `ended_by_signal`, and `base_environment` for programs started with an emptied environment.

**Test helpers.** The core would need the `testing` helpers it lacks: the npm shims, `not_run`/`cannot_here`, `set_mode`/`mode_of`, `forbid_writing`/`allow_writing`, `can_hold_name`, `name_not_utf8`, `user_cache_vars`, a home-only `user_home_vars` (or `user_dir_vars` also setting `HOME` on Windows, as `OsString`), `unwritable_stdout`, `Signal` with `send_signal`, `ended_by`, `ignored_at_start`, `interruptible`, `interrupt`, `terminate`, `limit_open_files`, `load_average`, `resident_kib`, `start_in_group`/`stop_group_of` for a plain `Child`, and `sha256_of`. Its `is_running` would need to fail loudly when `ps` or `tasklist` cannot answer, and its `folder_named_not_utf8` to fail loudly on Linux when the folder cannot be made.

**The stand-in's needs.** `stand_in_needs.rs` must build with the standard library alone, so moving it to the core would need a way for the stand-in to be built against the core, or the file kept outside the core; in either case the core has none of its parent-watching, self-kill, share-nothing open, execute-bit or link-copy functions, and its `canonical` answers a different path form on Windows than `real_path`.

### What the core has that Leyline's crate does not

- `paths::names_ignore_case(dir: &Path) -> bool` (`C/paths.rs:23`): whether the file system ignores letter case, by looking up a flipped name.
- `paths::is_ascii_path(path: &Path) -> bool` (`C/paths.rs:121`): whether a path is plain ASCII.
- `paths::ascii_scratch_parent() -> Option<PathBuf>` (`C/paths.rs:132`): a folder with an ASCII path for temporary folders (on Windows also `PUBLIC`, `ProgramData`, the system drive).
- `dirs::user_config_dir` (`C/dirs.rs:41`) on Windows (`APPDATA`); on Unix it matches `git_config_home`.
- `dirs::NO_CONFIG_DIR`, `dirs::NO_CACHE_DIR` (`C/dirs.rs:15-25`): messages naming what to set.
- `compiler::CCompiler`, `shared_library_extension`, `c_compiler`, `compiler_hint` (`C/compiler.rs:10-50`): a C compiler on `PATH` and shared-library naming.
- `local_connect::connect_local(port: u16, within: Duration) -> io::Result<TcpStream>` (`C/local_connect.rs:18`): a local connect refused at once on Windows too.
- `process::shell_words(unix: &str, windows: &str) -> Vec<String>` (`C/process.rs:113`, `#[doc(hidden)]`): `sh -c` or `powershell -NoProfile -Command`.
- `process::has_ended(pid: u32) -> bool` (`C/process.rs:145`): whether a process is known to have ended.
- Outside the platform module but used by it: the `Env` trait with `SystemEnv` and `MapEnv` (`CE/ports/env.rs:6`, `CE/adapters/env.rs:10-63`), including `MapEnv::with_user_dirs`.

### What could not be told by reading

- That `CREATE_NEW_PROCESS_GROUP` turns Ctrl-C off for the new group, and that a Ctrl-Break typed at the keyboard still reaches it, is Windows' documented behaviour as Leyline's comments state it (`L/process.rs:28-32`); no code read shows it, and nothing was run.
- Whether any crate in the build turns on process-wrap's `creation-flags` feature cannot be read from `Cargo.lock`, which does not record features. It does not change the finding: the core registers no `CreationFlags` wrapper, so the flags it sets are `CREATE_SUSPENDED` alone either way.
- How long the core's unbounded job wait lasts in practice on Windows (for example, whether a process left in the job by a test harness ever makes it hang) cannot be known without running it.
- Leyline's Windows `open_no_link` step for a reparse point that is not a link (the second open and same-file check) rests on reading, as its own doc says (`L/files.rs:151-152`); it was not possible to judge it further here.
- The core's Unix `try_wait` reaps through `waitpid(-pgid, WNOHANG)` before asking the inner `Child`; if another child of this process ever sat in the same group, the leader could be reaped there and the inner `try_wait` then fail. With `ProcessGroup::leader()` and nothing joining the group this does not arise, but it was not tested.

## Rulings made in the build

Each was made by the one who ran the build, where the design and the plan left a choice.
They are the owner's to confirm or reverse. The cost if wrong follows each.

1. The plan's constraint on where the core may be named is read as `paths.rs` and
   `dirs.rs` only, since task 4 is not built. *Nothing: a narrower reading.*
2. Task 3's test is built although the trial it was written before is dropped: it holds a
   promise no test held, and the approved plan names it as built. *One test to remove.*
3. Models: tasks 1 and 5 and the round of fixes on the middle model, tasks 2 and 3 on the
   larger one, each reviewer on its task's; the review of the whole branch on the most
   capable. *A weaker reading of tasks 1 and 5.*
4. `docs/decisions.md` records the plan's nine calls as calls of the plan, approved as a
   whole on 2 January 2027 and not one by one, with call 7 (no trial) as the owner's own
   decision. *A heading to reword.*
5. `docs/json.md` is corrected in the round of fixes although the plan's task 5 named four
   files. *Three lines to put back.*
6. `setup`'s message for no folder is left as it is (known limit 1): the plan forbids the
   file, and two tests pin the words. *A misleading reason in a rare case.*
7. `README.md` gains the sentence that a value that is not UTF-8 is not used, though the
   review said it might be left. *One sentence to remove.*
8. The table in this document was made by a survey that read both sides, and its main
   points were checked by hand against the core's source; the rest was not checked a
   second time. *A wrong row misleads whoever plans the move.*
9. The branch was pushed once the round of fixes had passed its review, before this
   document was written, so that CI ran on the code and not on a document. *Nothing.*

Smaller points the reviews raised and the build left, each for its stated reason: the
example in `canonical`'s old comment now lives only in the core's documents; the block
that writes the two ids appears a third time in the test module of `process.rs`; known
limits 2 to 6.

## What is left

- **The plan's calls, for the owner to check** (none confirmed one by one, but the
  seventh):
  1. the platform crate keeps its names and hands the core's functions on, so no caller
     changes; each caller naming the core is left to the move;
  2. an empty or a relative value still tells nothing for the cache folder;
  3. a value that is not UTF-8 now tells nothing for the cache folder;
  4. on macOS `XDG_CACHE_HOME` is read, as the core reads it;
  5. on Windows the data folder reads `LOCALAPPDATA` itself;
  6. nothing looks at the old folder on a Mac;
  7. decided by the owner on 2 January 2027: no trial, and `start` stays Leyline's;
  8. task 3's test is kept without the trial;
  9. stage B is built on the branch `languages`.
- **The rulings above and the known limits,** above all the message of `setup` (known
  limit 1), which is a small change outside the platform crate if the owner wants it.
- **What needs the owner's word:** the merge into `main` and the push of `main`; any
  deletion (the branch `languages` here and on the remote, the worktree, the build's
  scratch folders `target/p4b-*`, the two recordings and the kept program
  `target/recordings/*p4b-8390346*`); reporting to the monorepo what its core would need
  (the list above), for which there is no leave.
- **On the development machine** the old folder `~/Library/Caches/leyline` was absent,
  and so was `~/.cache/leyline`: `setup` has never been run here, and was not run now.
- **Part 5,** the books and the move, is next in the owner's order. The platform crate
  goes at the move only for what the core has by then.
- **Not examined:** speed on Linux and Windows; the core's `start` in a run; a Mac that
  holds the old folder, in a run (the old folder's case is held by a test and by reading).
