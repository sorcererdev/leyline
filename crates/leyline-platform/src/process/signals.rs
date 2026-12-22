//! What a command does when it is asked to stop from outside: on Unix the signals
//! interrupt, terminate, hangup and quit; on Windows the console's control events. See
//! [`super::on_stop_signal`].

#[cfg(unix)]
pub(super) use unix::install;
#[cfg(windows)]
pub(super) use windows::install;

/// What is run once a stop is asked for, before the program ends.
pub(super) type Stop = Box<dyn FnOnce() + Send + 'static>;

#[cfg(unix)]
mod unix {
    use std::io::{self, Read};
    use std::os::fd::{AsRawFd, IntoRawFd};
    use std::os::unix::net::UnixStream;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

    use super::Stop;

    /// The signals that ask a program to stop: interrupt (Ctrl-C), terminate (what `kill`
    /// sends by default), hangup (a closed terminal) and quit (`Ctrl-\`).
    const SIGNALS: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

    /// The end of the socket the handler writes the signal's number to; -1 until
    /// [`install`] has made it. It is never closed: the handler may write to it at any time.
    static WRITE_END: AtomicI32 = AtomicI32::new(-1);

    /// Whether [`install`] has been called: it may be called once.
    static INSTALLED: AtomicBool = AtomicBool::new(false);

    /// The handler, run by the system in whatever thread the signal lands in. It does only
    /// what a handler may do: it writes one byte, the signal's number, to the socket that
    /// the serving thread reads, and leaves `errno` as it found it. A write that cannot be
    /// made (the socket full, which takes hundreds of signals) is dropped: one byte waiting
    /// is enough.
    extern "C" fn heard(signal: libc::c_int) {
        // SAFETY: the place of this thread's `errno` is always valid to read and write.
        let saved = unsafe { *errno_place() };
        // Every signal handled here is below 32, so it fits a byte.
        let byte = u8::try_from(signal).unwrap_or(0);
        let fd = WRITE_END.load(Ordering::Relaxed);
        // SAFETY: `write` is safe in a signal handler; it reads one byte of our stack, and
        // `fd` is the socket's end, open for the life of the process.
        let _ = unsafe { libc::write(fd, (&raw const byte).cast(), 1) };
        // SAFETY: as above.
        unsafe { *errno_place() = saved };
    }

