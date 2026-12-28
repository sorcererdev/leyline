//! The working folder's part of the dependency questions: its definitions, how HEAD's
//! continue into them, and which of them count as edited.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{DefId, Places, Settled, TextId, config_of, without_ordinals};
use sorcerer_leyline_history::{
    BlobId, CommitId, Error, SemanticDiff, defs_at, inputs_changed, semantic_diff,
};
use sorcerer_leyline_lang::{
    Budget, Definition, Language, address, by_name, container, own_name, parse_file,
};
use sorcerer_leyline_store::SqliteStore;

use super::{Found, Tables, Target, distinct, no_indexer, no_indexer_failure};
use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::domain::answer::Answer;
use crate::domain::folder_keys::FolderKeys;
use crate::domain::target::{by_address_or_name, not_one};
use crate::usecases::index_history::index_revs;

/// The note of every answer about the working folder.
const FROM_HEAD: &str = "answered from the dependency half of HEAD";

/// The revision an answer is about, and how it writes the definitions of the table it
/// was asked of: as they are at the commit, or as they are in the working folder.
pub(super) struct View {
    /// The revision as the answer names it.
    pub(super) at: String,
    /// None at a commit.
    pub(super) folder: Option<Worktree>,
}

impl View {
    /// The address of the definition at `address` in the table, as the answer writes
    /// it; none for one removed in the working folder.
    pub(super) fn here(&self, address: &str) -> Option<String> {
        match &self.folder {
            None => Some(address.to_string()),
            Some(w) => w.here(address),
        }
    }

    /// The path of the file of the definition at `here`, an address as the answer
    /// writes it; `at_commit` is its file's path in the table.
    pub(super) fn path_of<'a>(&'a self, here: &str, at_commit: &'a str) -> &'a str {
        match &self.folder {
            Some(w) => w
                .defs
                .get(here)
                .map_or(at_commit, |(path, _)| path.as_str()),
            None => at_commit,
        }
    }

    /// Adds to `answer`, about the working folder, its keys, the note and `edited`, and
    /// makes it not complete when anything was edited, held or not read.
    pub(super) fn finish<T>(&self, answer: &mut Answer<T>, edited: BTreeSet<String>) {
        let Some(w) = &self.folder else {
            return;
        };
        let edited: BTreeSet<String> = edited.iter().map(|a| without_ordinals(a)).collect();
        answer.complete =
            answer.complete && edited.is_empty() && w.keys.whole() && w.inputs_changed.is_empty();
        answer.notes.push(FROM_HEAD.to_string());
        answer.folder = Some(w.keys.clone());
        answer.edited = Some(edited.into_iter().collect());
        answer.inputs_changed = Some(w.inputs_changed.clone());
    }
}

/// A file of the working folder.
pub(super) struct FolderFile {
    pub(super) language: &'static Language,
    blob: BlobId,
    defs: Vec<Definition>,
}

/// The working folder's definitions, and how HEAD's continue into them.
pub(super) struct Worktree {
    pub(super) keys: FolderKeys,
    /// HEAD's address of each definition of a file that differs, with the folder's
    /// address of the one that continues it, none when it is removed.
    forth: BTreeMap<String, Option<String>>,
    /// The folder's address of each definition of a file that differs, with HEAD's
    /// address of the one it continues, none when it is new.
    back: BTreeMap<String, Option<String>>,
    /// The folder's address of each definition whose pairing with HEAD's rests on a
    /// guess, with its score.
    guesses: BTreeMap<String, f64>,
    /// Each file of the folder, by path.
    pub(super) files: BTreeMap<String, FolderFile>,
    /// Each definition of the folder by address: its path and its index in its file.
    defs: BTreeMap<String, (String, usize)>,
    /// Every address of `defs`, in the order of the files and of their definitions.
    order: Vec<String>,
    /// The definitions that count as edited, by address, ordinals kept: as read, those
    /// the diff gives as added, or changed in their body or identifiers, or in a file
    /// held at HEAD's reading; [`Worktree::widen`] adds the rest of the rule.
    pub(super) edited: BTreeSet<String>,
    /// The definitions the diff gives as having only their references updated (moved or
    /// not): every name they write that differs from HEAD's is a rename.
    pub(super) renamed_only: BTreeSet<String>,
    /// The files the indexer would be shown that no language claims and that differ
    /// from HEAD's, sorted.
    pub(super) inputs_changed: Vec<String>,
}

