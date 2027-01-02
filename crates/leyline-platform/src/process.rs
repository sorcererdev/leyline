//! Starting a program so that stopping it stops everything it started.
//!
//! An indexer starts programs of its own: a node program starts others. Killing only the
//! first process would leave the rest running. So each program is started in a group of its
//! own (a process group on Unix, a job object on Windows), and stopping it ends the whole
//! group.

use std::ffi::OsString;
use std::io;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, ExitStatus};

/// A program started by [`start`], with everything it starts in turn.
#[derive(Debug)]
pub struct Running {
    child: Child,
    /// The group the program and all it starts are in.
    group: group::Group,
    /// How the program ended, once [`Running::try_wait`] or a stop has seen it end.
    ended: Option<ExitStatus>,
}

/// Starts the command in a group of its own. The command's arguments, pipes, folder and
/// environment are kept as set.
///
/// On Unix the program is the leader of a new process group, so an interrupt typed at the
/// terminal no longer reaches it: the caller's own stop must end it. On Windows it is put in
/// a new job object before it runs any of its code (it is started suspended, put in the job,
/// then let go), so nothing it starts can escape the job. It also leads a new console
/// process group, with Ctrl-C turned off for it and what it starts: a Ctrl-Break sent to the
/// caller's group, and a Ctrl-C typed at the console, no longer reach it, and the caller's
/// own stop must end it. A Ctrl-Break typed at the keyboard still reaches every process on
/// the console, this one included.
///
/// Example: `start(Command::new("indexer"))` runs `indexer`, and a later
/// [`Running::stop_group`] ends `indexer` and every program it started.
pub fn start(mut command: Command) -> io::Result<Running> {
    let (child, group) = group::start(&mut command)?;
    Ok(Running {
        child,
        group,
        ended: None,
    })
}

impl Running {
    /// The program's input, when it was piped and not taken yet. The same on Unix and on
    /// Windows.
    ///
    /// Example: with `command.stdin(Stdio::piped())`, the first call is `Some`, the next `None`.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    /// The program's output, when it was piped and not taken yet. The same on Unix and on
    /// Windows.
    ///
    /// Example: with `command.stdout(Stdio::piped())`, the first call is `Some`, the next `None`.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    /// The program's error output, when it was piped and not taken yet. The same on Unix
    /// and on Windows.
    ///
    /// Example: with `command.stderr(Stdio::piped())`, the first call is `Some`, the next `None`.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// How the program exited, or `None` while it is still running. It does not wait. Once
    /// it has answered with the exit, it answers the same again without asking the system.
    /// The same on Unix and on Windows.
    ///
    /// Example: for a program that ran `exit 3`, it is `Some` of a status whose code is 3.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.ended.is_none() {
            self.ended = self.child.try_wait()?;
        }
        Ok(self.ended)
    }

    /// The system's id for the program: the first process, not those it started. The same
    /// on Unix and on Windows.
    ///
    /// Example: the program itself reads the same number as `std::process::id()`.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Ends the program and everything it started, and waits for the program. A program
    /// already waited for is left alone, and so is what it started.
    ///
    /// On Unix its process group is sent `SIGKILL`; once the program has been waited for,
    /// its group id may belong to another program, so nothing is sent. On Windows its job
    /// is ended, which ends every process in it, and it waits until the job holds no
    /// process, 5 seconds at most.
    ///
    /// Example: `running.stop()` and then `running.try_wait()` is `Ok(Some(_))`.
    pub fn stop(&mut self) {
        if self.ended.is_none() {
            self.stop_group();
        }
    }

    /// Ends everything the program started that is still running, and waits for the
    /// program when it was still running.
    ///
    /// On Unix its process group is sent `SIGKILL` while the program has not been waited
    /// for: until then its id, which is the group's, cannot be given to another process.
    /// Once the program has been waited for (by [`Running::try_wait`] or a stop), nothing is
    /// sent: when no process of the group is left, its id may since name another program's
    /// group. On Windows its job is ended, also after the program has been waited for: the
    /// job is this `Running`'s own, so it can never name another's processes; then it waits
    /// until the job holds no process, 5 seconds at most, as the system ends them after it
    /// is asked. When the job cannot be ended, the program alone is killed, so that the
    /// wait cannot hang.
    ///
    /// Example: after `running.stop_group()`, neither the program nor a child it started is
    /// running.
    pub fn stop_group(&mut self) {
        let waited_for = self.ended.is_some();
        self.group.end(&mut self.child, waited_for);
        if self.ended.is_none()
            && let Ok(status) = self.child.wait()
        {
            self.ended = Some(status);
        }
    }
}

/// Whether a signal ended the program.
///
/// On Unix it is `true` when the status carries a signal, such as after
/// [`Running::stop_group`]. Windows has no signals: it is always `false`.
///
/// Example: for a program that exited with code 1 it is `false`; for one killed with
/// `SIGKILL` on Unix it is `true`.
pub fn ended_by_signal(status: ExitStatus) -> bool {
    group::by_signal(status)
}

