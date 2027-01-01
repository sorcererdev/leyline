//! The bases a class names, as the language's `bases` query captures them.

use std::ops::Range;

use sorcerer_leyline_lang::budget::OverBudget;
use sorcerer_leyline_lang::domain::parsed::ParsedFile;

/// An element of the list of bases a class names: its range, and the range of the name
/// it designates when it designates one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub range: Range<usize>,
    pub name: Option<Range<usize>>,
}

/// The bases every class of `file` names, by start, as the language's `query` captures
/// them: each `base` that is not also a `not_base`, with the `name` inside it; the three
/// from one run of the query over the file.
pub fn bases_of(file: &ParsedFile, query: &str) -> Result<Vec<Base>, OverBudget> {
    let mut found = file
        .captures(query, &["base", "name", "not_base"])?
        .into_iter();
    let (bases, names, not_bases) = (
        found.next().unwrap_or_default(),
        found.next().unwrap_or_default(),
        found.next().unwrap_or_default(),
    );
    Ok(bases
        .into_iter()
        .filter(|range| !not_bases.contains(range))
        .map(|range| {
            let name = names
                .iter()
                .find(|n| range.start <= n.start && n.end <= range.end)
                .cloned();
            Base { range, name }
        })
        .collect())
}
