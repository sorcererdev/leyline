//! Helpers for the tests of any crate, so that no test holds code for one system only.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// Makes `link` a symbolic link to `target`.
///
/// On Unix `target` may be anything, even a path that does not exist. On Windows a link
/// to a directory and a link to a file are different kinds, so `target` must exist when
/// this is called; making either needs a right the machine may lack (Developer Mode, or
/// an administrator), and then this answers the system's error.
///
/// Example: `link_to(&dir.join("real.txt"), &dir.join("link.txt"))` makes `link.txt` a
/// link that reads as `real.txt`.
pub fn link_to(target: &Path, link: &Path) -> io::Result<()> {
    make_link(target, link)
}

#[cfg(unix)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}

/// Puts in `dir`, under the name `name`, the small file npm puts in front of a program it
/// installs, here in front of `target`, and answers that file's path: what a test finds on
/// `PATH` by the bare name `name`, as a user's indexer installed by npm is found.
///
/// On Unix it is a symbolic link `dir/name` to `target`, which is what npm writes into
/// `node_modules/.bin` there. On Windows it is a command file `dir/name.cmd` that runs
/// `target` with every argument it was given and ends with the target's exit code. Its
/// lines are those npm's shim writer (`cmd-shim`) writes for a target that is a program
/// itself (one with no `#!` line), with the same line ends (`\r\n`), as far as they are
/// known without its source at hand (none was read for this). Simplified: the target
/// is named by its full path, where npm names it from the shim's own folder (`%dp0%`), and
/// the lines npm adds to start a script through `node` are left out. A `%` in the path is
/// written `%%`, so that `cmd.exe` reads it as itself.
///
/// Example: `front_as_npm_writes(&tools.join("program"), &bin, "indexer")` makes
/// `bin/indexer` on Unix and `bin\indexer.cmd` on Windows.
pub fn front_as_npm_writes(target: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    npm_front(target, dir, name)
}

#[cfg(unix)]
fn npm_front(target: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    let at = dir.join(name);
    std::os::unix::fs::symlink(target, &at)?;
    Ok(at)
}

#[cfg(windows)]
fn npm_front(target: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    let at = dir.join(format!("{name}.cmd"));
    std::fs::write(&at, npm_command_file(target))?;
    Ok(at)
}

/// Puts in `dir`, under the name `name`, the small file npm puts in front of a script it
/// installs, `script`, whose first line is `#!/usr/bin/env node`, and answers that file's
/// path. Either way the script is run by `node`, found by its bare name on `PATH`: a test
/// that gives `PATH` only a helper's folder sees whether the helper is the `node` found.
///
/// On Unix it is a symbolic link `dir/name` to `script`, as npm writes it; there the system
/// starts the script through its `#!` line, which finds `node` on `PATH`. A test's `script`
/// is a stand-in that starts `node` by its bare name from `PATH` itself, which meets the
/// same need with no shell. On Windows it is a command file `dir/name.cmd` with the lines
/// `cmd-shim` writes for such a script, as far as they are known without its source at
/// hand: it runs `dir\node.exe` when there is one, else `node` by its bare name through
/// `cmd.exe`, with the script's path and then every argument it was given, and ends with
/// that program's exit code. Simplified: the script is named by its full path, where npm
/// names it from the shim's own folder. There `script` is never run, only named.
///
/// Example: `front_as_npm_writes_for_a_script(&tools.join("program"), &bin, "indexer")`
/// makes `bin/indexer` on Unix and `bin\indexer.cmd` on Windows.
pub fn front_as_npm_writes_for_a_script(
    script: &Path,
    dir: &Path,
    name: &str,
) -> io::Result<PathBuf> {
    npm_script_front(script, dir, name)
}

#[cfg(unix)]
fn npm_script_front(script: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    npm_front(script, dir, name)
}

#[cfg(windows)]
fn npm_script_front(script: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    let at = dir.join(format!("{name}.cmd"));
    std::fs::write(&at, npm_script_command_file(script))?;
    Ok(at)
}

/// The lines `cmd-shim` begins every command file with: they set `dp0` to its folder.
#[cfg(any(windows, test))]
const NPM_HEAD: [&str; 8] = [
    "@ECHO off",
    "GOTO start",
    ":find_dp0",
    "SET dp0=%~dp0",
    "EXIT /b",
    ":start",
    "SETLOCAL",
    "CALL :find_dp0",
];

/// `lines`, each ended with `\r\n`.
#[cfg(any(windows, test))]
fn command_file_text<'a>(lines: impl IntoIterator<Item = &'a str>) -> String {
    lines
        .into_iter()
        .map(|line| format!("{line}\r\n"))
        .collect()
}

