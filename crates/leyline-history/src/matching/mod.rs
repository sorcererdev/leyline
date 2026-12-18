//! Matching one commit: given the files that differ between a commit and its parent, as
//! they were and as they are, what became of every definition. A pure function: no git
//! and no store.
//!
//! The passes, in order (design 6.3): kept by address; equal `tree`, containers first;
//! equal `shape`; the renames found so far; equal `shape` after renames, repeated; and
//! similarity, the first pass that guesses; then a container nothing matched follows its
//! members, as a guess; last, what the users of a name did links a pair the others left,
//! as a guess. What is left is created or deleted. Files are taken in path order
//! whatever order the caller gives them, and reported in the caller's.

mod classes;
mod events;
mod follow;
mod input;
mod outcome;
mod passes;
mod pipeline;
mod referenced;
mod renames;
mod similar;
mod state;
mod work;

pub(crate) use classes::prefixes;
pub use input::{GivenPair, Side, SideFile};
pub use outcome::{EventDraft, MatchError, Matching, Origin, Outcome};
pub use pipeline::{match_commit, match_with};
use work::count;
pub use work::{MatchWork, match_work_on_this_thread};