/// What a program needs in its environment to start at all, taken from `env`, for a
/// program started with an emptied environment.
///
/// On Unix it is nothing. On Windows it is each of `SystemRoot`, `ComSpec`, `TEMP` and
/// `TMP` that `env` sets, in that order, under that name, then two that are always the
/// same, whatever `env` says: `PATHEXT` set to `.COM;.EXE;.BAT;.CMD`, and
/// `NoDefaultCurrentDirectoryInExePath` set to `1`. Without the system root a program
/// cannot load the system's libraries; a command file is run by `cmd.exe`, which a program
/// asks for through `ComSpec`; a program puts its temporary files in `TEMP` or `TMP`.
/// `cmd.exe` looks for a program's bare name with the extensions `PATHEXT` lists, first in
/// the folder it runs in unless `NoDefaultCurrentDirectoryInExePath` is set. The folder a
/// program runs in may be a tree it reads, which is not a trusted folder: nothing in it may
/// be run in place of a helper, so the folder is not searched, and the parent's `PATHEXT`
/// (which may name `.PY` or `.JS`, run through a file association) is not passed on.
///
/// Example: `command.env_clear().env("PATH", path).envs(base_environment(&|n|
/// std::env::var_os(n)))`.
pub fn base_environment(env: &dyn Fn(&str) -> Option<OsString>) -> Vec<(OsString, OsString)> {
    group::base_environment(env)
}

mod signals;

/// Makes this program, when it is asked to stop from outside, run `stop` (which stops what
/// it started), then end as such a program ends on this system. It prints nothing. It may
/// be called once; a second call is an error and changes nothing. A program that handles
/// these signals or events itself in some other way must not call it.
///
/// On Unix the signals are interrupt (`SIGINT`, Ctrl-C), terminate (`SIGTERM`), hangup
/// (`SIGHUP`, a closed terminal) and quit (`SIGQUIT`, `Ctrl-\`). Each that is at its
/// default when this is called is caught by itself; one that is ignored (as the hangup is
/// under `nohup`) stays ignored, and the others are caught all the same. The handler
/// writes the signal's number to a socket and leaves `errno` as it was, which is all it
/// does; a thread of this program reads it, runs `stop`, puts that signal's default
/// action back and raises it, so that the program ends by that very signal and its parent
/// sees what it saw before any was handled (a shell reads 130 for the interrupt, 143 for
/// terminate, 129 for hangup, 131 for quit). A second signal that comes while `stop` runs
/// waits; the program ends by the first once `stop` returns. A program started later by
/// [`start`] begins with each caught signal at its default, as a new program always does,
/// and with an ignored one still ignored. On an error nothing is left caught.
///
/// On Windows the console's control events (Ctrl-C, Ctrl-Break, the console closed, the
/// user logging off, the system shutting down) are caught, through the `ctrlc` crate:
/// `stop` runs on that crate's thread, and the program exits with the code 130. A second
/// event that comes while `stop` runs waits. A program started by [`start`] leads a
/// console group of its own with Ctrl-C turned off: of the console's keys only a
/// Ctrl-Break typed there reaches it, as before.
///
/// Example: `on_stop_signal(|| runner.stop_all())` early in `main`; then Ctrl-C during a
/// run stops the runner's programs and the program ends as an interrupted one.
pub fn on_stop_signal(stop: impl FnOnce() + Send + 'static) -> io::Result<()> {
    signals::install(Box::new(stop))
}

/// The group a started program is in, also for [`crate::testing::start_in_group`].
#[cfg(unix)]
pub(crate) mod group {
    use std::ffi::OsString;
    use std::io;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Child, Command, ExitStatus};

    /// The program's process group, whose id is the program's own.
    #[derive(Debug)]
    pub(crate) struct Group {
        id: u32,
    }

    pub(crate) fn start(command: &mut Command) -> io::Result<(Child, Group)> {
        command.process_group(0);
        let child = command.spawn()?;
        let id = child.id();
        Ok((child, Group { id }))
    }

    impl Group {
        /// Sends `SIGKILL` to every process in the group, unless the program has been
        /// waited for. A group with no process left is no error.
        pub(crate) fn end(&self, _child: &mut Child, waited_for: bool) {
            if waited_for {
                return;
            }
            // A child's id is always a positive `pid_t`; anything else is never signalled.
            let Some(id) = libc::pid_t::try_from(self.id).ok().filter(|id| *id > 0) else {
                return;
            };
            // SAFETY: `kill` takes two plain numbers and touches no memory of ours. The id
            // is positive, so its negation names the group, never "every process".
            let _ = unsafe { libc::kill(-id, libc::SIGKILL) };
        }
    }

    pub(super) fn by_signal(status: ExitStatus) -> bool {
        status.signal().is_some()
    }

    pub(super) fn base_environment(
        _env: &dyn Fn(&str) -> Option<OsString>,
    ) -> Vec<(OsString, OsString)> {
        Vec::new()
    }
}

