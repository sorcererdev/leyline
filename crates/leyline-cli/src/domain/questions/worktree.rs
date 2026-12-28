//! The working folder's part of the dependency questions: its definitions, how HEAD's
//! continue into them, and which of them count as edited.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::domain::graph::DefId;
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_deps::domain::places::{Places, Settled, TextId};
use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::BlobId;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::extract::Definition;
use sorcerer_leyline_lang::domain::members::{container, own_name};
use sorcerer_leyline_lang::domain::registry::{Language, by_name};

use crate::cli::failure::Failure;
use crate::domain::folder_keys::FolderKeys;
use crate::domain::questions::tables::{
    Found, Tables, Target, distinct, no_indexer, no_indexer_failure,
};
use crate::domain::target::{by_address_or_name, not_one};

/// A file of the working folder.
pub(crate) struct FolderFile {
    pub(crate) language: &'static Language,
    pub(crate) blob: BlobId,
    pub(crate) defs: Vec<Definition>,
}

/// The working folder's definitions, and how HEAD's continue into them.
pub(crate) struct Worktree {
    pub(crate) keys: FolderKeys,
    /// HEAD's address of each definition of a file that differs, with the folder's
    /// address of the one that continues it, none when it is removed.
    pub(crate) forth: BTreeMap<String, Option<String>>,
    /// The folder's address of each definition of a file that differs, with HEAD's
    /// address of the one it continues, none when it is new.
    pub(crate) back: BTreeMap<String, Option<String>>,
    /// The folder's address of each definition whose pairing with HEAD's rests on a
    /// guess, with its score.
    pub(crate) guesses: BTreeMap<String, f64>,
    /// Each file of the folder, by path.
    pub(crate) files: BTreeMap<String, FolderFile>,
    /// Each definition of the folder by address: its path and its index in its file.
    pub(crate) defs: BTreeMap<String, (String, usize)>,
    /// Every address of `defs`, in the order of the files and of their definitions.
    pub(crate) order: Vec<String>,
    /// The definitions that count as edited, by address, ordinals kept: as read, those
    /// the diff gives as added, or changed in their body or identifiers, or in a file
    /// held at HEAD's reading; the use case's `widen` adds the rest of the rule.
    pub(crate) edited: BTreeSet<String>,
    /// The definitions the diff gives as having only their references updated (moved or
    /// not): every name they write that differs from HEAD's is a rename.
    pub(crate) renamed_only: BTreeSet<String>,
    /// The files the indexer would be shown that no language claims and that differ
    /// from HEAD's, sorted.
    pub(crate) inputs_changed: Vec<String>,
}

impl Worktree {
    /// The folder with `keys`, of the definitions `defs` (each of its files', as the
    /// store gives them back, sorted by path and index), read with `diff`, the semantic
    /// diff from its base. A definition in a file that does not differ continues the one
    /// at its address; one of a language that is not registered is left out.
    pub(crate) fn of(keys: FolderKeys, defs: Vec<DefAt>, diff: &SemanticDiff) -> Worktree {
        let mut forth = BTreeMap::new();
        let mut back = BTreeMap::new();
        let mut guesses = BTreeMap::new();
        for p in &diff.pairs {
            forth.insert(p.from.clone(), Some(p.to.clone()));
            back.insert(p.to.clone(), Some(p.from.clone()));
            if let Some(g) = p.guess {
                guesses.insert(p.to.clone(), g);
            }
        }
        for removed in &diff.removed {
            forth.insert(removed.clone(), None);
        }
        for added in &diff.added {
            back.insert(added.clone(), None);
        }
        let mut files: BTreeMap<String, FolderFile> = BTreeMap::new();
        let mut by_address = BTreeMap::new();
        let mut order = Vec::new();
        for d in defs {
            let here = address(&d.path, &d.def.name);
            let Some(language) = by_name(&d.language) else {
                continue;
            };
            let file = files.entry(d.path.clone()).or_insert_with(|| FolderFile {
                language,
                blob: d.blob.clone(),
                defs: Vec::new(),
            });
            by_address.insert(here.clone(), (d.path.clone(), file.defs.len()));
            file.defs.push(d.def);
            order.push(here);
        }
        let mut edited: BTreeSet<String> = diff.added.iter().cloned().collect();
        edited.extend(diff.changed.iter().map(|c| c.address.clone()));
        edited.extend(
            by_address
                .iter()
                .filter(|(_, (path, _))| keys.held.contains(path))
                .map(|(here, _)| here.clone()),
        );
        let renamed_only = diff
            .references_updated
            .iter()
            .map(|u| u.address.clone())
            .chain(
                diff.moved
                    .iter()
                    .filter(|m| m.references_updated)
                    .map(|m| m.to.clone()),
            )
            .collect();
        Worktree {
            inputs_changed: Vec::new(),
            renamed_only,
            keys,
            forth,
            back,
            guesses,
            files,
            defs: by_address,
            order,
            edited,
        }
    }

