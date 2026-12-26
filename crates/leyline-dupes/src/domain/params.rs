//! The thresholds that decide the families.

// The threshold was settled on one project, httpx, by a reader's judgement of its
// families at 0.5, 0.6, 0.7 and 0.8: 0.8 was the only one at which no family was judged
// not to be copies. The other three are the values the design started from.

/// How many consecutive items of a blank text make one run.
pub const ALIKE_RUN: usize = 5;
/// The lowest likeness at which two definitions are alike.
pub const ALIKE_THRESHOLD: f64 = 0.8;
/// The smallest whole size of a definition compared for likeness.
pub const ALIKE_MIN_SIZE: u64 = 50;
/// The share of literal marks, among identifiers and marks, from which a definition is
/// mostly values.
pub const VALUES_SHARE: f64 = 0.5;

/// What decides the families.
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    /// The smallest whole size of a definition in an exact set.
    pub min_size: u64,
    /// The smallest whole size of a definition compared for likeness.
    pub alike_min_size: u64,
    /// The lowest likeness at which two definitions are alike.
    pub threshold: f64,
    /// The share of values from which a definition is mostly values.
    pub values_share: f64,
}

impl Params {
    /// The constants of this crate, with the caller's floor for exact sets.
    pub fn new(min_size: u64) -> Params {
        Params {
            min_size,
            alike_min_size: ALIKE_MIN_SIZE,
            threshold: ALIKE_THRESHOLD,
            values_share: VALUES_SHARE,
        }
    }
}
