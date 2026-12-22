//! What the testkit's stand-in program asks of the system.
//!
//! This file is not a module of the platform crate. The stand-in program
//! (`crates/leyline-testkit/src/bin/leyline-stand-in.rs`) includes it by path, and the
//! testkit's build script compiles that program with bare `rustc`: so it uses the standard
//! library only, and where the standard library has no call for a need, the system's own
//! function is declared by hand below. It lives here because every question put to the
//! system lives in this crate.

use std::io;
use std::path::{Path, PathBuf};

/// What the program notes of the process that started it as its very first act, before
/// anything slow, so that a parent that ends early is not missed.
pub struct Start {
    /// The parent's id at start.
    #[cfg(unix)]
    id: u32,
}

impl Start {
    /// Notes what is cheap to note of the parent, at once.
    ///
    /// On Unix it keeps the parent's id (one call that cannot fail). On Windows it notes
    /// nothing: finding the parent there takes a snapshot of every process, which only
    /// [`Parent::watch`] takes, and only when a step needs it.
    pub fn note() -> Start {
        Start::here()
    }

    #[cfg(unix)]
    fn here() -> Start {
        Start {
            id: std::os::unix::process::parent_id(),
        }
    }

    #[cfg(windows)]
    fn here() -> Start {
        Start {}
    }
}

/// The process that started this one, made ready to ask whether it still runs.
pub struct Parent {
    #[cfg(unix)]
    id: u32,
    /// The parent opened to wait on it; `None` when it could not be found or opened.
    #[cfg(windows)]
    handle: Option<windows::Handle>,
}

impl Parent {
    /// Makes ready to ask whether the process that started this one still runs.
    ///
    /// On Unix it keeps the parent's id that `start` noted at the very start. On Windows it
    /// finds the parent's id in a snapshot of the system's processes and opens that process
    /// with the right to wait on it; a process that is not running cannot be opened, so this
    /// is called before the program's first step, while a parent that waits on it runs.
    pub fn watch(start: Start) -> Parent {
        Parent::here(start)
    }

    #[cfg(unix)]
    fn here(start: Start) -> Parent {
        Parent { id: start.id }
    }

    #[cfg(windows)]
    fn here(_start: Start) -> Parent {
        Parent {
            handle: windows::open_parent(),
        }
    }

    /// Whether the process that started this one still runs.
    ///
    /// On Unix it compares the parent's id now with the one noted at start: when a parent
    /// ends, the system hands its children to another process, so the id changes. On Windows
    /// it asks, without waiting, whether the opened parent has ended. When the parent could
    /// not be found or opened, the answer there is always that it runs.
    pub fn still_running(&self) -> bool {
        self.runs()
    }

    #[cfg(unix)]
    fn runs(&self) -> bool {
        std::os::unix::process::parent_id() == self.id
    }

    #[cfg(windows)]
    fn runs(&self) -> bool {
        self.handle.as_ref().is_none_or(windows::Handle::not_ended)
    }
}

/// Ends this program the way a signal ends a program.
///
/// On Unix it sends this process `SIGKILL`, as a script's `kill -9 $$` does. Windows has no
/// signals: there it ends the program with exit code 1, and the tests that need a signal's
/// ending say through `testing::cannot_here` that they cannot run there.
pub fn end_as_by_a_signal() -> ! {
    end_here()
}

#[cfg(unix)]
fn end_here() -> ! {
    // SAFETY: `kill` is the C library's function of that name, which the standard library
    // already links; `pid_t` and `int` are `i32` on every Unix the workspace builds for.
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    // Never 0 or a negative id, which would reach a whole process group.
    if let Ok(pid) = i32::try_from(std::process::id())
        && pid > 0
    {
        // SAFETY: sending a signal to this process reads and writes no memory.
        unsafe {
            kill(pid, SIGKILL);
        }
    }
    // `SIGKILL` cannot be caught, so this is reached only if the signal could not be sent.
    std::process::abort()
}

#[cfg(windows)]
fn end_here() -> ! {
    std::process::exit(1)
}

/// The path of the file `path` names, every link followed, as an absolute path.
///
/// On Unix and on Windows it is the standard library's `canonicalize`. On Windows the path
/// answered starts with `\\?\`, which every file call of the standard library takes.
pub fn real_path(path: &Path) -> io::Result<PathBuf> {
    std::fs::canonicalize(path)
}

/// Opens the file at `path` for writing as a program that saves it does, made when missing
/// and emptied: while the file is open, no other program may open it.
///
/// On Unix that is an ordinary open: the system has no such hold, so others may still read
/// the file. On Windows the file is opened sharing nothing (share mode 0), as many editors
/// and office programs save: another program's open of it fails with a sharing violation
/// until it is closed.
pub fn open_for_saving(path: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    share_nothing(&mut options);
    options.open(path)
}

