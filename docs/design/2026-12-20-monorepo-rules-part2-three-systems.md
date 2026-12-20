# Meeting the monorepo's rules, part 2: three operating systems

Status: approved by the owner, 20 December 2026, with leave to push the work branch
(`three-systems`) and read its CI runs. The plan is
`docs/plans/2026-12-20-monorepo-rules-part2-three-systems.md`.

## Why

The monorepo's CI runs its format check, clippy and its tests on Linux, macOS and
Windows, and one of its checks refuses code that asks the operating system anything
outside one folder. Leyline's CI runs on Linux only, the engine was written on macOS,
and its code that asks the operating system is spread over 44 files. This part closes
that gap in Leyline's own repository, before the move. It is the second of five parts:
the small rules; three operating systems; layers; languages from the monorepo's core;
the books and the move.

## What is measured today

Measured on 20 December 2026 at commit `4ad8af4`.

**Against the monorepo's check** (its `scripts/platform`, run over Leyline's crates):
201 lines are refused in 44 files, 48 of them in code and 153 in tests. By what they
need of the system:

| Need | In code | In tests |
|---|---|---|
| A canonical path | 8 | 17 |
| The user's home folder | 2 | 18 |
| Make a symbolic link | 3 | 18 |
| A file's mode or its executable bit | 6 | 8 |
| Signals and process groups | 1 | 6 |
| A path that is not UTF-8, as bytes | 1 | 4 |
| Open a file without following a link | 2 | 1 |
| A socket as standard output | 0 | 1 |

About 100 more lines are bare gates (`#[cfg(unix)]` on a test or a file).

**On the three systems.** A throwaway branch ran `cargo check`, clippy and the tests on
GitHub's runners for Linux, macOS (Apple silicon) and Windows, twice. No tool (ruff,
ormolu, the indexer) was installed, so the tests that need one were skipped everywhere.

| System | Tests that exist | Passed | Failed | Ignored |
|---|---|---|---|---|
| Linux | 2,195 | 2,129 | 0 | 66 |
| macOS | 2,195 | 2,129 | 0 | 66 |
| Windows, as checked out | 1,620 | 1,570 | 24 | 26 |
| Windows, text checked out with LF | 1,620 | 1,581 | 13 | 26 |

- macOS: nothing fails.
- Windows builds. Clippy fails there on five helpers of one test file that only
  Unix-only tests use.
- 11 failures on Windows were line endings: git there checks text out with CRLF, and
  the tests compare files of the repository byte for byte. A `.gitattributes` that asks
  for LF everywhere removes all 11.
