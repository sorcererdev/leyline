//! The system's clock: the one place the command line reads it.

use std::time::Instant;

use crate::ports::clock::Clock;

/// [`Clock`] as the system keeps it, never going back.
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
