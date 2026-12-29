//! The bell the three threads share: the main thread and the interrupt stop the command
//! with it, the reach's thread rings it to ask for an answer, and the answering thread
//! waits on it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How often a wait looks whether the bell has rung or the command stops.
pub(crate) const LOOK: Duration = Duration::from_millis(100);

/// What ends the answering thread's wait: the command stopping, or an answer asked for.
#[derive(Default)]
pub(crate) struct Bell {
    /// The command is stopping.
    stopped: AtomicBool,
    /// The wait for a change is to end: set with `stopped`, and by [`Bell::ring`].
    rung: AtomicBool,
}

impl Bell {
    /// The command is stopping: the threads end, once what they are doing is done.
    /// Whether it was stopping already.
    pub(crate) fn stop(&self) -> bool {
        let already = self.stopped.swap(true, Ordering::SeqCst);
        self.rung.store(true, Ordering::SeqCst);
        already
    }

    /// Asks the answering thread for an answer, as a change would.
    pub(crate) fn ring(&self) {
        self.rung.store(true, Ordering::SeqCst);
    }

    /// The flag set when the bell rings, or the command stops: what ends a wait for a
    /// change.
    pub(crate) fn rung(&self) -> &AtomicBool {
        &self.rung
    }

    /// Clears a ring, once the wait it ended is over.
    pub(crate) fn clear_ring(&self) {
        self.rung.store(false, Ordering::SeqCst);
    }

    /// The flag set when the command is stopping.
    pub(crate) fn stopped(&self) -> &AtomicBool {
        &self.stopped
    }

    /// Whether the command is stopping.
    pub(crate) fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}