- The 13 left: three are a fault of `city --watch` (it gives an answer on staging, on
  the engine's own writes, and on writes where it does not look; the cause is not
  found); six are tests of hostile file names (control characters, a tab) that Windows
  cannot hold on disk and that git there refuses; three compare `/` with `\`; one writes
  a Windows path into a git configuration file, where `\` is an escape.

**What exists only on Unix.** 575 tests do not exist on Windows: 16 test files are
gated whole and 31 tests singly. Most are gated because the programs that stand in for
an indexer are shell scripts: about 50 scripts in 19 test files.

**What the engine refuses or cannot do on Windows today,** from reading the code:

- The dependency half answers "running an indexer isolated needs a unix system", and
  `setup` answers that it is not supported.
- The user's folder and git's global ignore file are found through `HOME`, which
  Windows does not set.
- A program is looked for on `PATH` under its bare name; on Windows the indexer is
  `scip-python.cmd`.
- A file is opened "without following a link" only on Unix. Elsewhere the flag is
  absent and nothing stands in for it.
- A name in a commit that is not UTF-8 cannot be written to disk: an error.

**Where it can be tried.** The development machine is macOS. No Windows machine and no
Windows toolchain is at hand, so Windows is seen only in CI.

## Goals

1. The gates and every test pass on Linux, macOS and Windows in CI, with the tools
   installed, on every push.
2. The same tests exist on all three systems. No test is gated to a system outside the
   platform crate.
3. Code that asks the operating system lives in one crate, and a check refuses it
   anywhere else: the monorepo's check, with the folder's name changed.
4. Every command gives the same answer on all three systems for the same repository
   and the same bytes on disk. A JSON answer is the same bytes, except where it holds a
   path of the machine or the address `--watch` prints.
5. The dependency half and `setup` work on Windows, proven once on each system with the
   real indexer.

## Not in this part

- Layers, and depending on the monorepo's core: parts 3 and 4.
- **Line endings in a working folder.** The engine reads a folder's bytes as they are
  on disk (the working folder's design). Git for Windows converts line endings by
  default, so on an ordinary Windows checkout every text file counts as changed in
  formatting. That is unchanged here and said in the documents; reading a folder as
  git would commit it is a design of its own. The designer's call.
- Windows on ARM, macOS on Intel, and any Linux but the hosted runner's.
- Installers and released binaries.
- Speed on Windows: reported, not judged.
- File names that differ only by the case of their letters, on a system that takes them
  as one name. Not examined here.

## What would make this a failure

- A test weakened, removed, or made to pass on a system by doing nothing there.
- An answer on Linux or macOS that differs by one byte from today's.
- The gates moved instead of removed: a platform crate that only says which system it
  is, so that every caller still branches.
- CI green on Windows because the tools were absent and the tests skipped.
- The engine slower on Linux or macOS and nobody having looked.

## Approaches

Both were put to the owner on 20 December 2026, who chose the first of each.

**Where the code that asks the operating system lives.**

1. **A platform crate of Leyline's own, shaped after the monorepo's (chosen).** The
   same names where both need the same thing; Leyline's own needs beside them. In part
   4 the shared functions are taken from the monorepo's core by changing imports.
2. **Depend on the monorepo's core now.** Not chosen: it pulls part 4 forward, the core
   lacks what only Leyline needs, and nothing may be changed in the monorepo yet.
3. **Add Windows arms where the gates are today.** Not chosen: least work now, but it
   fails the monorepo's check and is done again at the move.

**How the Unix-only tests come to run on Windows.**

1. **One stand-in program written in Rust, in the testkit (chosen).** It takes its
   behaviour from a small file the test writes, so it behaves the same everywhere.
2. **Each script twice,** `sh` and PowerShell. Not chosen: two versions of about 50
   scripts to keep in step, and one of them asks whether its parent is alive, which the
   second has no plain way to ask.

## The design

### The platform crate

A new crate, `crates/leyline-platform` (package `sorcerer-leyline-platform`). It
depends on no other crate of Leyline, and any of them may depend on it. Every function
says in its comment what it answers on each system. Where the monorepo's platform
folder has a function for the same need, this one has its name and its behaviour. That
folder is `crates/sorcerer-core/src/adapters/platform/` of `sorcererdev/sorcerer`, read
at its commit `512df04`; the names taken from it are `canonical`, `link_to`,
`forbid_listing`, `allow_listing`, `folder_named_not_utf8`, `user_cache_dir`,
`user_config_dir`, `start`, `stop_group` and `is_running`. The monorepo is not cloned:
the builder is handed copies of those files and of the check, to read.

| Need | On Unix | On Windows |
|---|---|---|
| A canonical path (`canonical`) | The standard one | `C:\…`, never the `\\?\C:\…` form that git and most programs refuse |
| The user's cache folder | As today: `Library/Caches` under home on macOS; `XDG_CACHE_HOME`, else `.cache` under home, elsewhere | `%LOCALAPPDATA%` |
| The user's home, for git's global ignore file | `HOME` | `HOME`, else `%USERPROFILE%`, as git does there |
| Create a file only its owner reads; create a plain file | Modes `0600` and `0644` | The folder's own access rules; nothing is added |
| Keep a file's mode when it is written again | The mode | The read-only flag |
| Whether a file can be run | An executable bit | A file whose extension the system runs (`PATHEXT`) |
| Find a program on `PATH` | The bare name | The name with each such extension, so `scip-python` finds `scip-python.cmd` |
| Open without following a link at the last component | `O_NOFOLLOW` | The link is seen and refused; it is never read through |
| A name from a commit as bytes | Any bytes | UTF-8 only; another name is treated as a name the system cannot hold (see "Hostile file names") |
| Start a program so that stopping it stops all it started | A process group | A job object |
| Whether a signal ended a program | The status says | Never |
| Put a helper in the indexer's `PATH` folder | A symbolic link | See "The dependency half on Windows" |

For tests only, marked so in the crate: make a link, make a folder nobody can list or
write, a folder whose name is not UTF-8, whether a process still runs, ask a running
`leyline` to stop as an interrupt does, a standard output that cannot be written, and
whether this system can hold a given file name.

The user's cache folder on macOS stays where it is today. The monorepo's own function
answers `.cache` under home on macOS; that difference is recorded for part 4, where
taking the monorepo's would move the installed indexers. The designer's call.

The `libc` dependency moves from the history crate to the platform crate.

### The check

`scripts/check-platform.sh` is the monorepo's `scripts/platform`, with the folder it
allows changed to `crates/leyline-platform/`. In every `.rs` file under `crates/`
outside that folder, tests included, comment lines apart, it refuses:

- `cfg(…)`, `cfg!(…)` and `cfg_attr(…)` that name `unix`, `windows` or `target_os`,
  also inside `not(…)` and `any(…)`;
- `std::os::`, and `os::unix` or `os::windows` reached another way;
- `.canonicalize(`, `"HOME"`, `process_group` and `Command::new("kill"`.

It joins the gates and CI. When this part is done it refuses nothing: 201 lines today.

### Line endings in the repository

`.gitattributes` gains `* text=auto eol=lf`, as the monorepo has. No tracked file holds
a carriage return today.

### The stand-in program

The testkit gains one program that stands in for an indexer. A test writes beside it a
small file that says what this stand-in does; the kinds are those the shell scripts
have today:

- give the index a tree names, as the fake indexer does;
- write its process id, then wait until the test says go, giving up when its folder or
  its parent is gone;
- fail naming a file it "could not analyse";
- fail with a given last line;
- and whatever each of the about 50 scripts in the test files does, taken one by one.

The testkit's functions keep their names and what they promise (`fake_indexer`,
`waiting_indexer`, `picky_indexer`, `failing_indexer`), so the tests that call them
change little.

On every system the real indexer is reached through a small file npm writes in front
of it: a shell script on Unix, a `.cmd` on Windows. A few tests put that file in front
of the stand-in, written by the platform crate as npm writes it for the system, so that
finding and running it is tested everywhere.

### The tests that were Unix only

Every gate goes, file by file. A test that needs something of the system asks the
platform crate for it. Where a system truly cannot do what a test needs, the test asks
the platform crate first, says on its output that it did not run and why, and returns.
Every such test is listed by name and system in the outcome. The list is expected to
be short and on Windows only: the on-disk half of the hostile-name tests, and the tests
that need a folder made unlistable or unwritable by its mode, which Windows keeps in
access lists. Any other entry is argued there.

Returning early is for what a system can never do. What one machine merely lacks is
different: the right to make a symbolic link on Windows, or a tool. There a test says it
did not run, as the tool tests do today, and fails instead when
`LEYLINE_REQUIRE_TOOLS=1`, which CI sets. So on the hosted runners no link test and no
tool test is passed over.

The four faults in the tests alone are corrected: paths compared with `/`, and a path
written into a git configuration file with its `\` escaped.

### Hostile file names

Windows cannot hold a file whose name has a control character or a tab, but a commit
made elsewhere can carry one, and the engine on Windows must still escape it. So:

- The tests that build such a commit build it in git's index without a file on disk,
  telling git not to refuse the name. They run everywhere.
- The tests that need the file on disk keep that half where the system can hold the
  name, and run the history half everywhere.
- When the dependency half exports a commit that holds a name Windows cannot hold (or
  one that is not UTF-8), the
  run fails with a message that names the file. It never panics. A gentler answer
  (leaving the file out and counting it) is later work. The designer's call.

### `city --watch` on Windows

- The three faults are found before they are fixed: what the watcher reports for each
  of the three cases is recorded from a CI run first. The three tests are the proof.
- The live city's design handed two cases here. A file that refuses to be read while
  another program saves it is read again after the quiet time, and is not an error
  unless it still refuses then. A store that cannot be made again while the command
  holds it open: the command closes it first. Each gets a test that runs everywhere.
- The ruling that Windows' backend watches the working tree once stands unless the
  three faults show it wrong.
- If the cause turns out to be something Windows' backend cannot be made to do, the
  build stops there and the choice comes back to the owner. The three tests are not
  put on the list of tests that return early.

### The dependency half on Windows

- The refusals "needs a unix system" go, from the runner and from `setup`.
- The indexer and its helpers are found with the system's extensions, and a `.cmd` is
  run as the system runs it.
- **The helpers' folder.** On Unix it holds symbolic links, as today. On Windows an
  ordinary user may not make one, so there it always holds something that needs no
  right: a hard link or a small command file that names the helper by its full path.
  Always, not as a fallback, so that what CI tests is what every user runs. Which of
  the two is the builder's.
- Stopping a run stops everything the indexer started: on Windows the `.cmd` starts
  `cmd.exe`, which starts `node`.
- `setup` runs `npm` as the system has it (`npm.cmd`).

### CI

- **`check`** runs on Linux, macOS and Windows, none stopping the others, with ruff and
  ormolu installed on each and `LEYLINE_REQUIRE_TOOLS=1`. The three scripts
  (language names, `mod.rs`, platform) run on Linux only, as in the monorepo.
- **`corpus`** stays on Linux as it is.
- **A new job, on macOS and on Windows,** runs the dependency half on httpx with the
  real indexer (`deps_corpus`), after installing the indexer with `leyline setup`
  itself and asking `leyline doctor`. This is the only place `setup` runs for real on
  those systems. The designer's call: nothing else can prove goal 5.
- The new job runs on every push, as `corpus` does. The repository is public, so the
  hosted runners cost nothing. The designer's call.
- Timeouts are set from the first measured runs.

### How the build is run

Windows is seen only in CI, so the work branch is pushed and its runs are read as the
build goes: about 15 minutes a round. That needs the owner's leave for that branch, as
the spike had; the owner gave it with the approval. The builders do not push: the one who
runs the build pushes and reads the runs. The rule "before a change is said to fix CI,
every step of the failing job is run locally" holds for Linux and macOS steps; for a
Windows step the proof is the run itself, and the outcome says so.

## How it is proven

1. CI is green on the three systems at the branch's head, and the run is read.
2. The counts. On Linux and macOS: today's (2,129 passed, 0 failed, 66 ignored without
   the tools) plus the tests this part adds, each kind named. On Windows: as many tests
   exist as on Linux, none fails, and each that returned early is on the outcome's list.
3. The platform check refuses nothing.
4. No answer moved: every step of CI's corpus job passes when run locally and in CI.
   For goal 4 nothing new is built to compare systems: the same tests, with the same
   expected bytes written in them, pass on all three.
5. The real indexer on each system: the pinned counts of the demonstration on httpx are
   the same numbers on all three.
6. Speed on macOS, before and after, from the reports the suite prints (history of
   httpx and Django, the dependency half on httpx, a save to the page). Both are taken
   on the development machine by the one who runs the build, before the first task and
   after the last, with the machine's load read each time; a hosted runner's times do
   not count. A report more than one tenth slower goes back to the builder.
7. A release build of the workspace, all targets, has no warning on any of the three.

## Left to the builder

- The modules and exact signatures of the platform crate, beyond the names taken from
  the monorepo.
- How the tests reach the built stand-in program. It is built by cargo with the pinned
  toolchain, installs and fetches nothing, and works when one crate's tests run alone.
- The form of the small file that tells the stand-in what to do.
- On Windows: how a link is refused when a file is opened, how a running `leyline` is
  asked to stop from a test, and hard link or command file for the helpers.
- The order of the crates and of the test files.

## Known after this

- On a Windows checkout that converts line endings, the working folder's commands count
  every converted file as changed in formatting.
- On Windows the tests that make a symbolic link need the right to make one. The hosted
  runner has it; a developer's machine may not, and there those tests say they did not
  run.
- A file created "for its owner only" on Windows is as private as its folder.