/// The text of the command file npm's `cmd-shim` writes in front of the program `target`,
/// as [`front_as_npm_writes`] says.
#[cfg(any(windows, test))]
fn npm_command_file(target: &Path) -> String {
    let target = target.display().to_string().replace('%', "%%");
    let last = format!("\"{target}\"   %*");
    command_file_text(NPM_HEAD.into_iter().chain([last.as_str()]))
}

/// The text of the command file npm's `cmd-shim` writes in front of the script `script`,
/// as [`front_as_npm_writes_for_a_script`] says.
#[cfg(any(windows, test))]
fn npm_script_command_file(script: &Path) -> String {
    let script = script.display().to_string().replace('%', "%%");
    let last = format!(
        "endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"{script}\" %*"
    );
    let body = [
        "",
        "IF EXIST \"%dp0%\\node.exe\" (",
        "  SET \"_prog=%dp0%\\node.exe\"",
        ") ELSE (",
        "  SET \"_prog=node\"",
        "  SET PATHEXT=%PATHEXT:;.JS;=;%",
        ")",
        "",
        last.as_str(),
    ];
    command_file_text(NPM_HEAD.into_iter().chain(body))
}

/// Says why `test` does not run on this machine, or fails when `LEYLINE_REQUIRE_TOOLS`
/// is set: what a machine merely lacks (the right to make a link, a tool) must not pass
/// unseen where it is required. The caller returns after it.
///
/// It is the same on every system. Prints `<test>: not run on this system: <why>`.
pub fn not_run(test: &str, why: &str) {
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} cannot run and LEYLINE_REQUIRE_TOOLS is set: {why}"
    );
    eprintln!("{test}: not run on this system: {why}");
}

/// Says that `test`, or a part of it, does not run here because the system can never do
/// what it needs (files have no mode on Windows; a folder name that is not UTF-8 cannot
/// exist on macOS or Windows). The caller returns after it. Unlike [`not_run`] it never
/// fails: the plan lists each such test by system.
///
/// It is the same on every system. Prints `<test>: not run on this system: <why>`.
pub fn cannot_here(test: &str, why: &str) {
    eprintln!("{test}: not run on this system: {why}");
}

/// Sets the permission bits of a file or folder, such as `0o755`.
///
/// On Unix it sets exactly these bits. On Windows files have no mode: it succeeds and does
/// nothing.
///
/// Example: `set_mode(&dir.join("run.sh"), 0o600)` makes the file readable and writable by
/// its owner alone on Unix.
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    set_mode_here(path, mode)
}

