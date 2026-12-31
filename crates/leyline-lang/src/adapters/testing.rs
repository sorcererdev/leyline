//! For tests, in this crate and the others: the grammars, and a registered language
//! ready by its name.

use crate::adapters::compiled_in::CompiledIn;
use crate::domain::ready::Ready;
use crate::domain::registry::by_name;
use crate::ports::grammars::Grammars;

/// The grammars the tests parse with.
pub fn grammars() -> &'static impl Grammars {
    static GRAMMARS: CompiledIn = CompiledIn;
    &GRAMMARS
}

/// The registered language `name`, ready to parse. Panics on a name that is not
/// registered, or whose grammar cannot be had.
pub fn ready(name: &str) -> &'static Ready {
    let language = by_name(name).unwrap_or_else(|| panic!("no registered language {name}"));
    grammars().ready(language).unwrap_or_else(|e| panic!("{e}"))
}
