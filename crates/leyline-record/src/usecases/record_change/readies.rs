//! The languages of the texts about to be parsed, made ready through the grammars port.

use sorcerer_leyline_lang::domain::ready::Ready;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_lang::ports::grammars::{Grammars, NoGrammar};

/// The languages made ready so far in one piece of work, each asked of `grammars` once.
/// A language is asked for only when a text of it is about to be parsed. Languages are told
/// apart by identity, not by name, so a language made for a test is never taken for the
/// registered one of its name.
pub(super) struct Readies<'g, G: Grammars + ?Sized> {
    grammars: &'g G,
    asked: Vec<(&'static Language, &'static Ready)>,
}

impl<'g, G: Grammars + ?Sized> Readies<'g, G> {
    pub fn new(grammars: &'g G) -> Readies<'g, G> {
        Readies {
            grammars,
            asked: Vec::new(),
        }
    }

    pub fn ready(&mut self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        if let Some((_, ready)) = self.asked.iter().find(|(l, _)| std::ptr::eq(*l, language)) {
            return Ok(ready);
        }
        let ready = self.grammars.ready(language)?;
        self.asked.push((language, ready));
        Ok(ready)
    }
}
