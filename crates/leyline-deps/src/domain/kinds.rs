//! The kind of use a name of a file is, read from the syntax by the queries of the
//! language's data: what a call calls, and what a base of a class names.

use std::collections::BTreeMap;

use sorcerer_leyline_lang::budget::OverBudget;
use sorcerer_leyline_lang::domain::parsed::ParsedFile;

use super::bases::bases_of;

/// What kind of use a name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Inside a node that binds names.
    Import,
    /// The name a call calls.
    Call,
    /// The name a base of a class designates.
    Inherits,
    /// Any other use.
    Other,
}

/// The kind of each name of `file` the two queries find, by its first byte: `Call` for
/// each `callee` of `calls`, `Inherits` for the `name` of each base `bases` gives
/// ([`bases_of`]); a byte that is both is `Call`. Other names are absent, and so is
/// every name when neither query is given.
pub fn kinds_of(
    file: &ParsedFile,
    calls: Option<&str>,
    bases: Option<&str>,
) -> Result<BTreeMap<usize, Kind>, OverBudget> {
    let mut kinds = BTreeMap::new();
    if let Some(query) = bases {
        for base in bases_of(file, query)? {
            if let Some(name) = base.name {
                kinds.insert(name.start, Kind::Inherits);
            }
        }
    }
    // After the bases, so that a call in a list of bases is a call.
    if let Some(query) = calls {
        for callee in file.captured(query, "callee")? {
            kinds.insert(callee.start, Kind::Call);
        }
    }
    Ok(kinds)
}
