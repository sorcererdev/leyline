//! Which of a user's records is a project's.

use crate::domain::ids::RecordId;

/// What is known of the project that a folder is of.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Known {
    /// It has this record.
    This(RecordId),
    /// It has none yet.
    New {
        /// The records that may be this project's and do not surely fit, by id: with the same
        /// first commit or the same remote address and not both, or once known in this very
        /// folder. Two histories can be joined later and never parted, so it is for the
        /// person to say.
        alike: Vec<RecordId>,
    },
}
