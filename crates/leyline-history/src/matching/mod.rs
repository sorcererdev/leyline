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
mod passes;
mod referenced;
mod renames;
mod similar;
mod state;

use sorcerer_leyline_lang::{ParsedFile, Renames};
use sorcerer_leyline_store::{EventKind, LineageId};

pub(crate) use classes::prefixes;
use state::State;

use std::cell::Cell;

/// How much work matching did on this thread, for tests that check it grows linearly.
#[doc(hidden)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct MatchWork {
    /// Walks of a parsed definition: `shape_under`, `identifiers`, `shingles`.
    pub walks: u64,
    /// Of those, `shape_under` walks.
    pub shape_walks: u64,
    /// Index entries looked at while linking pairs of equal hashes.
    pub probes: u64,
    /// Pairs scored for similarity or member overlap.
    pub scored: u64,
    /// Scored pairs kept, to be sorted and linked.
    pub kept: u64,
    /// Links the last pass made, members a container carried left out.
    pub referenced: u64,
}

thread_local! {
    static WORK: Cell<MatchWork> = const { Cell::new(MatchWork { walks: 0, shape_walks: 0, probes: 0, scored: 0, kept: 0, referenced: 0 }) };
}

/// The work counted on this thread so far.
#[doc(hidden)]
pub fn match_work_on_this_thread() -> MatchWork {
    WORK.with(Cell::get)
}

pub(crate) fn count(f: impl FnOnce(&mut MatchWork)) {
    WORK.with(|w| {
        let mut v = w.get();
        f(&mut v);
        w.set(v);
    });
}

/// One side of a comparison: the files that differ, as they are on that side.
pub struct Side<'a> {
    pub files: Vec<SideFile<'a>>,
}

pub struct SideFile<'a> {
    pub path: String,
    pub parsed: ParsedFile<'a>,
    /// On the old side: the lineage of each definition. Empty on the new side.
    pub lineages: Vec<LineageId>,
}

/// What became of one definition of the new side.
#[derive(Clone, PartialEq, Debug)]
pub struct Outcome {
    /// Into `new.files[file].parsed.defs().defs`.
    pub file: usize,
    pub index: usize,
    pub origin: Origin,
    /// Events for this definition's lineage in this commit: `moved` or
    /// `moved_with_parent`, `renamed`, one content event, `reordered`, each when it
    /// applies.
    pub events: Vec<EventDraft>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Origin {
    /// It continues an old definition; `guess` is the score, above 0 and at most 1, when
    /// the link is a guess.
    Continues {
        old_file: usize,
        old_index: usize,
        guess: Option<f64>,
    },
    /// It is new; `copied_from` is an old definition that survives with the same `shape`.
    Created { copied_from: Option<(usize, usize)> },
}

#[derive(Clone, PartialEq, Debug)]
pub struct EventDraft {
    pub kind: EventKind,
    /// For `identifiers_changed`: the old and new identifiers that differ, less those
    /// this commit renamed. Empty for every other kind.
    pub renaming: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct Matching {
    /// One per new definition, in (file, index) order.
    pub outcomes: Vec<Outcome>,
    /// Old definitions nothing continues, in (file, index) order.
    pub deleted: Vec<(usize, usize)>,
    /// What this commit renamed: the renames given, and those found by the passes that
    /// do not guess.
    pub renames: Renames,
}

/// A question to a ParsedFile ran out of budget; `path` is the file it was asked of.
#[derive(thiserror::Error, Clone, PartialEq, Eq, Debug)]
pub enum MatchError {
    #[error("{path} took too long to analyse while matching")]
    OverBudget { path: String },
}

/// What became of every definition of `new`, against `old`.
pub fn match_commit(old: &Side, new: &Side) -> Result<Matching, MatchError> {
    match_with(old, new, &[], Renames::default())
}

/// A pair already known before matching.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GivenPair {
    /// An old (file, index), in the caller's order.
    pub old: (usize, usize),
    /// A new (file, index), likewise.
    pub new: (usize, usize),
    /// Some when the link is a guess. A guessed pair records no rename, and its Outcome
    /// carries this score (the lower, if the matcher has its own).
    pub guess: Option<f64>,
}

/// The same, starting from pairs already known and renames already known.
/// `match_commit` is this with neither.
///
/// A pair naming a definition that does not exist, or one already named by an earlier
/// pair, is ignored. The renames given take precedence over any found. A guessed pair
/// shows no rename: neither its own name nor, for a module, its module names explain
/// any other definition's change.
pub fn match_with(
    old: &Side,
    new: &Side,
    paired: &[GivenPair],
    renames: Renames,
) -> Result<Matching, MatchError> {
    let mut st = State::new(old, new, renames);
    st.pair_given(paired);
    st.kept();
    st.same_tree();
    st.same_shape();
    st.derive_renames();
    st.same_shape_after_renames()?;
    st.similar()?;
    st.follow()?;
    // The last pass may only add links: none made so far changes, nor the renames.
    #[cfg(debug_assertions)]
    let before = (
        st.links_old.clone(),
        st.links_new.clone(),
        st.book.current(),
    );
    st.referenced()?;
    #[cfg(debug_assertions)]
    {
        let (old, new, renames) = before;
        let same = |was: &[Vec<Option<state::Link>>], now: &[Vec<Option<state::Link>>]| {
            was.iter()
                .flatten()
                .zip(now.iter().flatten())
                .all(|(w, n)| match (w, n) {
                    (Some(w), Some(n)) => {
                        w.other == n.other && w.guess.map(f64::to_bits) == n.guess.map(f64::to_bits)
                    }
                    (Some(_), None) => false,
                    (None, _) => true,
                })
        };
        assert!(same(&old, &st.links_old), "the last pass changed a link");
        assert!(same(&new, &st.links_new), "the last pass changed a link");
        let now = st.book.current();
        assert!(
            renames.names == now.names && renames.modules == now.modules,
            "the last pass changed the renames"
        );
    }
    st.finish()
}

impl State<'_, '_> {
    /// Step 7 and the events: the outcomes, in the caller's order.
    fn finish(mut self) -> Result<Matching, MatchError> {
        let renames = self.book.current();
        let copies = self.copies();
        let mut outcomes = Vec::new();
        for caller_file in 0..self.new.files.len() {
            let file = self.new.canon[caller_file];
            for index in 0..self.new.files[file].defs.len() {
                let at = (file, index);
                let origin = match self.new_link(at) {
                    Some(link) => Origin::Continues {
                        old_file: self.old.caller[link.other.0],
                        old_index: link.other.1,
                        guess: link.guess,
                    },
                    None => Origin::Created {
                        copied_from: copies.get(&at).map(|&(f, i)| (self.old.caller[f], i)),
                    },
                };
                let events = match self.new_link(at) {
                    Some(link) => self.events(link.other, at, &renames)?,
                    None => Vec::new(),
                };
                outcomes.push(Outcome {
                    file: caller_file,
                    index,
                    origin,
                    events,
                });
            }
        }
        let mut deleted = Vec::new();
        for caller_file in 0..self.old.files.len() {
            let file = self.old.canon[caller_file];
            for index in 0..self.old.files[file].defs.len() {
                if self.old_link((file, index)).is_none() {
                    deleted.push((caller_file, index));
                }
            }
        }
        Ok(Matching {
            outcomes,
            deleted,
            renames,
        })
    }
}
