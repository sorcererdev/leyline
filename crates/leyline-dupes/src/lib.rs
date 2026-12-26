//! Families of copies among the definitions of one revision, at four levels: identical,
//! the same but for names, the same but for names and values, and alike.
//!
//! Plain values in, families out; [`definitions`] reads them from the store and a parse
//! of each file.

pub mod domain;
pub mod error;
pub mod usecases;

pub use domain::alike::alike_pairs;
pub use domain::def::{Def, Level};
pub use domain::exact::{ExactSet, exact_sets, mostly_values, whole_sizes};
pub use domain::params::{ALIKE_MIN_SIZE, ALIKE_RUN, ALIKE_THRESHOLD, Params, VALUES_SHARE};
pub use domain::report::{Family, Member, Report, Section, report};
pub use error::GatherError;
pub use usecases::gather::{definitions, definitions_with, join};
