//! The passes run in order, and the outcomes they are turned into.

use sorcerer_leyline_lang::domain::renames::Renames;

use super::input::{GivenPair, Side};
use super::outcome::{Matching, Origin, Outcome};
use super::state::State;
use crate::error::MatchError;

/// What became of every definition of `new`, against `old`.
pub fn match_commit(old: &Side, new: &Side) -> Result<Matching, MatchError> {
    match_with(old, new, &[], Renames::default())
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
        let same = |was: &[Vec<Option<super::state::Link>>],
                    now: &[Vec<Option<super::state::Link>>]| {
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
