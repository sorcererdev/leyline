//! The crate's error: why the definitions of a revision cannot be had.

use std::fmt;

use sorcerer_leyline_lang::ports::grammars::NoGrammar;

/// Why the definitions of a revision cannot be had.
#[derive(Debug)]
pub enum GatherError {
    History(sorcerer_leyline_history::error::Error),
    /// The parse of this file does not give the definitions the store has for it.
    Differs {
        path: String,
    },
    /// This file ran over its budget.
    OverBudget {
        path: String,
    },
    /// The grammar of a language whose files are to be parsed cannot be had.
    NoGrammar(NoGrammar),
}

impl fmt::Display for GatherError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GatherError::History(e) => e.fmt(f),
            GatherError::Differs { path } => write!(
                f,
                "{path}: the parse does not give the definitions the store has for it"
            ),
            GatherError::OverBudget { path } => write!(f, "{path} ran over its file budget"),
            GatherError::NoGrammar(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for GatherError {}

impl From<sorcerer_leyline_history::error::Error> for GatherError {
    fn from(e: sorcerer_leyline_history::error::Error) -> GatherError {
        GatherError::History(e)
    }
}

impl From<NoGrammar> for GatherError {
    fn from(e: NoGrammar) -> GatherError {
        GatherError::NoGrammar(e)
    }
}
