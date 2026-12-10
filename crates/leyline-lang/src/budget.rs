//! A wall-clock budget for analysing one file.
//!
//! A budget only ever makes an analysis fail: work that finishes in time gives the
//! same result as with no budget at all.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// A deadline and the duration it was set for, or none.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    deadline: Option<Instant>,
    /// How long from its start the deadline is: None for an unlimited budget.
    duration: Option<Duration>,
}

impl Budget {
    /// A budget that is never exceeded.
    pub fn unlimited() -> Budget {
        Budget {
            deadline: None,
            duration: None,
        }
    }

    /// `s` seconds from now: the clock starts when this is called. Zero, a negative
    /// number or NaN is a budget already spent; a budget too large to represent as a
    /// deadline, such as infinity, is unlimited.
    pub fn seconds(s: f64) -> Budget {
        if s.is_nan() || s <= 0.0 {
            return Budget::lasting(Duration::ZERO);
        }
        match Duration::try_from_secs_f64(s) {
            Ok(d) => Budget::lasting(d),
            Err(_) => Budget::unlimited(),
        }
    }

    /// A budget of `duration` from now; unlimited when the deadline cannot be represented.
    fn lasting(duration: Duration) -> Budget {
        match Instant::now().checked_add(duration) {
            Some(deadline) => Budget {
                deadline: Some(deadline),
                duration: Some(duration),
            },
            None => Budget::unlimited(),
        }
    }

    /// The same duration, starting now. An unlimited budget stays unlimited.
    pub fn restarted(&self) -> Budget {
        match self.duration {
            Some(d) => Budget::lasting(d),
            None => Budget::unlimited(),
        }
    }

    /// Whether the deadline has passed.
    pub fn exceeded(&self) -> bool {
        self.deadline.is_some_and(|d| Instant::now() >= d)
    }
}

/// The analysis was given up because its budget was exceeded.
#[derive(Debug, PartialEq, Eq)]
pub struct OverBudget;

/// How many nodes the engine's own passes visit between two looks at the clock.
pub(crate) const NODES_PER_CHECK: u32 = 4096;

/// Counts the nodes the engine's passes visit, across all of a file's passes, and
/// looks at the clock every [`NODES_PER_CHECK`] of them.
pub(crate) struct Meter {
    budget: Budget,
    count: Cell<u32>,
}

impl Meter {
    pub(crate) fn new(budget: Budget) -> Meter {
        Meter {
            budget,
            count: Cell::new(0),
        }
    }

    pub(crate) fn budget(&self) -> Budget {
        self.budget
    }

    /// Looks at the clock now.
    pub(crate) fn check(&self) -> Result<(), OverBudget> {
        if self.budget.exceeded() {
            Err(OverBudget)
        } else {
            Ok(())
        }
    }

    /// Counts one node; `Err` once the budget is found exceeded.
    pub(crate) fn tick(&self) -> Result<(), OverBudget> {
        let count = self.count.get() + 1;
        if count < NODES_PER_CHECK {
            self.count.set(count);
            return Ok(());
        }
        self.count.set(0);
        self.check()
    }
}
