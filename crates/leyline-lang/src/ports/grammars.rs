//! The port through which a language ready to parse is had: a language's data in, the
//! language with its grammar out, or why its grammar could not be had.

use std::fmt;

use crate::domain::ready::Ready;
use crate::domain::registry::Language;

/// Gives a language ready to parse for a language's data. Asked from many threads at
/// once; each language is made ready once for the life of the process, so every ask
/// gives the same one.
pub trait Grammars: Sync {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar>;
}

/// Why a language's grammar could not be had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoGrammar {
    pub language: &'static str,
    pub why: String,
}

impl fmt::Display for NoGrammar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the {} grammar could not be had: {}",
            self.language, self.why
        )
    }
}

impl std::error::Error for NoGrammar {}

#[cfg(test)]
mod tests {
    use super::NoGrammar;

    #[test]
    fn no_grammar_says_which_and_why() {
        let no = NoGrammar {
            language: "synthetic",
            why: "it is not compiled in".to_string(),
        };
        assert_eq!(
            no.to_string(),
            "the synthetic grammar could not be had: it is not compiled in"
        );
    }
}
