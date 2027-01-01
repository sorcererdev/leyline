//! A file's text cut at its definitions.

use std::collections::BTreeSet;
use std::ops::Range;

use sorcerer_leyline_history::domain::options::{MAX_FILE_BYTES, Options};
use sorcerer_leyline_lang::budget::Budget;
use sorcerer_leyline_lang::domain::parsed::{ParsedFile, parse_file};
use sorcerer_leyline_lang::domain::parts::{FileParts, TextId, parts};
use sorcerer_leyline_lang::domain::ready::Ready;
use sorcerer_leyline_lang::domain::registry::{Language, for_path};
use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::readies::Readies;
use crate::domain::step::Cut;
use crate::error::RecordError;

/// A text in parts, with what the rules of its language said of each.
pub(super) struct CutText {
    pub parts: FileParts,
    /// Index for index with `parts`.
    names: Vec<String>,
    how: Vec<Cut>,
    pub rules: [u8; 32],
}

/// A definition of a text, under the name that the record has it by.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NamedPart {
    /// As in [`Place`](crate::domain::step::Place): empty for the file itself.
    pub name: String,
    /// As in [`Cut`].
    pub kind: String,
    pub bytes: Range<usize>,
}

/// The definitions that [`record_change`](super::record_change) finds in `text` as the file at
/// `path`, each after the one it is in. The first is the file itself, and the only one where
/// the text is kept whole: of no language, too big, or while it does not parse.
///
/// The grammar of the text's language is asked of `grammars` only when the text is parsed;
/// one that cannot be had is the error [`RecordError::NoGrammar`].
pub fn definitions_in<G: Grammars + ?Sized>(
    grammars: &G,
    path: &str,
    text: &[u8],
) -> Result<Vec<NamedPart>, RecordError> {
    let Some((parsed, cut)) = cut_as(&mut Readies::new(grammars), path, text)? else {
        return Ok(vec![NamedPart {
            name: String::new(),
            kind: uncut(path).kind,
            bytes: 0..text.len(),
        }]);
    };
    let defs = &parsed.defs().defs;
    let named = defs.iter().zip(cut.names).map(|(def, name)| NamedPart {
        name,
        kind: def.kind.clone(),
        bytes: def.start_byte as usize..def.end_byte as usize,
    });
    Ok(named.collect())
}

/// The language that `source` is parsed in as the file at `path`. `None` for a text that is
/// kept whole without being parsed: of no language, or too big to look for definitions in.
pub(super) fn parsed_as(path: &str, source: &[u8]) -> Option<&'static Language> {
    let language = for_path(path)?;
    (source.len() as u64 <= MAX_FILE_BYTES).then_some(language)
}

/// [`cut`] of `source` as the file at `path`. Its language is made ready only when it is
/// parsed; a grammar that cannot be had is an error, never a text kept whole.
pub(super) fn cut_as<'s, G: Grammars + ?Sized>(
    readies: &mut Readies<G>,
    path: &str,
    source: &'s [u8],
) -> Result<Option<(ParsedFile<'s>, CutText)>, RecordError> {
    match parsed_as(path, source) {
        Some(language) => Ok(cut(readies.ready(language)?, source)),
        None => Ok(None),
    }
}

/// The parsed file and its parts, for a text that [`parsed_as`] gives the language of `ready`.
/// `None` for a text to be kept whole: with something that does not parse, or too slow to
/// look for definitions in.
pub(super) fn cut<'s>(
    ready: &'static Ready,
    source: &'s [u8],
) -> Option<(ParsedFile<'s>, CutText)> {
    let budget = Budget::seconds(Options::default().file_budget_seconds);
    let parsed = parse_file(ready, source, budget).ok()?;
    let defs = parsed.defs();
    if defs.defs.first()?.partial {
        return None;
    }
    let rules = ready.language().data_fingerprint();
    let how = |kind: &String| Cut {
        language: defs.language.clone(),
        kind: kind.clone(),
        rules,
    };
    let text = CutText {
        parts: parts(defs, source).ok()?,
        names: distinct(defs.defs.iter().map(|def| def.name.as_str()).collect()),
        how: defs.defs.iter().map(|def| how(&def.kind)).collect(),
        rules,
    };
    Some((parsed, text))
}

/// The names of a file's definitions, each once, so that no two are at one place. A name
/// that is there already gets the first number that makes it another. Only the file's own is
/// empty: a key of TOML or JSON can be too, and one can be written like a counted name.
fn distinct(names: Vec<&str>) -> Vec<String> {
    let mut taken: BTreeSet<String> = names.iter().map(|name| name.to_string()).collect();
    let mut given = BTreeSet::new();
    let mut distinct = Vec::with_capacity(names.len());
    for name in names {
        let mut name = name.to_string();
        if !given.insert(name.clone()) {
            let numbered = (2..).map(|n| format!("{name}#{n}"));
            let free = numbered.into_iter().find(|name| !taken.contains(name));
            name = free.expect("there is always a next number");
            taken.insert(name.clone());
            given.insert(name.clone());
        }
        distinct.push(name);
    }
    distinct
}

impl CutText {
    /// How many definitions there are. The first is the file.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn name(&self, index: usize) -> &str {
        &self.names[index]
    }

    pub fn text(&self, index: usize) -> TextId {
        self.parts.parts[index].text
    }

    pub fn how(&self, index: usize) -> Cut {
        self.how[index].clone()
    }
}

/// How a text that is kept whole was cut: not at all.
pub(super) fn uncut(path: &str) -> Cut {
    let language = for_path(path).map(|language| language.name);
    Cut {
        language: language.unwrap_or_default().to_string(),
        kind: language.map_or("", |_| "module").to_string(),
        rules: [0; 32],
    }
}