    /// The folder's address of HEAD's definition at `address`; none when it is removed.
    pub(crate) fn here(&self, address: &str) -> Option<String> {
        match self.forth.get(address) {
            Some(here) => here.clone(),
            None => Some(address.to_string()),
        }
    }

    /// HEAD's address of the folder's definition at `here`; none when it is new.
    pub(crate) fn at_head(&self, here: &str) -> Option<String> {
        match self.back.get(here) {
            Some(head) => head.clone(),
            None => Some(here.to_string()),
        }
    }

    /// The score of the guess the pairing of the folder's definition at `here` with
    /// HEAD's rests on, when it rests on one.
    pub(crate) fn guess(&self, here: &str) -> Option<f64> {
        self.guesses.get(here).copied()
    }

    /// The folder's definition at `here`: its file and its index there.
    pub(crate) fn def(&self, here: &str) -> Option<(&str, &FolderFile, usize)> {
        let (path, index) = self.defs.get(here)?;
        Some((path.as_str(), &self.files[path], *index))
    }

    /// Whether the folder's definition at `here` is of a kind its language's data gives
    /// as a container, whether or not it holds a definition.
    pub(crate) fn of_a_container_kind(&self, here: &str) -> bool {
        self.def(here).is_some_and(|(_, file, index)| {
            file.language
                .config
                .containers
                .contains(&file.defs[index].kind)
        })
    }

    /// The own name of the folder's definition at `here`, as the engine takes it,
    /// without its ordinal.
    pub(crate) fn own_name(&self, here: &str) -> Option<String> {
        let (_, file, index) = self.def(here)?;
        Some(without_ordinals(own_name(&file.defs, index)))
    }

    /// The folder's definitions inside the one at `here`, itself included.
    pub(crate) fn within(&self, here: &str) -> Vec<String> {
        let Some((path, file, index)) = self.def(here) else {
            return Vec::new();
        };
        let inside = |mut i: usize| {
            if index == 0 {
                return true;
            }
            loop {
                if i == index {
                    return true;
                }
                match container(&file.defs, i) {
                    Some(c) => i = c,
                    None => return false,
                }
            }
        };
        (0..file.defs.len())
            .filter(|&i| inside(i))
            .map(|i| address(path, &file.defs[i].name))
            .collect()
    }

    /// Whether the file at `path` is held at HEAD's reading.
    pub(crate) fn held(&self, path: &str) -> bool {
        self.keys.held.iter().any(|h| h == path)
    }

    /// The path of the folder's definition at `here`.
    pub(crate) fn path(&self, here: &str) -> Option<&str> {
        self.defs.get(here).map(|(path, _)| path.as_str())
    }

    /// Of `here`, addresses of the folder, those edited.
    pub(crate) fn edited_of(&self, here: impl IntoIterator<Item = String>) -> BTreeSet<String> {
        here.into_iter()
            .filter(|h| self.edited.contains(h))
            .collect()
    }
}

/// Whether `text` holds `word` as a whole word ([`whole_words`]).
pub(crate) fn whole_word(text: &str, word: &str) -> bool {
    whole_words(text, word).next().is_some()
}

