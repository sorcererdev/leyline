//! Renames: the text a definition would have after identifiers or modules were
//! renamed, and the module names a path could have.
//!
//! The walker asks a [`Renamer`] two questions and applies the answers itself: what an
//! identifier leaf's text becomes ([`Renamer::name`]), and what the components of a
//! `qualified` node become ([`Renamer::module`]). Renames apply only to the `shape`
//! text: never to an own name (`$self`), to text inside a `source`-rule node, or to the
//! text of a string or comment, which are not identifier leaves.

use std::collections::BTreeMap;

use crate::config::LanguageConfig;
use crate::registry::Language;

/// Renames to apply to a definition's `shape` text.
#[derive(Default, Clone, Debug)]
pub struct Renames {
    /// Identifier text to its replacement.
    pub names: BTreeMap<String, String>,
    /// Dotted module names, old to new, longest old first.
    pub modules: Vec<(String, String)>,
}

impl Renames {
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.modules.is_empty()
    }
}

/// Answers the walker's questions about one set of renames in one language.
pub(crate) struct Renamer<'r> {
    renames: &'r Renames,
    /// The separator of a qualified name, when the language has one.
    separator: Option<&'r str>,
}

impl<'r> Renamer<'r> {
    /// None when there is nothing to rename, so that the walk is the plain one.
    pub(crate) fn new(renames: &'r Renames, config: &'r LanguageConfig) -> Option<Self> {
        (!renames.is_empty()).then(|| Renamer {
            renames,
            separator: config.module_path.as_ref().map(|m| m.separator.as_str()),
        })
    }

    /// The replacement for an identifier leaf whose source text is `text`, if any.
    pub(crate) fn name(&self, text: &[u8]) -> Option<&'r str> {
        let text = std::str::from_utf8(text).ok()?;
        self.renames.names.get(text).map(String::as_str)
    }

    /// The separator a qualified name's components are joined by.
    pub(crate) fn separator(&self) -> Option<&'r str> {
        self.separator
    }

    /// The components of a qualified name whose components are `components`, when a
    /// module rename applies to it: the name joined by the separator equals an old
    /// name, or starts with one followed by the separator. The longest such old name
    /// is replaced by its new one; of two as long, the first listed. The result is
    /// split at the separator, empty components dropped; None if nothing applies or
    /// nothing would be left.
    pub(crate) fn module(&self, components: &[&[u8]]) -> Option<Vec<Vec<u8>>> {
        if self.renames.modules.is_empty() {
            return None;
        }
        let sep = self.separator?.as_bytes();
        let name = components.join(sep);
        let mut best: Option<&(String, String)> = None;
        for pair in &self.renames.modules {
            let old = pair.0.as_bytes();
            let applies = !old.is_empty()
                && name
                    .strip_prefix(old)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(sep));
            if applies && best.is_none_or(|b| b.0.len() < old.len()) {
                best = Some(pair);
            }
        }
        let (old, new) = best?;
        let mut renamed = new.as_bytes().to_vec();
        renamed.extend_from_slice(&name[old.len()..]);
        let parts: Vec<Vec<u8>> = split(&renamed, sep)
            .into_iter()
            .filter(|p| !p.is_empty())
            .map(<[u8]>::to_vec)
            .collect();
        (!parts.is_empty()).then_some(parts)
    }
}

/// `bytes` split at each occurrence of the non-empty `sep`.
fn split<'b>(bytes: &'b [u8], sep: &[u8]) -> Vec<&'b [u8]> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at + sep.len() <= bytes.len() {
        if &bytes[at..at + sep.len()] == sep {
            parts.push(&bytes[start..at]);
            at += sep.len();
            start = at;
        } else {
            at += 1;
        }
    }
    parts.push(&bytes[start..]);
    parts
}

/// The dotted module names a path could have, one per leading directory dropped:
/// "src/a/b.py" gives ["src.a.b", "a.b", "b"]. Uses the language's `module_path` data:
/// the final component's extension is removed, and the final component dropped when
/// its stem is one of `drop_stems`. Empty without `module_path`.
pub fn module_names(lang: &Language, path: &str) -> Vec<String> {
    let Some(module_path) = &lang.config.module_path else {
        return Vec::new();
    };
    let mut components: Vec<&str> = path.split('/').filter(|c| !c.is_empty()).collect();
    if let Some(last) = components.pop() {
        let stem = match last.rfind('.') {
            Some(dot) if dot > 0 => &last[..dot],
            _ => last,
        };
        if !module_path.drop_stems.iter().any(|d| d == stem) {
            components.push(stem);
        }
    }
    (0..components.len())
        .map(|i| components[i..].join(&module_path.separator))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Renamer, Renames, split};
    use crate::registry::{TEST_GRAMMAR, by_name};

    #[test]
    fn split_keeps_empty_parts() {
        assert_eq!(split(b"a.b", b"."), [b"a" as &[u8], b"b"]);
        assert_eq!(split(b".a.", b"."), [b"" as &[u8], b"a", b""]);
        assert_eq!(split(b"a::b", b"::"), [b"a" as &[u8], b"b"]);
    }

    #[test]
    fn the_longest_matching_old_name_wins_whatever_the_order() {
        let renames = Renames {
            names: Default::default(),
            modules: vec![
                ("a".into(), "x".into()),
                ("a.b".into(), "y".into()),
                ("a.bc".into(), "z".into()),
            ],
        };
        let config = &by_name(TEST_GRAMMAR).unwrap().config;
        let r = Renamer::new(&renames, config).unwrap();
        let v = |parts: &[&str]| parts.iter().map(|p| p.as_bytes().to_vec()).collect();
        assert_eq!(r.module(&[b"a", b"b", b"c"]), Some(v(&["y", "c"])));
        assert_eq!(r.module(&[b"a", b"bcd"]), Some(v(&["x", "bcd"])));
        assert_eq!(r.module(&[b"a", b"bc"]), Some(v(&["z"])));
        assert_eq!(r.module(&[b"ab"]), None);
        assert!(Renamer::new(&Renames::default(), config).is_none());
    }
}