/// The group a started program is in, also for [`crate::testing::start_in_group`].
#[cfg(windows)]
pub(crate) mod group {
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, ExitStatus};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JobObjectBasicAccountingInformation, QueryInformationJobObject, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NEW_PROCESS_GROUP, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    /// The job object the program is in. The handle is closed when the `Running` is
    /// dropped, or when [`crate::testing::stop_group_of`] has ended the job; closing it
    /// does not end the processes in the job.
    #[derive(Debug)]
    pub(crate) struct Group {
        job: OwnedHandle,
    }

    /// Makes a job, starts the program suspended and leading a console process group of
    /// its own, puts it in the job, then lets its thread run. The program runs none of its
    /// code before it is in the job, so every process it starts is in the job too. When it
    /// cannot be put in the job, it is ended and the error is answered.
    pub(crate) fn start(command: &mut Command) -> io::Result<(Child, Group)> {
        let job = new_job()?;
        // One call: `creation_flags` sets the flags, it does not add to them.
        command.creation_flags(CREATE_SUSPENDED | CREATE_NEW_PROCESS_GROUP);
        let mut child = command.spawn()?;
        if let Err(e) = assign(&job, &child).and_then(|()| resume(child.id())) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok((child, Group { job }))
    }

    fn new_job() -> io::Result<OwnedHandle> {
        // SAFETY: both pointers may be null: the default security, and no name.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a handle just made, open, and owned by nothing else.
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }

    fn assign(job: &OwnedHandle, child: &Child) -> io::Result<()> {
        // SAFETY: both handles are open for the call: `job` owns the one, `child` the other.
        let done = unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Lets every thread of the process `pid` run. A process started suspended has one.
    fn resume(pid: u32) -> io::Result<()> {
        // SAFETY: two plain numbers; the answer is checked below.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if std::ptr::eq(raw, INVALID_HANDLE_VALUE) {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a handle just made, open, and owned by nothing else.
        let snapshot = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut entry = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..THREADENTRY32::default()
        };
        let mut resumed = false;
        // SAFETY: the snapshot is open, and `entry` is a writable THREADENTRY32 whose
        // `dwSize` is set, as the call asks, for the length of the call.
        let mut more = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                resume_thread(entry.th32ThreadID)?;
                resumed = true;
            }
            // SAFETY: as for `Thread32First` above.
            more = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
        }
        if !resumed {
            return Err(io::Error::other(
                "the started program has no thread to let run",
            ));
        }
        Ok(())
    }

    fn resume_thread(id: u32) -> io::Result<()> {
        // SAFETY: plain numbers; the answer is checked below.
        let raw = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, id) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a handle just opened, and owned by nothing else.
        let thread = unsafe { OwnedHandle::from_raw_handle(raw) };
        // SAFETY: the handle is open, with the right to resume, for the call.
        if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// How long [`Group::end`] waits for the processes of an ended job to be gone.
    const GONE_PATIENCE: Duration = Duration::from_secs(5);
    /// How often it asks.
    const GONE_POLL: Duration = Duration::from_millis(5);

    impl Group {
        /// Ends every process in the job, with the exit code 1, as `Child::kill` does for
        /// one process, then waits until the job holds no process, for [`GONE_PATIENCE`]
        /// at most: the system ends them after the call returns. When the job cannot be
        /// ended and the program has not been waited for, the program alone is killed, so
        /// that a wait for it cannot hang.
        pub(crate) fn end(&self, child: &mut Child, waited_for: bool) {
            // SAFETY: the job handle is open while `self` lives; the call takes no pointer.
            let ended = unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) } != 0;
            if !ended {
                if !waited_for {
                    let _ = child.kill();
                }
                return;
            }
            let deadline = Instant::now() + GONE_PATIENCE;
            while self.processes_left().is_some_and(|n| n > 0) && Instant::now() < deadline {
                std::thread::sleep(GONE_POLL);
            }
        }

        /// How many processes of the job have not ended; `None` when the system does not
        /// say.
        fn processes_left(&self) -> Option<u32> {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            // SAFETY: the job handle is open while `self` lives, with the right to query it
            // (a job is made with every right); `info` is a writable
            // JOBOBJECT_BASIC_ACCOUNTING_INFORMATION of the size given, for the call; the
            // length returned may be null.
            let asked = unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    std::ptr::from_mut(&mut info).cast(),
                    size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    std::ptr::null_mut(),
                )
            } != 0;
            asked.then_some(info.ActiveProcesses)
        }
    }

    pub(super) fn by_signal(_status: ExitStatus) -> bool {
        false
    }

    pub(super) fn base_environment(
        env: &dyn Fn(&str) -> Option<OsString>,
    ) -> Vec<(OsString, OsString)> {
        let fixed = [
            ("PATHEXT", ".COM;.EXE;.BAT;.CMD"),
            ("NoDefaultCurrentDirectoryInExePath", "1"),
        ];
        ["SystemRoot", "ComSpec", "TEMP", "TMP"]
            .into_iter()
            .filter_map(|name| env(name).map(|value| (OsString::from(name), value)))
            .chain(
                fixed
                    .into_iter()
                    .map(|(name, value)| (OsString::from(name), OsString::from(value))),
            )
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{
        Signal, cannot_here, ended_by, interrupt, interruptible, is_running, send_signal,
    };
    use std::path::Path;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    /// The variable that tells [`a_part_played_by_a_started_program`] which part it plays.
    /// Unset, as in an ordinary run of the tests, that test returns at once.
    const PART: &str = "LEYLINE_PLATFORM_TEST_PART";
    /// The variable that names the file where the part that starts a child writes both ids.
    const PIDS: &str = "LEYLINE_PLATFORM_TEST_PIDS";
    /// The helper test's full name, for the harness to run it alone.
    const HELPER: &str = "process::tests::a_part_played_by_a_started_program";
    /// How long a part waits before it ends by itself, so that a failed test leaves nothing
    /// running for long.
    const PART_WAITS: Duration = Duration::from_secs(60);
    /// How long the test waits for the started program to write the ids: the test binary
    /// can be slow to start on a busy machine.
    const START_PATIENCE: Duration = Duration::from_secs(120);
    /// How long the system may take to finish ending a process after a stop.
    const END_PATIENCE: Duration = Duration::from_secs(10);
    const PAUSE: Duration = Duration::from_millis(20);

    /// This test binary, run again to play `part`, with no shell and nothing printed.
    fn this_binary_playing(part: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args([HELPER, "--exact", "--test-threads=1"])
            .env(PART, part)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    /// Not a test of its own: the part a started program plays, by [`PART`].
    /// `starts a child` starts this binary again playing `waits`, writes its own id and the
    /// child's to the file [`PIDS`] names, then waits for the child; `starts a child and
    /// exits with 3` starts the child and writes the two ids as `starts a child` does, then
    /// exits with the code 3 without waiting for the child; `starts a child in a group` does the same as `starts a child` with the child
    /// started by [`start`]; `waits` waits for [`PART_WAITS`]; `exits with 3` exits with the
    /// code 3.
    #[test]
    fn a_part_played_by_a_started_program() {
        let Some(part) = std::env::var_os(PART) else {
            return;
        };
        match part.to_str() {
            Some("starts a child") => {
                let file = Path::new(&std::env::var_os(PIDS).unwrap()).to_path_buf();
                let mut child = this_binary_playing("waits").spawn().unwrap();
                // Written whole under another name, then renamed: the test never reads half.
                let part_file = file.with_extension("part");
                let ids = format!("{} {}\n", std::process::id(), child.id());
                std::fs::write(&part_file, ids).unwrap();
                std::fs::rename(&part_file, &file).unwrap();
                child.wait().unwrap();
            }
            Some("starts a child and exits with 3") => {
                let file = Path::new(&std::env::var_os(PIDS).unwrap()).to_path_buf();
                let child = this_binary_playing("waits").spawn().unwrap();
                let part_file = file.with_extension("part");
                let ids = format!("{} {}\n", std::process::id(), child.id());
                std::fs::write(&part_file, ids).unwrap();
                std::fs::rename(&part_file, &file).unwrap();
                std::process::exit(3);
            }
            Some("starts a child in a group") => {
                let file = Path::new(&std::env::var_os(PIDS).unwrap()).to_path_buf();
                let mut child = start(this_binary_playing("waits")).unwrap();
                let part_file = file.with_extension("part");
                let ids = format!("{} {}\n", std::process::id(), child.id());
                std::fs::write(&part_file, ids).unwrap();
                std::fs::rename(&part_file, &file).unwrap();
                ended(&mut child);
            }
            Some("waits") => std::thread::sleep(PART_WAITS),
            Some("exits with 3") => std::process::exit(3),
            Some("handles stop signals") => handles_stop_signals(),
            #[cfg(unix)]
            Some("handles stop signals and starts a child that reports") => {
                let file = Path::new(&std::env::var_os(PIDS).unwrap()).to_path_buf();
                on_stop_signal(|| {}).unwrap();
                let mut reporting = this_binary_playing("reports its signals");
                reporting.env(PIDS, &file);
                let mut child = start(reporting).unwrap();
                assert!(ended(&mut child).success());
            }
            #[cfg(unix)]
            Some("reports its signals") => {
                let file = Path::new(&std::env::var_os(PIDS).unwrap()).to_path_buf();
                std::fs::write(file, unix_signals::report()).unwrap();
            }
            other => panic!("no such part: {other:?}"),
        }
    }

    /// The part `handles stop signals`: it sets up [`on_stop_signal`] with a stop that makes
    /// the file [`PIDS`] names with `.stopped` added, finds that a second call is refused,
    /// says it is ready by making the file [`PIDS`] names, and waits.
    fn handles_stop_signals() {
        let file = Path::new(&std::env::var_os(PIDS).unwrap()).to_path_buf();
        let stopped = file.with_extension("stopped");
        on_stop_signal(move || std::fs::write(stopped, "").unwrap()).unwrap();
        assert!(on_stop_signal(|| {}).is_err());
        std::fs::write(&file, "").unwrap();
        std::thread::sleep(PART_WAITS);
    }

    /// A child that is killed and waited for when this is dropped: a failed test leaves
    /// nothing running.
    struct KilledOnDrop(Child);

    impl Drop for KilledOnDrop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Waits until `file` exists; `child` must not end before.
    fn made_by(file: &Path, child: &mut Child) {
        let deadline = Instant::now() + START_PATIENCE;
        while !file.exists() {
            if let Some(status) = child.try_wait().unwrap() {
                panic!("the program ended ({status}) before it was ready");
            }
            assert!(
                Instant::now() < deadline,
                "the program was not ready in time"
            );
            std::thread::sleep(PAUSE);
        }
    }

    /// How `child` ended, waited for up to [`START_PATIENCE`].
    fn child_ended(child: &mut Child) -> ExitStatus {
        let deadline = Instant::now() + START_PATIENCE;
        while Instant::now() < deadline {
            if let Some(status) = child.try_wait().unwrap() {
                return status;
            }
            std::thread::sleep(PAUSE);
        }
        panic!("the program did not end within {START_PATIENCE:?}");
    }

    /// A program set up by [`on_stop_signal`] that is interrupted runs its stop and ends
    /// as this system ends an interrupted program: by the interrupt on Unix, with 130 on
    /// Windows.
    #[test]
    fn an_interrupt_runs_the_stop_then_ends_the_program_as_an_interrupted_one() {
        let dir = tempfile::TempDir::new().unwrap();
        let ready = dir.path().join("ready");
        let mut command = this_binary_playing("handles stop signals");
        command.env(PIDS, &ready);
        interruptible(&mut command);
        let mut child = KilledOnDrop(command.spawn().unwrap());
        made_by(&ready, &mut child.0);
        interrupt(&child.0).unwrap();
        let status = child_ended(&mut child.0);
        assert!(ended_by(status, Signal::Interrupt), "{status}");
        assert!(
            ready.with_extension("stopped").exists(),
            "the stop did not run"
        );
    }

    /// The program's id and its child's, once the program has written them. `ended` says
    /// how the program ended, or `None` while it runs.
    fn ids_written_to(file: &Path, ended: &mut dyn FnMut() -> Option<ExitStatus>) -> (u32, u32) {
        let deadline = Instant::now() + START_PATIENCE;
        while Instant::now() < deadline {
            if let Ok(text) = std::fs::read_to_string(file) {
                let ids: Vec<u32> = text
                    .split_whitespace()
                    .map(|w| w.parse().unwrap())
                    .collect();
                return (ids[0], ids[1]);
            }
            if let Some(status) = ended() {
                panic!("the program ended ({status}) without writing the ids");
            }
            std::thread::sleep(PAUSE);
        }
        panic!("the program wrote no ids within {START_PATIENCE:?}");
    }

    /// Whether the process `pid` is gone within [`END_PATIENCE`].
    fn gone_soon(pid: u32) -> bool {
        gone_within(pid, END_PATIENCE)
    }

    /// Whether the process `pid` is gone within `patience`.
    fn gone_within(pid: u32, patience: Duration) -> bool {
        let deadline = Instant::now() + patience;
        loop {
            if !is_running(pid) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(PAUSE);
        }
    }

    /// How the program ended, waited for up to [`START_PATIENCE`].
    fn ended(program: &mut Running) -> ExitStatus {
        let deadline = Instant::now() + START_PATIENCE;
        while Instant::now() < deadline {
            if let Some(status) = program.try_wait().unwrap() {
                return status;
            }
            std::thread::sleep(PAUSE);
        }
        panic!("the program did not end within {START_PATIENCE:?}");
    }

    /// A started program whose group is stopped when this is dropped: a test that fails
    /// before its own stop leaves nothing running.
    struct StoppedOnDrop(Running);

    impl Drop for StoppedOnDrop {
        fn drop(&mut self) {
            self.0.stop_group();
        }
    }

    /// Ends the group the process `pid` leads, as a test's last act: on Unix by `SIGKILL`
    /// to its process group, on Windows by Ctrl-Break to its console process group, which
    /// reaches it only when it leads one.
    fn end_group_led_by(pid: u32) {
        #[cfg(unix)]
        {
            let id = libc::pid_t::try_from(pid).unwrap();
            assert!(id > 0);
            // SAFETY: two plain numbers; the id is positive, so its negation names a group.
            unsafe { libc::kill(-id, libc::SIGKILL) };
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
            // SAFETY: two plain numbers; the answer is not needed: the test looks for the end.
            unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) };
        }
    }

    /// A child left running by a test that failed, its group ended when this is dropped.
    struct GroupEndedOnDrop(u32);

    impl Drop for GroupEndedOnDrop {
        fn drop(&mut self) {
            if is_running(self.0) {
                end_group_led_by(self.0);
            }
        }
    }

    /// A program started so that it can be interrupted starts a child through [`start`],
    /// and is interrupted: the interrupt ends the program and does not reach the child,
    /// which leads a group of its own, and is then ended through that group.
    #[test]
    fn an_interrupt_of_a_program_does_not_reach_the_child_it_started() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("ids");
        let mut command = this_binary_playing("starts a child in a group");
        command.env(PIDS, &file);
        crate::testing::interruptible(&mut command);
        let mut program = command.spawn().unwrap();
        let (id, child) = ids_written_to(&file, &mut || program.try_wait().unwrap());
        let _child = GroupEndedOnDrop(child);
        assert_eq!(id, program.id());
        crate::testing::interrupt(&program).unwrap();
        if !gone_soon(id) {
            let _ = program.kill();
            panic!("the interrupt did not end the program {id}");
        }
        let _ = program.wait();
        assert!(
            !gone_within(child, Duration::from_secs(1)),
            "the interrupt of the program reached the child {child}"
        );
        end_group_led_by(child);
        assert!(
            gone_soon(child),
            "the child {child} outlived the end of its group"
        );
    }

    #[test]
    fn stopping_the_group_stops_the_program_and_the_child_it_started() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("ids");
        let mut command = this_binary_playing("starts a child");
        command.env(PIDS, &file);
        let mut guard = StoppedOnDrop(start(command).unwrap());
        let running = &mut guard.0;
        let (program, child) = ids_written_to(&file, &mut || running.try_wait().unwrap());
        assert_eq!(program, running.id());
        assert!(is_running(program), "the program {program} does not run");
        assert!(is_running(child), "the child {child} does not run");
        running.stop_group();
        assert!(
            running.try_wait().unwrap().is_some(),
            "the program was not waited for"
        );
        assert!(
            gone_soon(program),
            "the program {program} outlived the stop"
        );
        assert!(gone_soon(child), "the child {child} outlived the stop");
    }

    /// A started program that may end while the child it started runs on, and that child
    /// once its id is known: both are ended when this is dropped, so a test that fails
    /// leaves nothing running.
    struct ProgramAndChildEndedOnDrop {
        running: Running,
        /// Read on Unix only: on Windows the program's job holds the child.
        #[cfg_attr(windows, allow(dead_code))]
        child: Option<u32>,
    }

    impl ProgramAndChildEndedOnDrop {
        /// Ends the program, when it still runs, and the child, when it still runs.
        /// `stop_group` ends both while the program has not been waited for, and on Windows
        /// also after: it ends the program's job. On Unix it sends nothing once the program
        /// has been waited for; the child then runs on in the process group the program
        /// led, whose id names no other group while the child is in it, so that group is
        /// ended.
        fn end(&mut self) {
            self.running.stop_group();
            #[cfg(unix)]
            if self.child.is_some_and(is_running) {
                end_group_led_by(self.running.id());
            }
        }
    }

    impl Drop for ProgramAndChildEndedOnDrop {
        fn drop(&mut self) {
            self.end();
        }
    }

    /// A program that exits while the child it started runs on is seen to have ended, with
    /// its exit code: `try_wait` answers for the program, not for what it started.
    #[test]
    fn a_program_that_ends_while_its_child_runs_is_seen_to_have_ended() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("ids");
        let mut command = this_binary_playing("starts a child and exits with 3");
        command.env(PIDS, &file);
        let mut guard = ProgramAndChildEndedOnDrop {
            running: start(command).unwrap(),
            child: None,
        };
        let running = &mut guard.running;
        // The program exits as soon as it has written the ids: an end seen while the file
        // is there is no end without them, and the next look reads the file.
        let (program, child) = ids_written_to(&file, &mut || {
            running.try_wait().unwrap().filter(|_| !file.exists())
        });
        guard.child = Some(child);
        assert_eq!(program, guard.running.id());
        let status = ended(&mut guard.running);
        assert_eq!(status.code(), Some(3), "{status}");
        // The child waits for a minute: still running, it shows the end seen was the
        // program's alone.
        assert!(
            is_running(child),
            "the program {program} was seen to end only once its child {child} had ended"
        );
        guard.end();
        assert!(gone_soon(child), "the child {child} outlived the end");
    }

    /// A child started by [`crate::testing::start_in_group`] whose group is stopped when
    /// this is dropped: a test that fails before its own stop leaves nothing running.
    struct GroupStoppedOnDrop(Child);

    impl Drop for GroupStoppedOnDrop {
        fn drop(&mut self) {
            crate::testing::stop_group_of(&mut self.0);
        }
    }

    #[test]
    fn stopping_the_group_of_a_child_stops_it_and_the_grandchild_it_started() {
        let dir = tempfile::TempDir::new().unwrap();
        let file = dir.path().join("ids");
        let mut command = this_binary_playing("starts a child");
        command.env(PIDS, &file);
        let mut guard = GroupStoppedOnDrop(crate::testing::start_in_group(&mut command).unwrap());
        let child = &mut guard.0;
        let (program, grandchild) = ids_written_to(&file, &mut || child.try_wait().unwrap());
        assert_eq!(program, child.id());
        assert!(is_running(program), "the child {program} does not run");
        assert!(
            is_running(grandchild),
            "the grandchild {grandchild} does not run"
        );
        crate::testing::stop_group_of(child);
        assert!(
            child.try_wait().unwrap().is_some(),
            "the child was not waited for"
        );
        assert!(gone_soon(program), "the child {program} outlived the stop");
        assert!(
            gone_soon(grandchild),
            "the grandchild {grandchild} outlived the stop"
        );
        // A second stop finds the child ended and waited for, and returns.
        crate::testing::stop_group_of(child);
    }

    #[test]
    fn stopping_the_group_of_a_child_that_ended_keeps_its_exit_code() {
        let mut child =
            crate::testing::start_in_group(&mut this_binary_playing("exits with 3")).unwrap();
        let deadline = Instant::now() + START_PATIENCE;
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "the child did not end");
            std::thread::sleep(PAUSE);
        };
        assert_eq!(status.code(), Some(3), "{status}");
        crate::testing::stop_group_of(&mut child);
        crate::testing::stop_group_of(&mut child);
        assert_eq!(child.try_wait().unwrap(), Some(status));
    }

    #[test]
    fn stopping_the_group_of_a_child_started_otherwise_stops_the_child() {
        let mut child = this_binary_playing("waits").spawn().unwrap();
        let pid = child.id();
        crate::testing::stop_group_of(&mut child);
        assert!(
            child.try_wait().unwrap().is_some(),
            "the child was not waited for"
        );
        assert!(gone_soon(pid), "the child {pid} outlived the stop");
    }

    #[test]
    fn a_program_that_ends_by_itself_is_waited_for_with_its_exit_code() {
        let mut running = start(this_binary_playing("exits with 3")).unwrap();
        let status = ended(&mut running);
        assert_eq!(status.code(), Some(3), "{status}");
        assert!(!ended_by_signal(status));
        // Stopping after the end returns at once and keeps the status.
        running.stop_group();
        running.stop();
        assert_eq!(running.try_wait().unwrap(), Some(status));
    }

    #[test]
    fn a_program_ended_by_a_signal_says_so_where_the_system_has_signals() {
        let mut running = start(this_binary_playing("waits")).unwrap();
        let pid = running.id();
        running.stop();
        let status = running
            .try_wait()
            .unwrap()
            .expect("stop waits for the program");
        assert!(gone_soon(pid), "the program {pid} outlived the stop");
        // On Unix the stop is a signal; Windows has none, and a stopped program exits 1.
        assert_eq!(status.code().is_none(), cfg!(unix), "{status}");
        if status.code().is_none() {
            // It ended with no exit code: a signal ended it.
            assert!(ended_by_signal(status), "{status}");
        } else {
            assert!(!ended_by_signal(status), "{status}");
            cannot_here(
                "a_program_ended_by_a_signal_says_so_where_the_system_has_signals",
                "the system has no signals; a stopped program ends with an exit code",
            );
        }
    }

    #[test]
    fn a_signal_sent_to_a_program_ends_it_where_the_system_can_send_one() {
        let mut guard = StoppedOnDrop(start(this_binary_playing("waits")).unwrap());
        let running = &mut guard.0;
        let sent = send_signal(running.id(), Signal::Terminate);
        // Unix can send a signal to one process; Windows cannot.
        assert_eq!(sent.is_ok(), cfg!(unix), "{sent:?}");
        match sent {
            Ok(()) => {
                let status = ended(running);
                assert!(ended_by_signal(status), "{status}");
            }
            Err(e) => {
                assert_eq!(e.kind(), io::ErrorKind::Unsupported, "{e}");
                cannot_here(
                    "a_signal_sent_to_a_program_ends_it_where_the_system_can_send_one",
                    "a signal cannot be sent to one process",
                );
            }
        }
    }

    #[test]
    fn the_base_environment_is_taken_from_the_one_given() {
        let given = |name: &str| (name == "SystemRoot").then(|| OsString::from(r"C:\Windows"));
        let fixed = base_environment(&|_| None);
        for (name, value) in base_environment(&given) {
            assert!(
                given(name.to_str().unwrap()) == Some(value.clone())
                    || fixed.contains(&(name.clone(), value)),
                "{name:?}"
            );
        }
        // Given every variable, it takes each name once, never the search path nor the
        // user's home: those are the caller's to give or to hold back. Each value is the
        // one given, or one that is the same whatever is given.
        let every = |name: &str| Some(OsString::from(format!("value of {name}")));
        let taken = base_environment(&every);
        let mut names: Vec<&str> = taken.iter().map(|(n, _)| n.to_str().unwrap()).collect();
        for (name, value) in &taken {
            assert!(
                every(name.to_str().unwrap()).as_ref() == Some(value)
                    || fixed.contains(&(name.clone(), value.clone())),
                "{name:?}"
            );
        }
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "{names:?}");
        for held_back in ["PATH", "Path", "HOME", "USERPROFILE"] {
            assert!(!names.contains(&held_back), "{held_back}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_base_environment_is_nothing_on_unix() {
        let every = |name: &str| Some(OsString::from(format!("value of {name}")));
        assert_eq!(base_environment(&|_| None), Vec::new());
        assert_eq!(base_environment(&every), Vec::new());
    }

    /// The tree a program runs in is not searched for a bare name, and only programs and
    /// command files are found: never the parent's `PATHEXT`.
    #[cfg(windows)]
    #[test]
    fn the_base_environment_searches_no_current_folder_and_only_programs_on_windows() {
        fn pairs(given: &dyn Fn(&str) -> Option<OsString>) -> Vec<(String, String)> {
            base_environment(given)
                .into_iter()
                .map(|(n, v)| (n.into_string().unwrap(), v.into_string().unwrap()))
                .collect()
        }
        let pathext = || ("PATHEXT".to_string(), ".COM;.EXE;.BAT;.CMD".to_string());
        let no_current = || {
            (
                "NoDefaultCurrentDirectoryInExePath".to_string(),
                "1".to_string(),
            )
        };
        assert_eq!(pairs(&|_| None), [pathext(), no_current()]);
        let given = |name: &str| match name {
            "PATHEXT" => Some(OsString::from(".COM;.EXE;.BAT;.CMD;.PY;.JS")),
            "SystemRoot" => Some(OsString::from(r"C:\Windows")),
            _ => None,
        };
        assert_eq!(
            pairs(&given),
            [
                ("SystemRoot".to_string(), r"C:\Windows".to_string()),
                pathext(),
                no_current()
            ]
        );
    }

    /// The stop signals on Unix, one by one: tests of what Windows cannot send.
    #[cfg(unix)]
    mod unix_signals {
        use super::*;
        use crate::testing::ignored_at_start;
        use std::os::unix::process::CommandExt;
        use std::path::PathBuf;

        /// The four signals that ask a program to stop, with their names.
        const FOUR: [(Signal, libc::c_int, &str); 4] = [
            (Signal::Interrupt, libc::SIGINT, "INT"),
            (Signal::Terminate, libc::SIGTERM, "TERM"),
            (Signal::Hangup, libc::SIGHUP, "HUP"),
            (Signal::Quit, libc::SIGQUIT, "QUIT"),
        ];

        /// What this process does with each of the four signals, one line each: its name,
        /// then `default`, `ignored` or `caught`, then ` blocked` when this thread blocks it.
        pub(super) fn report() -> String {
            let mut out = String::new();
            // SAFETY: an all-zero set and action are valid C values; each call reads into
            // a value of ours, given a null new value, and changes nothing.
            unsafe {
                let mut blocked: libc::sigset_t = std::mem::zeroed();
                libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &raw mut blocked);
                for (_, number, name) in FOUR {
                    let mut action: libc::sigaction = std::mem::zeroed();
                    assert_eq!(
                        libc::sigaction(number, std::ptr::null(), &raw mut action),
                        0
                    );
                    let what = match action.sa_sigaction {
                        libc::SIG_DFL => "default",
                        libc::SIG_IGN => "ignored",
                        _ => "caught",
                    };
                    let block = if libc::sigismember(&raw const blocked, number) == 1 {
                        " blocked"
                    } else {
                        ""
                    };
                    out.push_str(&format!("{name} {what}{block}\n"));
                }
            }
            out
        }

        /// Sets `command` up so that a program the quit signal ends leaves no core file.
        fn no_core_file(command: &mut Command) {
            // SAFETY: the hook runs in the child between fork and exec; it calls
            // `setrlimit` alone, a plain system call that reads a value on the stack.
            unsafe {
                command.pre_exec(|| {
                    let none = libc::rlimit {
                        rlim_cur: 0,
                        rlim_max: 0,
                    };
                    if libc::setrlimit(libc::RLIMIT_CORE, &raw const none) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }

        /// The program playing `handles stop signals`, started with `ignored` ignored, and
        /// ready; the file it makes when its stop runs.
        fn ready_program(dir: &Path, ignored: Option<Signal>) -> (KilledOnDrop, PathBuf) {
            let ready = dir.join("ready");
            let mut command = this_binary_playing("handles stop signals");
            command.env(PIDS, &ready);
            no_core_file(&mut command);
            if let Some(signal) = ignored {
                ignored_at_start(&mut command, signal).unwrap();
            }
            let mut child = KilledOnDrop(command.spawn().unwrap());
            made_by(&ready, &mut child.0);
            (child, ready.with_extension("stopped"))
        }

        #[test]
        fn each_stop_signal_runs_the_stop_then_ends_the_program_by_that_signal() {
            for (signal, number, name) in FOUR {
                let dir = tempfile::TempDir::new().unwrap();
                let (mut child, stopped) = ready_program(dir.path(), None);
                send_signal(child.0.id(), signal).unwrap();
                let status = child_ended(&mut child.0);
                assert!(ended_by(status, signal), "{name}: {status}");
                assert_eq!(
                    std::os::unix::process::ExitStatusExt::signal(&status),
                    Some(number)
                );
                assert!(stopped.exists(), "{name}: the stop did not run");
            }
        }

        #[test]
        fn a_signal_ignored_at_start_stays_ignored_and_the_others_are_handled() {
            for (i, (ignored, _, ignored_name)) in FOUR.into_iter().enumerate() {
                let (other, _, other_name) = FOUR[(i + 1) % FOUR.len()];
                let dir = tempfile::TempDir::new().unwrap();
                let (mut child, stopped) = ready_program(dir.path(), Some(ignored));
                send_signal(child.0.id(), ignored).unwrap();
                // A caught signal ends the program within milliseconds.
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(500) {
                    assert_eq!(
                        child.0.try_wait().unwrap(),
                        None,
                        "the program ended on {ignored_name}, which was ignored"
                    );
                    std::thread::sleep(PAUSE);
                }
                assert!(!stopped.exists(), "the stop ran on {ignored_name}");
                send_signal(child.0.id(), other).unwrap();
                let status = child_ended(&mut child.0);
                assert!(
                    ended_by(status, other),
                    "{other_name} with {ignored_name} ignored: {status}"
                );
                assert!(stopped.exists(), "{other_name}: the stop did not run");
            }
        }

        /// A program started by [`start`] from one that handles the stop signals begins
        /// with each at its default and none blocked, and with one ignored at the handling
        /// program's start still ignored: as it began before the signals were handled.
        #[test]
        fn a_started_program_begins_with_the_signals_as_a_new_program_does() {
            let all_default = "INT default\nTERM default\nHUP default\nQUIT default\n";
            let hangup_ignored = "INT default\nTERM default\nHUP ignored\nQUIT default\n";
            for (ignored, expected) in [(None, all_default), (Some(Signal::Hangup), hangup_ignored)]
            {
                let dir = tempfile::TempDir::new().unwrap();
                let file = dir.path().join("report");
                let mut command =
                    this_binary_playing("handles stop signals and starts a child that reports");
                command.env(PIDS, &file);
                if let Some(signal) = ignored {
                    ignored_at_start(&mut command, signal).unwrap();
                }
                let mut child = KilledOnDrop(command.spawn().unwrap());
                let status = child_ended(&mut child.0);
                assert!(status.success(), "{status}");
                assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);
            }
        }
    }
}