#[cfg(unix)]
fn share_nothing(_options: &mut std::fs::OpenOptions) {}

#[cfg(windows)]
fn share_nothing(options: &mut std::fs::OpenOptions) {
    use std::os::windows::fs::OpenOptionsExt;
    options.share_mode(0);
}

/// Takes away from the file at `path` the right to be run, and leaves its other rights.
///
/// On Unix it clears the three execute bits of the file's mode (a link is followed).
/// Windows keeps no right to run in a file: there it only checks that the file is there.
pub fn drop_right_to_run(path: &Path) -> io::Result<()> {
    drop_right_here(path)
}

#[cfg(unix)]
fn drop_right_here(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path)?.permissions().mode();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & !0o111))
}

#[cfg(windows)]
fn drop_right_here(path: &Path) -> io::Result<()> {
    std::fs::metadata(path).map(|_| ())
}

/// Makes at `to` a symbolic link with the same target as the link `link`.
///
/// On Unix the new link holds the same target text. On Windows a link to a folder and a link
/// to a file are of different kinds: the kind is that of what `link` leads to (a file link
/// when it leads nowhere), and making either needs a right the machine may lack.
pub fn copy_link(link: &Path, to: &Path) -> io::Result<()> {
    let target = std::fs::read_link(link)?;
    copy_link_here(link, &target, to)
}

#[cfg(unix)]
fn copy_link_here(_link: &Path, target: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, to)
}

#[cfg(windows)]
fn copy_link_here(link: &Path, target: &Path, to: &Path) -> io::Result<()> {
    if std::fs::metadata(link).is_ok_and(|m| m.is_dir()) {
        std::os::windows::fs::symlink_dir(target, to)
    } else {
        std::os::windows::fs::symlink_file(target, to)
    }
}

/// The parent process on Windows, through functions of `kernel32` declared by hand.
#[cfg(windows)]
mod windows {
    /// `PROCESSENTRY32W` of `tlhelp32.h`: one process of a snapshot.
    #[repr(C)]
    #[allow(dead_code)] // The system writes every field; the program reads two.
    struct ProcessEntry {
        size: u32,
        usage: u32,
        process_id: u32,
        default_heap_id: usize,
        module_id: u32,
        threads: u32,
        parent_process_id: u32,
        priority_base: i32,
        flags: u32,
        exe_file: [u16; 260],
    }

    // SAFETY: these are the documented functions of `kernel32`, which the standard library
    // already links, with their documented arguments; a `HANDLE` is pointer-sized, as
    // `isize` is, and `BOOL` is `i32`.
    #[link(name = "kernel32")]
    #[allow(non_snake_case, reason = "the system's own names")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> isize;
        fn Process32FirstW(snapshot: isize, entry: *mut ProcessEntry) -> i32;
        fn Process32NextW(snapshot: isize, entry: *mut ProcessEntry) -> i32;
        fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> isize;
        fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }

    const TH32CS_SNAPPROCESS: u32 = 0x2;
    const INVALID_HANDLE_VALUE: isize = -1;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_OBJECT_0: u32 = 0;

    /// An open process, closed when dropped.
    pub struct Handle(isize);

    impl Handle {
        /// Whether the process has not ended: a wait of no time on it does not succeed.
        pub fn not_ended(&self) -> bool {
            // SAFETY: the handle is open, and a wait of 0 ms only reads its state.
            unsafe { WaitForSingleObject(self.0, 0) != WAIT_OBJECT_0 }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle is open and closed once, here.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// The parent of this process, opened with the right to wait on it.
    pub fn open_parent() -> Option<Handle> {
        let parent = parent_id()?;
        // SAFETY: plain values in, a handle or 0 out.
        let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, parent) };
        (handle != 0).then(|| Handle(handle))
    }

    /// The id of the process that started this one, read from a snapshot of all processes.
    fn parent_id() -> Option<u32> {
        let own = std::process::id();
        // SAFETY: plain values in, a handle or `INVALID_HANDLE_VALUE` out.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let snapshot = Handle(snapshot);
        // SAFETY: an all-zero `ProcessEntry` is valid (integers and an array of them).
        let mut entry: ProcessEntry = unsafe { std::mem::zeroed() };
        entry.size = u32::try_from(std::mem::size_of::<ProcessEntry>()).ok()?;
        // SAFETY: the snapshot is open and `entry` is a writable `PROCESSENTRY32W` whose
        // `dwSize` is set, as both functions require.
        let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
        while more {
            if entry.process_id == own {
                return Some(entry.parent_process_id);
            }
            // SAFETY: as above.
            more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
        }
        None
    }
}
