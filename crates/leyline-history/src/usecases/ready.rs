//! The languages of the files about to be parsed, made ready through the grammars port.

use sorcerer_leyline_lang::domain::ready::Ready;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use crate::error::Error;

/// Each of `languages` ready to parse, in order, each language asked of `grammars` once.
/// Called with the languages of the files about to be parsed and of no other, before
/// the parsing starts: the first language whose grammar cannot be had fails the call,
/// and nothing is parsed. Languages are told apart by identity, not by name, so a
/// language made for a test is never taken for the registered one of its name.
pub(crate) fn ready_each<G: Grammars + ?Sized>(
    grammars: &G,
    languages: impl IntoIterator<Item = &'static Language>,
) -> Result<Vec<&'static Ready>, Error> {
    let mut asked: Vec<(&'static Language, &'static Ready)> = Vec::new();
    let mut out = Vec::new();
    for language in languages {
        let known = asked.iter().find(|(l, _)| std::ptr::eq(*l, language));
        let ready = match known {
            Some((_, ready)) => *ready,
            None => {
                let ready = grammars.ready(language)?;
                asked.push((language, ready));
                ready
            }
        };
        out.push(ready);
    }
    Ok(out)
}
