//! The grammars compiled into the program, as the port gives them.

use std::sync::OnceLock;

use crate::domain::ready::Ready;
use crate::domain::registry::{Language, all, compiled_grammar};
use crate::ports::grammars::{Grammars, NoGrammar};

/// The grammars compiled into the program: each registered language is made ready once
/// for the process, by whichever thread asks first, and kept.
pub struct CompiledIn;

impl Grammars for CompiledIn {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        static READY: OnceLock<Vec<OnceLock<Ready>>> = OnceLock::new();
        let registered = all();
        let no = |why: &str| NoGrammar {
            language: language.name,
            why: why.to_string(),
        };
        let index = registered
            .iter()
            .position(|l| std::ptr::eq(l, language))
            .ok_or_else(|| no("it is not a registered language"))?;
        let slots = READY.get_or_init(|| registered.iter().map(|_| OnceLock::new()).collect());
        if let Some(ready) = slots[index].get() {
            return Ok(ready);
        }
        let grammar =
            compiled_grammar(language.name).ok_or_else(|| no("none is compiled in for it"))?;
        Ok(slots[index].get_or_init(|| Ready::make(language, grammar)))
    }
}

/// Transitional, while crates still take a language's data where they parse: the data
/// turns into the language ready that parses it. A registered language turns into the
/// compiled-in one; a language made for a test into the one it was made with. Any other
/// is a panic naming it, never another language's rules. Gone with the feature `strict`.
#[cfg(not(feature = "strict"))]
impl std::ops::Deref for Language {
    type Target = Ready;

    fn deref(&self) -> &Ready {
        if let Some(made) = self.made_for_test() {
            return made;
        }
        let registered = crate::domain::registry::by_name(self.name)
            .filter(|l| std::ptr::eq(*l, self))
            .unwrap_or_else(|| {
                panic!(
                    "the {} language is neither registered nor made for a test, so it \
                     cannot be made ready",
                    self.name
                )
            });
        CompiledIn
            .ready(registered)
            .unwrap_or_else(|e| panic!("{e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::CompiledIn;
    use crate::domain::registry::{TEST_GRAMMAR, by_name};
    use crate::ports::grammars::Grammars;

    #[test]
    fn a_language_is_made_ready_once() {
        let language = by_name(TEST_GRAMMAR).unwrap();
        let first = CompiledIn.ready(language).unwrap();
        let again = CompiledIn.ready(language).unwrap();
        assert!(std::ptr::eq(first, again));
        assert!(std::ptr::eq(first.language(), language));
    }

    #[test]
    fn a_language_that_is_not_registered_has_no_compiled_in_grammar() {
        let config = "name = \"synthetic\"\nfiles = [\"*.syn\"]\nignore = []\n\
                      normalization_version = 1\nidentifiers = [\"identifier\"]\n\
                      comments = [\"comment\"]\ncontainers = []\n\
                      transparent = [\"module\"]\nwiden_to = []\nmerge_adjacent = []\n\
                      keep_name = []\n";
        let grammar = CompiledIn.ready(by_name(TEST_GRAMMAR).unwrap()).unwrap();
        let made: &'static crate::Ready =
            Box::leak(Box::new(crate::for_test("synthetic", grammar, config, "")));
        let data = made.language();
        let no = CompiledIn.ready(data).err().unwrap();
        assert_eq!(no.language, "synthetic");
        assert_eq!(no.why, "it is not a registered language");
    }
}