impl Worktree {
    /// The folder `folder` on `base`: HEAD's history and the folder's step indexed, and
    /// the semantic diff from `base`, then [`Worktree::of`].
    pub(super) fn read(env: &Env, base: &CommitId, folder: &CommitId) -> Result<Worktree, Failure> {
        let mut store = env.open_store()?;
        index_revs(&mut env.reading(&mut store), std::slice::from_ref(folder))?;
        let diff = semantic_diff(&env.repo, &mut store, base, folder, &env.options)?;
        Worktree::of(env, &store, folder, &diff)
    }

    /// The folder `folder`, read with `diff`, the semantic diff from its base, in `store`,
    /// where the folder's step is indexed. A definition in a file that does not differ
    /// continues the one at its address.
    pub(super) fn of(
        env: &Env,
        store: &SqliteStore,
        folder: &CommitId,
        diff: &SemanticDiff,
    ) -> Result<Worktree, Failure> {
        let keys = env
            .folder_keys()
            .ok_or_else(|| Failure::error("the working folder was not read"))?;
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
        let mut defs = BTreeMap::new();
        let mut order = Vec::new();
        for d in defs_at(&env.repo, store, folder, &env.options)? {
            let here = address(&d.path, &d.def.name);
            let Some(language) = by_name(&d.language) else {
                continue;
            };
            let file = files.entry(d.path.clone()).or_insert_with(|| FolderFile {
                language,
                blob: d.blob.clone(),
                defs: Vec::new(),
            });
            defs.insert(here.clone(), (d.path.clone(), file.defs.len()));
            file.defs.push(d.def);
            order.push(here);
        }
        let mut edited: BTreeSet<String> = diff.added.iter().cloned().collect();
        edited.extend(diff.changed.iter().map(|c| c.address.clone()));
        edited.extend(
            defs.iter()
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
        Ok(Worktree {
            inputs_changed: Vec::new(),
            renamed_only,
            keys,
            forth,
            back,
            guesses,
            files,
            defs,
            order,
            edited,
        })
    }

    /// The folder's address of HEAD's definition at `address`; none when it is removed.
    pub(super) fn here(&self, address: &str) -> Option<String> {
        match self.forth.get(address) {
            Some(here) => here.clone(),
            None => Some(address.to_string()),
        }
    }

    /// HEAD's address of the folder's definition at `here`; none when it is new.
    pub(super) fn at_head(&self, here: &str) -> Option<String> {
        match self.back.get(here) {
            Some(head) => head.clone(),
            None => Some(here.to_string()),
        }
    }

    /// The score of the guess the pairing of the folder's definition at `here` with
    /// HEAD's rests on, when it rests on one.
    pub(super) fn guess(&self, here: &str) -> Option<f64> {
        self.guesses.get(here).copied()
    }

    /// The folder's definition at `here`: its file and its index there.
    pub(super) fn def(&self, here: &str) -> Option<(&str, &FolderFile, usize)> {
        let (path, index) = self.defs.get(here)?;
        Some((path.as_str(), &self.files[path], *index))
    }

    /// Whether the folder's definition at `here` is of a kind its language's data gives
    /// as a container, whether or not it holds a definition.
    pub(super) fn of_a_container_kind(&self, here: &str) -> bool {
        self.def(here).is_some_and(|(_, file, index)| {
            file.language
                .config
                .containers
                .contains(&file.defs[index].kind)
        })
    }

    /// The own name of the folder's definition at `here`, as the engine takes it,
    /// without its ordinal.
    pub(super) fn own_name(&self, here: &str) -> Option<String> {
        let (_, file, index) = self.def(here)?;
        Some(without_ordinals(own_name(&file.defs, index)))
    }

    /// The folder's definitions inside the one at `here`, itself included.
    pub(super) fn within(&self, here: &str) -> Vec<String> {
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

    /// The bytes of the folder's file at `path`: those the folder read for a file held
    /// at HEAD's reading, else those of its blob. No file of the folder is opened here:
    /// each is read once, when the folder is.
    fn bytes(&self, env: &Env, path: &str) -> Result<Vec<u8>, Failure> {
        if self.held(path) {
            return env
                .repo
                .folder()
                .and_then(|f| f.held_bytes(path))
                .map(<[u8]>::to_vec)
                .ok_or_else(|| Failure::error(format!("{path} was not read")));
        }
        Ok(env.repo.read_blob(&self.files[path].blob)?)
    }

    /// Whether the file at `path` is held at HEAD's reading.
    fn held(&self, path: &str) -> bool {
        self.keys.held.iter().any(|h| h == path)
    }

    /// The names each definition of the folder's file at `path` writes, as the
    /// dependency half reads them at a commit: the texts of its name leaves, in the
    /// file's order; none for one whose names cannot be had. Those that bind are kept:
    /// an import binds the names a commit's alias pairs are made of, which HEAD's table
    /// cannot have for the folder.
    fn names(&self, env: &Env, path: &str) -> Result<Vec<Option<Vec<String>>>, Failure> {
        let file = &self.files[path];
        let source = env.repo.read_blob(&file.blob)?;
        let seconds = env.options.file_budget_seconds;
        let over = |_| {
            Failure::from(Error::OverBudget {
                path: path.to_string(),
                seconds,
            })
        };
        let parsed = parse_file(file.language, &source, Budget::seconds(seconds)).map_err(over)?;
        (0..file.defs.len())
            .map(|i| {
                let names = parsed.names(i, &[]).map_err(over)?;
                Ok(names.map(|names| {
                    names
                        .iter()
                        .filter_map(|n| source.get(n.range.clone()))
                        .map(|t| String::from_utf8_lossy(t).into_owned())
                        .collect()
                }))
            })
            .collect()
    }

    /// The path of the folder's definition at `here`.
    fn path(&self, here: &str) -> Option<&str> {
        self.defs.get(here).map(|(path, _)| path.as_str())
    }

    /// Compares with HEAD's the files the indexers of `languages` would be shown that no
    /// language claims: those that differ are the answer's `inputs_changed`.
    pub(super) fn compare_inputs(&mut self, env: &Env, languages: &[&str]) -> Result<(), Failure> {
        let exports: Vec<_> = languages
            .iter()
            .filter_map(|l| by_name(l).and_then(config_of))
            .map(|c| c.export_set())
            .collect();
        let shown = |path: &str| exports.iter().any(|e| e.is_match(path));
        let base = env
            .repo
            .folder()
            .map(|f| f.base.clone())
            .ok_or_else(|| Failure::error("the working folder was not read"))?;
        self.inputs_changed = inputs_changed(&env.repo, &base, &env.options, &shown)?;
        Ok(())
    }

    /// Adds to the definitions that count as edited (design, section 6, as ruled):
    ///
    /// - b. those in another file than the definition at HEAD they continue;
    /// - c. those that, at HEAD, use a definition the folder removed (a name whose
    ///   candidates were all turned away uses each of them, here and in d);
    /// - d. those that, at HEAD, use a definition whose address differs in the folder,
    ///   unless it stayed in its file and their names in the folder hold its new own
    ///   name (names that cannot be had hold nothing);
    /// - e. every definition inside one that counts as edited by a, c or d: the text of
    ///   a container (a module, a class) binds names for what it holds.
    pub(super) fn widen(&mut self, env: &Env, tables: &Tables) -> Result<(), Failure> {
        let mut counts = self.edited.clone();
        let mut moved_files = BTreeSet::new();
        let mut cache: BTreeMap<String, Vec<Option<Vec<String>>>> = BTreeMap::new();
        for places in &tables.tables {
            let head_path = |d: DefId| {
                places.files[places.defs[d as usize].file as usize]
                    .path
                    .as_str()
            };
            // b.
            for (d, def) in places.defs.iter().enumerate() {
                if let Some(here) = self.here(&def.address)
                    && self.path(&here).is_some_and(|p| p != head_path(d as DefId))
                {
                    moved_files.insert(here);
                }
            }
            // c and d.
            for name in &places.names {
                // A name whose candidates were all turned away uses each of them.
                let (Settled::Defs(ids) | Settled::TurnedAway(ids)) = &name.what else {
                    continue;
                };
                let Some(user) = self.here(&places.defs[name.def as usize].address) else {
                    continue;
                };
                if counts.contains(&user) {
                    continue;
                }
                for &id in ids {
                    let used = &places.defs[id as usize].address;
                    let Some(now) = self.here(used) else {
                        counts.insert(user.clone());
                        break;
                    };
                    if &now == used {
                        continue;
                    }
                    let stayed = self.path(&now) == Some(head_path(id));
                    let writes_new = match (stayed, self.def(&user), self.own_name(&now)) {
                        (true, Some((path, _, index)), Some(own)) => {
                            if !cache.contains_key(path) {
                                cache.insert(path.to_string(), self.names(env, path)?);
                            }
                            cache[path][index]
                                .as_ref()
                                .is_some_and(|ids| ids.contains(&own))
                        }
                        _ => false,
                    };
                    if !writes_new {
                        counts.insert(user.clone());
                        break;
                    }
                }
            }
        }
        // e.
        let containers: Vec<String> = counts.iter().cloned().collect();
        for here in containers {
            counts.extend(self.within(&here));
        }
        counts.extend(moved_files);
        self.edited = counts;
        Ok(())
    }

    /// Of the folder's definitions that `among` keeps (by address and path), those whose
    /// text in the folder writes one of the names `names` gives for their file's path:
    /// whose names ([`Worktree::names`]) hold it, or cannot be had; or, in a file held at HEAD's
    /// reading, every definition of the file when its bytes on disk hold one as a whole
    /// word. A file whose bytes hold none of its names as a whole word is not parsed.
    pub(super) fn writers(
        &self,
        env: &Env,
        names: &dyn Fn(&str) -> Vec<String>,
        among: &dyn Fn(&str, &str) -> bool,
    ) -> Result<BTreeSet<String>, Failure> {
        let mut by_file: BTreeMap<&str, Vec<(&str, usize)>> = BTreeMap::new();
        for here in &self.order {
            if let Some((path, _, index)) = self.def(here)
                && among(here, path)
            {
                by_file.entry(path).or_default().push((here, index));
            }
        }
        let mut out = BTreeSet::new();
        for (path, defs) in by_file {
            let names: Vec<String> = names(path).into_iter().filter(|n| !n.is_empty()).collect();
            let bytes = self.bytes(env, path)?;
            let text = String::from_utf8_lossy(&bytes);
            if !names.iter().any(|n| whole_word(&text, n)) {
                continue;
            }
            if self.held(path) {
                out.extend(defs.iter().map(|(here, _)| here.to_string()));
                continue;
            }
            let written = self.names(env, path)?;
            for (here, index) in defs {
                let writes = match written.get(index) {
                    Some(Some(ids)) => ids.iter().any(|i| names.contains(i)),
                    // Names that cannot be had count as writing the name.
                    _ => true,
                };
                if writes {
                    out.insert(here.to_string());
                }
            }
        }
        Ok(out)
    }

    /// Of `here`, addresses of the folder, those edited.
    pub(super) fn edited_of(&self, here: impl IntoIterator<Item = String>) -> BTreeSet<String> {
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
pub(super) fn leave_out_removed(places: &mut Places, w: &Worktree) {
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
pub(super) fn find_in_folder(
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
pub(super) fn aliases(places: &Places, target: &[DefId], own: TextId) -> BTreeSet<String> {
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
        let source = include_str!("folder.rs");
        let code = &source[..source.find("#[cfg(test)]").unwrap()];
        for opening in ["std::fs", "File::open", "OpenOptions", "work_dir"] {
            assert!(!code.contains(opening), "{opening}");
        }
    }
}