#[cfg(unix)]
fn set_mode_here(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(windows)]
fn set_mode_here(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

/// The mode of a file or folder as the system keeps it, the file type bits included (mask
/// with `0o7777` for the permission bits); an error when the path cannot be read.
///
/// On Unix it is `Some(mode)`. On Windows files have no mode: it is `Ok(None)` for a path
/// that exists.
///
/// Example: after `set_mode(&file, 0o600)`, `mode_of(&file)?.map(|m| m & 0o7777)` is
/// `Some(0o600)` on Unix and `None` on Windows.
pub fn mode_of(path: &Path) -> io::Result<Option<u32>> {
    mode_here(path)
}

#[cfg(unix)]
fn mode_here(path: &Path) -> io::Result<Option<u32>> {
    use std::os::unix::fs::PermissionsExt;
    Ok(Some(std::fs::metadata(path)?.permissions().mode()))
}

#[cfg(windows)]
fn mode_here(path: &Path) -> io::Result<Option<u32>> {
    std::fs::metadata(path).map(|_| None)
}

/// Takes away everyone's right to list a directory, for tests; `allow_listing` gives it back.
///
/// On Unix it sets the mode to `0o000`. Windows keeps listing rights in access lists, which
/// this does not touch, so there it does nothing and a test that needs an unlistable
/// directory checks that `read_dir` fails first.
pub fn forbid_listing(dir: &Path) -> io::Result<()> {
    set_listing(dir, false)
}

/// Gives back what [`forbid_listing`] took away: on Unix the mode `0o755`; on Windows it
/// does nothing.
pub fn allow_listing(dir: &Path) -> io::Result<()> {
    set_listing(dir, true)
}

#[cfg(unix)]
fn set_listing(dir: &Path, allowed: bool) -> io::Result<()> {
    set_mode(dir, if allowed { 0o755 } else { 0o000 })
}

#[cfg(windows)]
fn set_listing(_dir: &Path, _allowed: bool) -> io::Result<()> {
    Ok(())
}

/// Takes away everyone's right to make or remove files in a directory, for tests;
/// `allow_writing` gives it back.
///
/// On Unix it sets the mode to `0o555`. Windows has no honest way (a read-only attribute on
/// a folder does not stop files being made in it, and access lists are not touched here), so
/// there it answers an `Unsupported` error and the test says it cannot run.
pub fn forbid_writing(dir: &Path) -> io::Result<()> {
    set_writing(dir, false)
}

/// Gives back what [`forbid_writing`] took away: on Unix the mode `0o755`; on Windows
/// nothing was taken, so it does nothing.
pub fn allow_writing(dir: &Path) -> io::Result<()> {
    set_writing(dir, true)
}

#[cfg(unix)]
fn set_writing(dir: &Path, allowed: bool) -> io::Result<()> {
    set_mode(dir, if allowed { 0o755 } else { 0o555 })
}

#[cfg(windows)]
fn set_writing(_dir: &Path, allowed: bool) -> io::Result<()> {
    if allowed {
        Ok(())
    } else {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Whether the file system holding `dir` takes a file called `name`. It makes the file and
/// removes it again; `false` when it cannot be made. The same on every system.
///
/// Example: `can_hold_name(&dir, "a:b")` is `true` on Linux and `false` on Windows.
pub fn can_hold_name(dir: &Path, name: &str) -> bool {
    let path = dir.join(name);
    let made = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .is_ok();
    if made {
        let _ = std::fs::remove_file(&path);
    }
    made
}

/// Makes a folder under `parent` whose name is not UTF-8 and answers its path, for tests of
/// readers that must not skip one; `None` where the file system refuses such a name.
///
/// On Linux it makes `parent/\xff`. On macOS and Windows it is `None`: both keep names as
/// valid text.
pub fn folder_named_not_utf8(parent: &Path) -> Option<PathBuf> {
    not_utf8_folder(parent)
}

#[cfg(target_os = "linux")]
fn not_utf8_folder(parent: &Path) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let folder = parent.join(std::ffi::OsStr::from_bytes(b"\xff"));
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

#[cfg(not(target_os = "linux"))]
fn not_utf8_folder(_parent: &Path) -> Option<PathBuf> {
    None
}

/// A file name that is not valid UTF-8, made in memory and never written to disk, for
/// tests of code that must take such a name as it is.
///
/// On Unix it is the bytes `odd-` and `0xff`. On Windows it is `odd-` and an unpaired
/// surrogate (`0xD800`), which a Windows name may hold. Either way `to_str()` is `None`.
///
/// Example: `Path::new("/h").join(name_not_utf8())` is a path that is not UTF-8.
pub fn name_not_utf8() -> OsString {
    not_utf8_name()
}

#[cfg(unix)]
fn not_utf8_name() -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(b"odd-\xff".to_vec())
}

#[cfg(windows)]
fn not_utf8_name() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    let mut wide: Vec<u16> = "odd-".encode_utf16().collect();
    wide.push(0xD800);
    OsString::from_wide(&wide)
}

/// The variables that make `home` the user's home folder for a child process, to pass to
/// `Command::env`; see [`crate::dirs::user_home`].
///
/// On Unix it is `HOME` alone. On Windows it is `HOME` and `USERPROFILE`, the two the home
/// is read from there.
///
/// Example: `Command::new("leyline").envs(user_home_vars(&home))`.
pub fn user_home_vars(home: &Path) -> Vec<(&'static str, OsString)> {
    home_names()
        .iter()
        .map(|name| (*name, home.as_os_str().to_owned()))
        .collect()
}

#[cfg(unix)]
fn home_names() -> &'static [&'static str] {
    &["HOME"]
}

#[cfg(windows)]
fn home_names() -> &'static [&'static str] {
    &["HOME", "USERPROFILE"]
}

/// The names of the variables the user's cache folder is read from on this system (see
/// [`crate::dirs::user_cache_dir`]), for a test that unsets them all to leave no cache
/// folder to be told.
///
/// On macOS it is `HOME`. On other Unix systems it is `XDG_CACHE_HOME` and `HOME`. On
/// Windows it is `LOCALAPPDATA`.
///
/// Example: `for name in user_cache_vars() { command.env_remove(name); }`.
pub fn user_cache_vars() -> &'static [&'static str] {
    cache_names()
}

#[cfg(target_os = "macos")]
fn cache_names() -> &'static [&'static str] {
    &["HOME"]
}

#[cfg(all(unix, not(target_os = "macos")))]
fn cache_names() -> &'static [&'static str] {
    &["XDG_CACHE_HOME", "HOME"]
}

