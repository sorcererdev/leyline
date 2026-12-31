//! Where each language's grammar is, and whether it is on the machine.

use sorcerer_leyline_lang::domain::registry::Language;

use crate::domain::reports::doctor::GrammarFound;

/// Tells where a language's grammar library is and whether it is there, by looking only:
/// nothing is fetched, built or loaded to tell.
pub(crate) trait GrammarStates {
    fn state(&self, language: &'static Language) -> GrammarFound;
}
