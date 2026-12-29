//! The system's clock, as a command reads it to time its steps.

use std::time::Instant;

use crate::ports::clock::Clock;

/// [`Clock`] as the system keeps it, never going back.
pub(crate) struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}