#[cfg(windows)]
fn cache_names() -> &'static [&'static str] {
    &["LOCALAPPDATA"]
}

/// Whether a process with this id is running, for tests that check a stop reached a
/// program and what it started. A process that cannot be seen counts as not running.
///
/// On Unix it asks `ps` for the process's state: no line means no process, and a process
/// that has ended but has not been waited for (a zombie) is not running. On Windows it asks
/// `tasklist`, which lists only processes that have not ended, so one that has ended but
/// whose handle is still open is not running either. Where the tool cannot be run, it is
/// `false`.
///
/// Example: `is_running(std::process::id())` is `true`; after `running.stop_group()`,
/// `is_running(running.id())` is `false`.
pub fn is_running(pid: u32) -> bool {
    process_listed(pid)
}

#[cfg(unix)]
fn process_listed(pid: u32) -> bool {
    let Ok(out) = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
    else {
        return false;
    };
    let state = String::from_utf8_lossy(&out.stdout);
    let state = state.trim();
    !state.is_empty() && !state.starts_with('Z')
}

#[cfg(windows)]
fn process_listed(pid: u32) -> bool {
    std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .is_some_and(|out| String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\"")))
}

/// A standard output for a child that cannot be written, for tests of a program that must
/// say so: every write to it fails, and not as a closed pipe does (a closed pipe is a
/// quiet end for many programs). `None` is kept for a system that offers no such output;
/// neither Unix nor Windows answers it. Where the system offers one, a failure to make it
/// is a panic that says what failed, never `None`: a test must not take a failure for a
/// system's limit.
///
/// On Unix it is a datagram socket with no peer: a write fails with "destination address
/// required" or "not connected". (A file opened for reading would fail with `EBADF`,
/// which the standard library's output takes for no output at all and ignores.) On
/// Windows it is this program's own file opened for reading only: a write fails with
/// "access is denied".
///
/// Example: `Command::new(program).stdout(unwritable_stdout().unwrap())` runs `program`
/// with an output it cannot write.
pub fn unwritable_stdout() -> Option<std::process::Stdio> {
    unwritable_here()
}

#[cfg(unix)]
fn unwritable_here() -> Option<std::process::Stdio> {
    let socket = std::os::unix::net::UnixDatagram::unbound()
        .unwrap_or_else(|e| panic!("make a datagram socket with no peer: {e}"));
    Some(std::process::Stdio::from(std::os::fd::OwnedFd::from(
        socket,
    )))
}

#[cfg(windows)]
fn unwritable_here() -> Option<std::process::Stdio> {
    let program =
        std::env::current_exe().unwrap_or_else(|e| panic!("find this program's own file: {e}"));
    let file = std::fs::File::open(&program)
        .unwrap_or_else(|e| panic!("open {} for reading: {e}", program.display()));
    Some(std::process::Stdio::from(file))
}

/// A signal a test sends to a program, as a terminal or the system would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// What Ctrl-C at a terminal sends (`SIGINT`).
    Interrupt,
    /// What asks a program to end (`SIGTERM`).
    Terminate,
    /// What a closed terminal sends (`SIGHUP`).
    Hangup,
}

/// Sends `signal` to the process `pid` alone, for tests of how a program ends on one.
///
/// On Unix it sends the signal with `kill`, and answers the system's error when there is
/// no such process. Windows has no signals to send to one process: it answers an
/// `Unsupported` error, and the test says it cannot run.
///
/// Example: `send_signal(child.id(), Signal::Interrupt)` is what Ctrl-C would do to the
/// child alone.
pub fn send_signal(pid: u32, signal: Signal) -> io::Result<()> {
    signal_here(pid, signal)
}

/// The system's number for `signal`.
#[cfg(unix)]
fn signal_number(signal: Signal) -> libc::c_int {
    match signal {
        Signal::Interrupt => libc::SIGINT,
        Signal::Terminate => libc::SIGTERM,
        Signal::Hangup => libc::SIGHUP,
    }
}

