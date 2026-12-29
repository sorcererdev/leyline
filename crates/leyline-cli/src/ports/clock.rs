//! The time a command reads, to say how long its steps took.

use std::time::Instant;

/// The clock a command reads the time from. The time read only says how long a step took
/// (rename's two checks); no answer depends on it.
pub(crate) trait Clock {
    /// Now, on a clock that never goes back: one read before a step and one after give
    /// how long it took.
    fn now(&self) -> Instant;
}
