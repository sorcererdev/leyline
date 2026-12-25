//! The renames a commit made: those given, and those its links show, with a rename
//! that two links contradict left out.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_lang::domain::renames::Renames;

use super::state::{At, State};

pub(super) struct RenameBook {
    given: Renames,
    /// Each old identifier or module name to every new one a link showed.
    names: BTreeMap<String, BTreeSet<String>>,
    modules: BTreeMap<String, BTreeSet<String>>,
}

impl RenameBook {
    pub fn new(given: Renames) -> RenameBook {
        RenameBook {
            given,
            names: BTreeMap::new(),
            modules: BTreeMap::new(),
        }
    }

    /// Records `old -> new`; true if it was not recorded before.
    fn add(map: &mut BTreeMap<String, BTreeSet<String>>, old: &str, new: &str) -> bool {
        old != new
            && !old.is_empty()
            && !new.is_empty()
            && map
                .entry(old.to_string())
                .or_default()
                .insert(new.to_string())
    }

    /// The renames: those given, then each recorded one whose old name was not given
    /// and was shown one new name only. Modules longest old name first.
    pub fn current(&self) -> Renames {
        let single = |map: &BTreeMap<String, BTreeSet<String>>, given: &dyn Fn(&str) -> bool| {
            map.iter()
                .filter(|(old, _)| !given(old))
                .filter_map(|(old, news)| match news.len() {
                    1 => news.first().map(|new| (old.clone(), new.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut names = self.given.names.clone();
        names.extend(single(&self.names, &|o| self.given.names.contains_key(o)));
        let mut modules = self.given.modules.clone();
        let given_modules: BTreeSet<&str> =
            self.given.modules.iter().map(|(o, _)| o.as_str()).collect();
        modules.extend(single(&self.modules, &|o| given_modules.contains(o)));
        sort_modules(&mut modules);
        Renames { names, modules }
    }
}

/// Module renames in the order the renamer wants them: longest old name first, then by
/// old and new name; each once.
pub(super) fn sort_modules(modules: &mut Vec<(String, String)>) {
    modules.sort_by(|a, b| (Reverse(a.0.len()), &a.0, &a.1).cmp(&(Reverse(b.0.len()), &b.0, &b.1)));
    modules.dedup();
}

/// The part of `renames` that can apply to a definition whose identifiers are `ids`,
/// in a language whose module names are joined by `separator`: a name rename whose old
/// name occurs, and a module rename whose first component occurs. A rename is not used
/// for a definition that already contains its target: a name rename whose new name
/// occurs too is dropped, and so is a module rename all of whose old and new
/// components occur.
pub(super) fn for_definition(
    renames: &Renames,
    ids: &[String],
    separator: Option<&str>,
) -> Renames {
    let ids: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    let names = renames
        .names
        .iter()
        .filter(|(old, new)| ids.contains(old.as_str()) && !ids.contains(new.as_str()))
        .map(|(o, n)| (o.clone(), n.clone()))
        .collect();
    let modules = match separator {
        Some(sep) if !sep.is_empty() => renames
            .modules
            .iter()
            .filter(|(old, new)| {
                let first = old.split(sep).next().unwrap_or_default();
                let all = |name: &str| name.split(sep).all(|c| ids.contains(c));
                ids.contains(first) && !(all(old) && all(new))
            })
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    Renames { names, modules }
}

impl State<'_, '_> {
    /// Step 4: the renames the links so far show. A guessed link (a given pair the
    /// caller marked as a guess) shows none.
    pub fn derive_renames(&mut self) {
        let pairs: Vec<(At, At)> = self
            .new
            .all()
            .filter_map(|n| self.new_link(n).map(|l| (l, n)))
            .filter(|(l, _)| l.guess.is_none())
            .map(|(l, n)| (l.other, n))
            .collect();
        self.record_renames(&pairs);
    }

    /// Records the renames these links show: a changed own name, old to new, and for
    /// modules whose path changed, each pair of their module names that drop the same
    /// number of leading directories and differ. True if any was new.
    pub fn record_renames(&mut self, pairs: &[(At, At)]) -> bool {
        let mut grew = false;
        for &(o, n) in pairs {
            for (old, new) in self.pair_renames(o, n) {
                if self.old.is_module(o) {
                    grew |= RenameBook::add(&mut self.book.modules, &old, &new);
                } else {
                    grew |= RenameBook::add(&mut self.book.names, &old, &new);
                }
            }
        }
        grew
    }

    /// The renames a link from `o` to `n` itself shows: its own name, or for modules
    /// their module names.
    pub fn pair_renames(&self, o: At, n: At) -> Vec<(String, String)> {
        if self.old.is_module(o) != self.new.is_module(n) {
            return Vec::new();
        }
        if self.old.is_module(o) {
            if self.old.path(o) == self.new.path(n) {
                return Vec::new();
            }
            let (a, b) = (self.old.module_names(o.0), self.new.module_names(n.0));
            a.into_iter().zip(b).filter(|(x, y)| x != y).collect()
        } else {
            let (a, b) = (&self.old.info(o).bare, &self.new.info(n).bare);
            if a == b {
                Vec::new()
            } else {
                vec![(a.clone(), b.clone())]
            }
        }
    }

    /// `base` with the renames a link from `o` to `n` itself shows, which win.
    pub fn with_pair(&self, base: &Renames, o: At, n: At) -> Renames {
        let mut r = base.clone();
        let pair = self.pair_renames(o, n);
        if self.old.is_module(o) {
            r.modules
                .retain(|(old, _)| !pair.iter().any(|(po, _)| po == old));
            r.modules.extend(pair);
            sort_modules(&mut r.modules);
        } else {
            r.names.extend(pair);
        }
        r
    }
}