#[cfg(unix)]
fn signal_here(pid: u32, signal: Signal) -> io::Result<()> {
    let pid = libc::pid_t::try_from(pid)
        .ok()
        .filter(|pid| *pid > 0)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let number = signal_number(signal);
    // SAFETY: `kill` takes two plain numbers and touches no memory of ours. The id is
    // positive, so it names one process, never a group or "every process".
    if unsafe { libc::kill(pid, number) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn signal_here(_pid: u32, _signal: Signal) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Sets `command` up so that the program starts with `signal` ignored, as under `nohup`
/// (for the hangup) or in the background of a shell script (for the interrupt), for tests
/// of a program that must leave such a signal as it found it.
///
/// On Unix the child sets the signal to "ignore" between its start and the program's own
/// start, which keeps it so. Windows has no signals to ignore: it answers an `Unsupported`
/// error and leaves `command` as it was, and the test says it cannot run.
///
/// Example: `ignored_at_start(&mut command, Signal::Hangup)` then `command.spawn()` starts
/// the program as `nohup` would.
pub fn ignored_at_start(command: &mut std::process::Command, signal: Signal) -> io::Result<()> {
    ignore_here(command, signal)
}

#[cfg(unix)]
fn ignore_here(command: &mut std::process::Command, signal: Signal) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    let number = signal_number(signal);
    // SAFETY: the hook runs in the child between fork and exec, where only functions safe
    // in a signal handler may be called. It calls `signal` alone, which is one of them,
    // takes a plain number and touches no memory of the parent's; a failure is answered
    // as the system's error and the start fails.
    unsafe {
        command.pre_exec(move || {
            if libc::signal(number, libc::SIG_IGN) == libc::SIG_ERR {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(())
}

#[cfg(windows)]
fn ignore_here(_command: &mut std::process::Command, _signal: Signal) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// The group of each child [`start_in_group`] started and [`stop_group_of`] has not
/// stopped yet, by the child's id. A child's id is not given to another process while
/// its `Child` has not been waited for, so two running children never share an entry; an
/// entry left by a child waited for elsewhere is replaced when a later child is given its
/// id.
static GROUPS: std::sync::Mutex<std::collections::BTreeMap<u32, crate::process::group::Group>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn groups()
-> std::sync::MutexGuard<'static, std::collections::BTreeMap<u32, crate::process::group::Group>> {
    GROUPS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts `command` in a group of its own, as [`crate::process::start`] does, for a test
/// that holds a plain `Child` and must end it with all it started: [`stop_group_of`]
/// ends the group. The command's arguments, pipes, folder and environment are kept as
/// set, and the command is left set up for a group: start it again only through this.
///
/// On Unix the child leads a new process group. On Windows it is started suspended, put
/// in a new job object, then let go, so nothing it starts escapes the job; the job is
/// kept here, by the child's id, until [`stop_group_of`].
///
/// Example: `let mut child = start_in_group(Command::new("pytest").arg("-x"))?;`, then
/// `stop_group_of(&mut child)` ends `pytest` and every server it started.
pub fn start_in_group(command: &mut std::process::Command) -> io::Result<std::process::Child> {
    let (child, group) = crate::process::group::start(command)?;
    groups().insert(child.id(), group);
    Ok(child)
}

/// Ends `child` and everything it started, and waits for `child`. It may be called when
/// `child` has ended already, also more than once.
///
/// First it asks whether `child` has ended, which waits for it if it has. On Unix, when
/// it has not ended, its process group is sent `SIGKILL`, as
/// [`crate::process::Running::stop_group`] does; once `child` has been waited for, here or
/// before, nothing is sent, since its id may since name another program's group. On
/// Windows its job is ended, also after `child` has ended: the job is this child's own.
/// Then `child` itself is killed when it had not ended (also when [`start_in_group`] did
/// not start it, or its job could not be ended), so that the wait cannot hang, and it is
/// waited for.
///
/// Example: after `stop_group_of(&mut child)`, `child.try_wait()` is `Ok(Some(_))` and
/// nothing `child` started is running.
pub fn stop_group_of(child: &mut std::process::Child) {
    let group = groups().remove(&child.id());
    let waited_for = matches!(child.try_wait(), Ok(Some(_)));
    if let Some(group) = group {
        group.end(child, waited_for);
    }
    if !waited_for {
        let _ = child.kill();
    }
    let _ = child.wait();
}

/// The SHA-256 of the file at `path`, as 64 lowercase hex digits, from the hashing program
/// the system itself has, for tests that check a file against a list of sums in the form
/// `shasum -a 256` writes.
///
/// On Unix it runs `shasum -a 256 <path>` and takes the first field of its output. On
/// Windows it runs `certutil -hashfile <path> SHA256` and takes the line that, with its
/// blanks removed, is 64 hex digits (some versions put a blank between bytes). A program
/// that cannot be started, a failing status, or output with no such hash is an error
/// that names the program and what it printed: a wrong or empty hash is never answered.
///
/// Example: for a file holding `hello` and a line feed it is
/// `5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03`.
pub fn sha256_of(path: &Path) -> io::Result<String> {
    let (program, args) = hashing_program(path);
    let out = std::process::Command::new(program)
        .args(&args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| io::Error::new(e.kind(), format!("{program} cannot be started: {e}")))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let found = if out.status.success() {
        hash_in(&stdout)
    } else {
        None
    };
    found.ok_or_else(|| {
        io::Error::other(format!(
            "{program} on {} ({}) gave no SHA-256: {}{}",
            path.display(),
            out.status,
            stdout.trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    })
}

#[cfg(unix)]
fn hashing_program(path: &Path) -> (&'static str, Vec<OsString>) {
    let args = vec!["-a".into(), "256".into(), path.as_os_str().to_owned()];
    ("shasum", args)
}

#[cfg(windows)]
fn hashing_program(path: &Path) -> (&'static str, Vec<OsString>) {
    let args = vec![
        "-hashfile".into(),
        path.as_os_str().to_owned(),
        "SHA256".into(),
    ];
    ("certutil", args)
}

/// The hash in `shasum`'s output: its first field, which starts with `\` when the file's
/// name had to be escaped.
#[cfg(unix)]
fn hash_in(output: &str) -> Option<String> {
    let first = output.split_whitespace().next()?;
    sixty_four_hex(first.strip_prefix('\\').unwrap_or(first))
}

#[cfg(windows)]
fn hash_in(output: &str) -> Option<String> {
    certutil_hash(output)
}

/// The hash in `certutil -hashfile`'s output: the line that, with its blanks removed, is
/// 64 hex digits. Its other lines name the file and say the command completed.
#[cfg(any(windows, test))]
fn certutil_hash(output: &str) -> Option<String> {
    output.lines().find_map(sixty_four_hex)
}

/// `text` with its blanks removed and its letters made lowercase, when that is 64 hex
/// digits.
fn sixty_four_hex(text: &str) -> Option<String> {
    let hex: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(hex)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    const HELLO_SHA256: &str = "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03";
    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn a_files_sha256_is_the_systems_programs_answer() {
        let dir = TempDir::new().unwrap();
        let hello = dir.path().join("hello");
        fs::write(&hello, b"hello\n").unwrap();
        assert_eq!(sha256_of(&hello).unwrap(), HELLO_SHA256);
        let empty = dir.path().join("empty");
        fs::write(&empty, b"").unwrap();
        assert_eq!(sha256_of(&empty).unwrap(), EMPTY_SHA256);
        assert!(sha256_of(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn certutils_hash_is_read_with_or_without_blanks_between_bytes() {
        let plain = format!(
            "SHA256 hash of C:\\t\\hello:\r\n{}\r\nCertUtil: -hashfile command completed successfully.\r\n",
            HELLO_SHA256.to_uppercase()
        );
        assert_eq!(certutil_hash(&plain).as_deref(), Some(HELLO_SHA256));
        let spaced: Vec<String> = HELLO_SHA256
            .as_bytes()
            .chunks(2)
            .map(|pair| String::from_utf8(pair.to_vec()).unwrap())
            .collect();
        let spaced = format!(
            "SHA256 hash of file C:\\t\\hello:\r\n{}\r\nCertUtil: -hashfile command completed successfully.\r\n",
            spaced.join(" ")
        );
        assert_eq!(certutil_hash(&spaced).as_deref(), Some(HELLO_SHA256));
        // No line of 64 hex digits: no hash, never a wrong one.
        let failed =
            "CertUtil: -hashfile command FAILED: 0x80070002 (WIN32: 2 ERROR_FILE_NOT_FOUND)\r\n";
        assert_eq!(certutil_hash(failed), None);
        assert_eq!(certutil_hash(""), None);
    }

    #[test]
    fn npms_front_is_put_in_the_folder_and_leads_to_the_target() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("target");
        fs::write(&target, "x").unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let front = front_as_npm_writes(&target, &bin, "indexer").unwrap();
        assert_eq!(front.parent(), Some(bin.as_path()));
        assert_eq!(front.file_stem(), Some(std::ffi::OsStr::new("indexer")));
        if fs::symlink_metadata(&front)
            .unwrap()
            .file_type()
            .is_symlink()
        {
            assert_eq!(fs::read_link(&front).unwrap(), target);
        } else {
            assert_eq!(
                fs::read_to_string(&front).unwrap(),
                npm_command_file(&target)
            );
        }
    }

    #[test]
    fn npms_command_file_runs_the_target_with_every_argument() {
        let text = npm_command_file(Path::new(r"C:\a%b\tools\indexer.exe"));
        let lines: Vec<&str> = text.split_terminator("\r\n").collect();
        assert_eq!(
            lines,
            [
                "@ECHO off",
                "GOTO start",
                ":find_dp0",
                "SET dp0=%~dp0",
                "EXIT /b",
                ":start",
                "SETLOCAL",
                "CALL :find_dp0",
                r#""C:\a%%b\tools\indexer.exe"   %*"#,
            ]
        );
        // Every line ends with `\r\n`, and no `\n` stands alone.
        assert!(text.ends_with("\r\n"));
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
    }

    #[test]
    fn npms_front_for_a_script_is_put_in_the_folder_and_leads_to_the_script() {
        let dir = TempDir::new().unwrap();
        let script = dir.path().join("script");
        fs::write(&script, "x").unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let front = front_as_npm_writes_for_a_script(&script, &bin, "indexer").unwrap();
        assert_eq!(front.parent(), Some(bin.as_path()));
        assert_eq!(front.file_stem(), Some(std::ffi::OsStr::new("indexer")));
        if fs::symlink_metadata(&front)
            .unwrap()
            .file_type()
            .is_symlink()
        {
            assert_eq!(fs::read_link(&front).unwrap(), script);
        } else {
            assert_eq!(
                fs::read_to_string(&front).unwrap(),
                npm_script_command_file(&script)
            );
        }
    }

    #[test]
    fn npms_command_file_for_a_script_runs_node_by_its_bare_name() {
        let text = npm_script_command_file(Path::new(r"C:\a%b\lib\index.js"));
        let lines: Vec<&str> = text.split_terminator("\r\n").collect();
        assert_eq!(lines[..8], NPM_HEAD);
        assert_eq!(
            lines[8..],
            [
                "",
                r#"IF EXIST "%dp0%\node.exe" ("#,
                r#"  SET "_prog=%dp0%\node.exe""#,
                ") ELSE (",
                r#"  SET "_prog=node""#,
                "  SET PATHEXT=%PATHEXT:;.JS;=;%",
                ")",
                "",
                r#"endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "C:\a%%b\lib\index.js" %*"#,
            ]
        );
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
    }

    #[test]
    fn this_process_is_running_and_an_id_no_process_has_is_not() {
        assert!(is_running(std::process::id()));
        // Above every id a system gives out (Linux at most 2^22, Windows a multiple of 4).
        assert!(!is_running(u32::MAX - 2));
    }

    #[test]
    fn cannot_here_only_prints() {
        // It never fails, even when tools are required: a system's limit is not a lack.
        cannot_here("a_test", "files have no mode here");
    }

    #[test]
    fn not_run_prints_unless_tools_are_required() {
        if std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none() {
            not_run("a_test", "no tool");
        } else {
            let failed = std::panic::catch_unwind(|| not_run("a_test", "no tool"));
            assert!(failed.is_err(), "it must fail when tools are required");
        }
    }

    #[test]
    fn a_mode_is_set_and_read_where_files_have_one() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("f");
        fs::write(&file, "x").unwrap();
        set_mode(&file, 0o640).unwrap();
        match mode_of(&file).unwrap() {
            Some(mode) => assert_eq!(mode & 0o7777, 0o640),
            None => cannot_here("a_mode_is_set_and_read_where_files_have_one", "no mode"),
        }
        assert!(mode_of(&dir.path().join("missing")).is_err());
    }

    /// Whether this process is the superuser, for whom a mode stops no one.
    #[cfg(unix)]
    fn superuser() -> bool {
        // SAFETY: `geteuid` has no arguments and cannot fail.
        unsafe { libc::geteuid() == 0 }
    }

    #[cfg(not(unix))]
    fn superuser() -> bool {
        false
    }

    #[test]
    fn a_folder_cannot_be_listed_after_forbid_listing_and_can_after_allow_listing() {
        let test = "a_folder_cannot_be_listed_after_forbid_listing_and_can_after_allow_listing";
        let dir = TempDir::new().unwrap();
        let inner = dir.path().join("d");
        fs::create_dir(&inner).unwrap();
        forbid_listing(&inner).unwrap();
        let listed_while_forbidden = fs::read_dir(&inner).is_ok();
        allow_listing(&inner).unwrap();
        assert!(fs::read_dir(&inner).is_ok());
        if cfg!(windows) {
            cannot_here(
                test,
                "listing rights are in access lists, which forbid_listing does not touch",
            );
            return;
        }
        if superuser() {
            not_run(
                test,
                "the process is the superuser, for whom a mode stops no one",
            );
            return;
        }
        assert!(
            !listed_while_forbidden,
            "a folder closed to listing was listed"
        );
    }

    #[test]
    fn a_folder_cannot_be_written_in_after_forbid_writing() {
        let test = "a_folder_cannot_be_written_in_after_forbid_writing";
        let dir = TempDir::new().unwrap();
        let inner = dir.path().join("d");
        fs::create_dir(&inner).unwrap();
        let forbidden = forbid_writing(&inner);
        if cfg!(windows) {
            assert_eq!(forbidden.unwrap_err().kind(), io::ErrorKind::Unsupported);
            cannot_here(test, "a folder cannot be closed to writing there");
            return;
        }
        forbidden.unwrap();
        let refused = fs::write(inner.join("f"), "x").is_err();
        allow_writing(&inner).unwrap();
        fs::write(inner.join("f"), "x").unwrap();
        if superuser() {
            not_run(
                test,
                "the process is the superuser, for whom a mode stops no one",
            );
            return;
        }
        assert!(refused, "a file was made in a folder closed to writing");
    }

    #[test]
    fn a_name_is_held_when_the_file_system_takes_it_and_nothing_is_left() {
        let dir = TempDir::new().unwrap();
        assert!(can_hold_name(dir.path(), "plain.txt"));
        assert!(!can_hold_name(&dir.path().join("missing"), "plain.txt"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_folder_named_not_utf8_is_made_or_not_offered() {
        let dir = TempDir::new().unwrap();
        match folder_named_not_utf8(dir.path()) {
            Some(folder) => {
                assert!(folder.is_dir());
                assert!(folder.parent() == Some(dir.path()));
                assert!(folder.file_name().unwrap().to_str().is_none());
            }
            None => cannot_here(
                "a_folder_named_not_utf8_is_made_or_not_offered",
                "the file system keeps no folder name that is not UTF-8",
            ),
        }
    }

    /// This test binary run again to run one quiet test alone, its output `stdout`.
    fn this_binary_printing_to(stdout: std::process::Stdio) -> std::process::Output {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "testing::tests::cannot_here_only_prints",
                "--exact",
                "--test-threads=1",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(stdout)
            .output()
            .unwrap()
    }

    #[test]
    fn a_program_cannot_write_to_the_unwritable_stdout() {
        let Some(stdout) = unwritable_stdout() else {
            cannot_here(
                "a_program_cannot_write_to_the_unwritable_stdout",
                "the system offers no output that cannot be written",
            );
            return;
        };
        // The harness prints that it runs one test: with an output it can write, it ends
        // with 0.
        let fine = this_binary_printing_to(std::process::Stdio::null());
        assert!(
            fine.status.success(),
            "{}",
            String::from_utf8_lossy(&fine.stderr)
        );
        // With this one its first write fails, and it ends with an error that is not a
        // closed pipe's.
        let failed = this_binary_printing_to(stdout);
        let err = String::from_utf8_lossy(&failed.stderr);
        assert!(!failed.status.success(), "{err}");
        assert!(!err.contains("BrokenPipe"), "{err}");
    }

    #[test]
    fn a_name_not_utf8_is_not_text_and_not_empty() {
        let name = name_not_utf8();
        assert!(name.to_str().is_none(), "{name:?}");
        assert!(!name.is_empty());
    }

    #[test]
    fn the_home_variables_make_the_folder_the_users_home() {
        let home = Path::new("some-home");
        let vars = user_home_vars(home);
        assert!(vars.iter().any(|(name, _)| *name == "HOME"));
        let env = |name: &str| {
            vars.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(
            crate::dirs::user_home(&env),
            Some(home.to_path_buf()),
            "{vars:?}"
        );
        // Every variable carries the folder itself.
        assert!(vars.iter().all(|(_, v)| v == home.as_os_str()));
    }

    #[test]
    fn the_cache_folder_is_read_only_from_the_cache_variables() {
        // An absolute folder for any name: with every variable set, there is a cache folder.
        let root = std::env::current_dir().unwrap();
        let all = |name: &str| Some(root.join(name).into_os_string());
        assert!(crate::dirs::user_cache_dir(&all).is_some());
        // With those `user_cache_vars` names unset and every other set, there is none.
        let names = user_cache_vars();
        assert!(!names.is_empty());
        let without =
            |name: &str| (!names.contains(&name)).then(|| root.join(name).into_os_string());
        assert_eq!(crate::dirs::user_cache_dir(&without), None, "{names:?}");
        // None of them is there in vain: each alone gives a folder.
        for name in names {
            let only = |n: &str| (n == *name).then(|| root.join(n).into_os_string());
            assert!(crate::dirs::user_cache_dir(&only).is_some(), "{name}");
        }
    }
}