/// Where `text` holds `word` with no character that continues an identifier, by
/// Unicode's rule, just before or just after it: the byte at which each such hit
/// starts, in order.
pub(crate) fn whole_words<'t>(text: &'t str, word: &'t str) -> impl Iterator<Item = usize> + 't {
    text.match_indices(word).filter_map(move |(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let continues = |c: Option<char>| c.is_some_and(unicode_ident::is_xid_continue);
        (!continues(before) && !continues(after)).then_some(at)
    })
}

/// The names of the definitions of `places` that `w` gives as removed in the working
/// folder are taken as written nowhere: the removed definition is left out of the
/// table, and a name that resolves to it from elsewhere still resolves to it.
pub(crate) fn leave_out_removed(places: &mut Places, w: &Worktree) {
    let removed: Vec<bool> = places
        .defs
        .iter()
        .map(|d| w.here(&d.address).is_none())
        .collect();
    if !removed.contains(&true) {
        return;
    }
    for name in &mut places.names {
        if removed[name.def as usize] {
            name.what = Settled::Binds;
        }
    }
}

/// The definition `target` names among those of the working folder, resolved as
/// [`find`] resolves it at a commit, with the definition of `tables` at HEAD it
/// continues.
pub(crate) fn find_in_folder(
    w: &Worktree,
    tables: &Tables,
    target: &str,
) -> Result<Target, Failure> {
    let mut with = Vec::new();
    let mut without = Vec::new();
    for here in &w.order {
        let Some((_, file, index)) = w.def(here) else {
            continue;
        };
        let name = file.defs[index].name.as_str();
        if no_indexer(file.language.name) {
            without.push((here.clone(), name));
        } else {
            with.push((here.as_str(), name));
        }
    }
    let found = distinct(
        by_address_or_name(with.iter().copied(), target)
            .into_iter()
            .map(|i| (i, with[i].0.to_string())),
    );
    let i = match found.as_slice() {
        [(one, _)] => *one,
        [] if !without.is_empty() => return Err(no_indexer_failure(&without, target)),
        many => {
            return Err(not_one(
                target,
                &many.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
            )
            .into());
        }
    };
    let here = with[i].0.to_string();
    let (_, file, index) = w.def(&here).expect("a definition of the folder");
    let found = w.at_head(&here).and_then(|head| {
        let table = tables
            .languages
            .iter()
            .position(|l| *l == file.language.name)?;
        let def = tables.tables[table].id(&head)?;
        Some(Found { table, def })
    });
    let module = match found {
        Some(f) => tables.tables[f.table].defs[f.def as usize]
            .container
            .is_none(),
        None => index == 0,
    };
    Ok(Target {
        here,
        found,
        module,
    })
}

/// The names under which an occurrence of any file of `places` resolves to `target`,
/// with those an import alias of any file pairs, at any remove, with them or with
/// `own`, the target's own name; `own` itself left out.
pub(crate) fn aliases(places: &Places, target: &[DefId], own: TextId) -> BTreeSet<String> {
    let mut texts: BTreeSet<TextId> = places
        .names
        .iter()
        .filter(|n| matches!(&n.what, Settled::Defs(ids) if ids.iter().any(|d| target.contains(d))))
        .map(|n| n.text)
        .collect();
    texts.insert(own);
    let pairs: Vec<(TextId, TextId)> = places
        .files
        .iter()
        .flat_map(|f| f.aliases.iter().flat_map(|&(a, b)| [(a, b), (b, a)]))
        .collect();
    loop {
        let more: Vec<TextId> = pairs
            .iter()
            .filter(|(a, b)| texts.contains(a) && !texts.contains(b))
            .map(|&(_, b)| b)
            .collect();
        if more.is_empty() {
            break;
        }
        texts.extend(more);
    }
    texts.remove(&own);
    texts
        .iter()
        .map(|&t| places.texts[t as usize].clone())
        .collect()
}

#[cfg(test)]
mod tests {
    /// The folder's part of the questions opens no file of the folder itself: what it
    /// reads comes from the folder as read, so that each file is read once.
    #[test]
    fn no_file_of_the_folder_is_opened_here() {
        let source = include_str!("worktree.rs");
        let code = &source[..source.find("#[cfg(test)]").unwrap()];
        for opening in ["std::fs", "File::open", "OpenOptions", "work_dir"] {
            assert!(!code.contains(opening), "{opening}");
        }
    }
}