    /// The place of the calling thread's `errno`.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe fn errno_place() -> *mut libc::c_int {
        // SAFETY: the C library's own answer for the calling thread; it takes nothing.
        unsafe { libc::__errno_location() }
    }

    /// The place of the calling thread's `errno`.
    #[cfg(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "dragonfly"
    ))]
    unsafe fn errno_place() -> *mut libc::c_int {
        // SAFETY: the C library's own answer for the calling thread; it takes nothing.
        unsafe { libc::__error() }
    }

    /// The place of the calling thread's `errno`.
    #[cfg(any(target_os = "openbsd", target_os = "netbsd"))]
    unsafe fn errno_place() -> *mut libc::c_int {
        // SAFETY: the C library's own answer for the calling thread; it takes nothing.
        unsafe { libc::__errno() }
    }

    /// What the system does with `signal` now: its action, as `sigaction` gives it.
    fn action_of(signal: libc::c_int) -> io::Result<libc::sighandler_t> {
        // SAFETY: an all-zero `sigaction` is a valid value of the C struct.
        let mut old: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: a null new action only reads the current one into `old`, which is ours.
        if unsafe { libc::sigaction(signal, std::ptr::null(), &raw mut old) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(old.sa_sigaction)
    }

    /// Sets the action for `signal`: [`heard`], or `libc::SIG_DFL` to put the default back.
    fn set_action(signal: libc::c_int, action: libc::sighandler_t) -> io::Result<()> {
        // SAFETY: an all-zero `sigaction` is a valid value of the C struct, with an empty
        // mask and no flag but the one set below.
        let mut new: libc::sigaction = unsafe { std::mem::zeroed() };
        new.sa_sigaction = action;
        // A system call the signal lands in is carried on, not failed: the rest of the
        // program goes on as if no signal had come until the stop is done.
        new.sa_flags = libc::SA_RESTART;
        // SAFETY: `new` is a valid action; the old one is not asked for.
        if unsafe { libc::sigaction(signal, &raw const new, std::ptr::null_mut()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Ends this process by `signal`, with the signal's default action: the default is
    /// put back, the signal let through in this thread, and raised. The parent then sees
    /// the program ended by that signal, as when it was not handled.
    fn end_by(signal: libc::c_int) -> ! {
        let _ = set_action(signal, libc::SIG_DFL);
        // SAFETY: an empty set made and filled by the C library's own calls, then given to
        // `pthread_sigmask` for this thread alone; `raise` takes a plain number.
        unsafe {
            let mut set: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&raw mut set);
            libc::sigaddset(&raw mut set, signal);
            libc::pthread_sigmask(libc::SIG_UNBLOCK, &raw const set, std::ptr::null_mut());
            libc::raise(signal);
        }
        // The default action of each of the four ends the process, so this is not reached;
        // were it reached, the end is the status a shell gives a program a signal ended.
        std::process::exit(128 + signal)
    }

    /// Waits for the first byte on `reader`, then runs `stop` and ends the process by the
    /// signal that byte names. When nothing can be read any more (which the system does
    /// not do while the write end is open), the defaults are put back for `caught`, so
    /// that a signal ends the process as it would have without the handler.
    fn serve(mut reader: UnixStream, caught: &[libc::c_int], stop: Stop) {
        let mut byte = [0u8];
        // `read_exact` reads again when a signal cuts the read short.
        if reader.read_exact(&mut byte).is_err() {
            for signal in caught {
                let _ = set_action(*signal, libc::SIG_DFL);
            }
            return;
        }
        // A stop that panics must not keep the process from ending as the signal asks.
        let _ = catch_unwind(AssertUnwindSafe(stop));
        end_by(libc::c_int::from(byte[0]))
    }

    /// Catches each of [`SIGNALS`] that is at its default, by [`heard`], and starts the
    /// thread that serves them ([`serve`]); see [`crate::process::on_stop_signal`].
    pub(in crate::process) fn install(stop: Stop) -> io::Result<()> {
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "the stop signals are handled already",
            ));
        }
        // A signal ignored when the program started (as under `nohup`) stays ignored; only
        // one at its default is caught.
        let mut caught = Vec::new();
        for signal in SIGNALS {
            if action_of(signal)? == libc::SIG_DFL {
                caught.push(signal);
            }
        }
        if caught.is_empty() {
            return Ok(());
        }
        // Both ends are closed in the programs this one starts.
        let (writer, reader) = UnixStream::pair()?;
        // The handler must never wait for the reader.
        writer.set_nonblocking(true)?;
        let serving = caught.clone();
        std::thread::Builder::new()
            .name("stop signals".to_string())
            .spawn(move || serve(reader, &serving, stop))?;
        WRITE_END.store(writer.as_raw_fd(), Ordering::SeqCst);
        // Kept open for the life of the process: the handler may write to it at any time.
        let _ = writer.into_raw_fd();
        for (i, signal) in caught.iter().enumerate() {
            if let Err(e) = set_action(*signal, heard as *const () as libc::sighandler_t) {
                for set in &caught[..i] {
                    let _ = set_action(*set, libc::SIG_DFL);
                }
                return Err(e);
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    use std::io;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::Stop;

    /// The exit code after a stop, as a shell gives a program an interrupt ended: 128 and
    /// the interrupt's number on Unix, 2.
    const INTERRUPTED: i32 = 130;

    /// Through the `ctrlc` crate, whose handler is the one this program used before the
    /// stop was handled here: proven on the system by the runs of the tests, with no new
    /// code of the console's interface. Its handler counts each event and returns at once;
    /// its own thread runs what is given, so `stop` runs there.
    pub(in crate::process) fn install(stop: Stop) -> io::Result<()> {
        let mut stop = Some(stop);
        ctrlc::try_set_handler(move || {
            if let Some(stop) = stop.take() {
                // A stop that panics must not keep the process from ending.
                let _ = catch_unwind(AssertUnwindSafe(stop));
            }
            std::process::exit(INTERRUPTED);
        })
        .map_err(io::Error::other)
    }
}
