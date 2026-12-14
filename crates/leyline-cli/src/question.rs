//! `leyline users`, `uses` and `reach`: the three dependency questions, each answered
//! from the table of every name of the revision (design 6.2), with the places it could
//! not settle. Asked of the working folder, each is answered from HEAD's table, with
//! the definitions edited since that the answer cannot speak for.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{
    DefId, Elsewhere as To, Lists, Places, Reach, Settled, TextId, Unsettled, config_of, reach,
    reached, target, users, uses, whole, without_ordinals,
};
use sorcerer_leyline_history::{BlobId, CommitId, Error, defs_at, index_tree, semantic_diff};
use sorcerer_leyline_lang::{
    Budget, Definition, Language, address, by_name, container, own_name, parse_file,
};

use crate::answer::{
    Answer, Counts, Elsewhere, Item, NOT_COVERED, Remainder, TARGET_NOT_COVERED, lines, text,
};
use crate::defs::{repo_path, within};
use crate::deps::{
    DepsArgs, DepsFile, Without, cannot_be_had, language_places, languages_at, needed,
};
use crate::index::index_revs;
use crate::render::{NotCoveredJson, clean, json};
use crate::show::{by_address_or_name, not_one};
use crate::{Env, Failure, FolderKeys, WORKTREE};

/// The note of `users` of an implied member.
const IMPLIED_USERS: &str = "implied lists the definitions that write the name of the target's \
                             container; which of them call it is not known";
/// The note of `reach` between definitions of two languages.
const ACROSS: &str = "the two are in different languages: the dependency half follows no \
                      name from one to the other";
/// The note of `uses` of a target that holds other definitions.
const USES_WHOLE: &str = "the target holds other definitions: what they use is listed too, and \
                          nothing inside the target is listed";
/// The note of `reach` when a target holds other definitions.
const REACH_WHOLE: &str = "a target that holds other definitions stands for all of them";
/// The note of `uses` with something implied.
const IMPLIED_USES: &str = "implied lists the members a mention of their container implies; \
                            whether it is called is not known";
/// The note of every answer about the working folder.
const FROM_HEAD: &str = "answered from the dependency half of HEAD";

/// What every question takes besides its targets.
pub struct Asked {
    /// The revision, as written.
    pub at: String,
    pub json: bool,
    /// List every place and every directory.
    pub all: bool,
    /// List the places not settled in text.
    pub remainder: bool,
    /// Derive the table again instead of reading it.
    pub fresh: bool,
    pub indexer_budget: u64,
}

/// The question asked.
pub enum Question<'a> {
    Users {
        target: &'a str,
        path: Option<&'a str>,
    },
    Uses {
        target: &'a str,
    },
    Reach {
        a: &'a str,
        b: &'a str,
    },
}

/// The table of names of each language with an indexer and a file at the revision.
struct Tables {
    tables: Vec<Places>,
    /// The language of each table.
    languages: Vec<&'static str>,
    /// Whether a language with no indexer has a file at the revision.
    without_indexer: bool,
}

/// A definition of one of the tables: the table, and its id there.
#[derive(Clone, Copy)]
struct Found {
    table: usize,
    def: DefId,
}

/// A target as the question names it.
struct Target {
    /// Its address as the answer writes it, ordinals kept.
    here: String,
    /// The definition of the tables it is; none for a definition new in the working
    /// folder.
    found: Option<Found>,
    /// It is a module.
    module: bool,
}

impl Target {
    /// The definition `found` of `tables`, at a commit.
    fn at_commit(tables: &Tables, found: Found) -> Target {
        let d = &tables.tables[found.table].defs[found.def as usize];
        Target {
            here: d.address.clone(),
            found: Some(found),
            module: d.container.is_none(),
        }
    }
}

/// The revision an answer is about, and how it writes the definitions of the table it
/// was asked of: as they are at the commit, or as they are in the working folder.
struct View {
    /// The revision as the answer names it.
    at: String,
    /// None at a commit.
    folder: Option<Worktree>,
}

impl View {
    /// The address of the definition at `address` in the table, as the answer writes
    /// it; none for one removed in the working folder.
    fn here(&self, address: &str) -> Option<String> {
        match &self.folder {
            None => Some(address.to_string()),
            Some(w) => w.here(address),
        }
    }

    /// The path of the file of the definition at `here`, an address as the answer
    /// writes it; `at_commit` is its file's path in the table.
    fn path_of<'a>(&'a self, here: &str, at_commit: &'a str) -> &'a str {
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
    fn finish<T>(&self, answer: &mut Answer<T>, edited: BTreeSet<String>) {
        let Some(w) = &self.folder else {
            return;
        };
        let edited: BTreeSet<String> = edited.iter().map(|a| without_ordinals(a)).collect();
        answer.complete = answer.complete && edited.is_empty() && w.keys.whole();
        answer.notes.push(FROM_HEAD.to_string());
        answer.folder = Some(w.keys.clone());
        answer.edited = Some(edited.into_iter().collect());
    }
}

/// A file of the working folder.
struct FolderFile {
    language: &'static Language,
    blob: BlobId,
    defs: Vec<Definition>,
}

/// The working folder's definitions, and how HEAD's continue into them.
struct Worktree {
    keys: FolderKeys,
    /// HEAD's address of each definition of a file that differs, with the folder's
    /// address of the one that continues it, none when it is removed.
    forth: BTreeMap<String, Option<String>>,
    /// The folder's address of each definition of a file that differs, with HEAD's
    /// address of the one it continues, none when it is new.
    back: BTreeMap<String, Option<String>>,
    /// Each file of the folder, by path.
    files: BTreeMap<String, FolderFile>,
    /// Each definition of the folder by address: its path and its index in its file.
    defs: BTreeMap<String, (String, usize)>,
    /// Every address of `defs`, in the order of the files and of their definitions.
    order: Vec<String>,
    /// The definitions that count as edited, by address, ordinals kept: as read, those
    /// the diff gives as added, or changed in their body or identifiers, or in a file
    /// held at HEAD's reading; [`Worktree::widen`] adds the rest of the rule.
    edited: BTreeSet<String>,
    /// The definitions the diff gives as having only their references updated (moved or
    /// not): every name they write that differs from HEAD's is a rename.
    renamed_only: BTreeSet<String>,
}

impl Worktree {
    /// The folder `folder` on `base`: HEAD's history and the folder's step indexed, and
    /// the semantic diff from `base`. A definition in a file that does not differ
    /// continues the one at its address.
    fn read(env: &Env, base: &CommitId, folder: &CommitId) -> Result<Worktree, Failure> {
        let keys = env
            .folder_keys()
            .ok_or_else(|| Failure::error("the working folder was not read"))?;
        let mut store = env.open_store()?;
        index_revs(env, &mut store, std::slice::from_ref(folder))?;
        let diff = semantic_diff(&env.repo, &mut store, base, folder, &env.options)?;
        let mut forth = BTreeMap::new();
        let mut back = BTreeMap::new();
        for p in &diff.pairs {
            forth.insert(p.from.clone(), Some(p.to.clone()));
            back.insert(p.to.clone(), Some(p.from.clone()));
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
        for d in defs_at(&env.repo, &store, folder, &env.options)? {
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
            renamed_only,
            keys,
            forth,
            back,
            files,
            defs,
            order,
            edited,
        })
    }

    /// The folder's address of HEAD's definition at `address`; none when it is removed.
    fn here(&self, address: &str) -> Option<String> {
        match self.forth.get(address) {
            Some(here) => here.clone(),
            None => Some(address.to_string()),
        }
    }

    /// HEAD's address of the folder's definition at `here`; none when it is new.
    fn at_head(&self, here: &str) -> Option<String> {
        match self.back.get(here) {
            Some(head) => head.clone(),
            None => Some(here.to_string()),
        }
    }

    /// The folder's definition at `here`: its file and its index there.
    fn def(&self, here: &str) -> Option<(&str, &FolderFile, usize)> {
        let (path, index) = self.defs.get(here)?;
        Some((path.as_str(), &self.files[path], *index))
    }

    /// The own name of the folder's definition at `here`, as the engine takes it,
    /// without its ordinal.
    fn own_name(&self, here: &str) -> Option<String> {
        let (_, file, index) = self.def(here)?;
        Some(without_ordinals(own_name(&file.defs, index)))
    }

    /// The folder's definitions inside the one at `here`, itself included.
    fn within(&self, here: &str) -> Vec<String> {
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

    /// The bytes of the folder's file at `path`: on disk for a file held at HEAD's
    /// reading, else those read.
    fn bytes(&self, env: &Env, path: &str) -> Result<Vec<u8>, Failure> {
        if self.held(path) {
            let root = env
                .repo
                .work_dir()
                .ok_or_else(|| Failure::error("the working folder has no root"))?;
            return std::fs::read(root.join(path))
                .map_err(|e| Failure::error(format!("cannot read {path}: {e}")));
        }
        Ok(env.repo.read_blob(&self.files[path].blob)?)
    }

    /// Whether the file at `path` is held at HEAD's reading.
    fn held(&self, path: &str) -> bool {
        self.keys.held.iter().any(|h| h == path)
    }

    /// The identifiers of each definition of the folder's file at `path`, in the
    /// file's order; none for one whose identifiers cannot be had.
    fn identifiers(&self, env: &Env, path: &str) -> Result<Vec<Option<Vec<String>>>, Failure> {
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
            .map(|i| parsed.identifiers(i).map_err(over))
            .collect()
    }

    /// The path of the folder's definition at `here`.
    fn path(&self, here: &str) -> Option<&str> {
        self.defs.get(here).map(|(path, _)| path.as_str())
    }

    /// Adds to the definitions that count as edited (design, section 6, as ruled):
    ///
    /// - b. those in another file than the definition at HEAD they continue;
    /// - c. those that, at HEAD, use a definition the folder removed;
    /// - d. those that, at HEAD, use a definition whose address differs in the folder,
    ///   unless it stayed in its file and their identifiers in the folder hold its new
    ///   own name (identifiers that cannot be had hold nothing);
    /// - e. every definition of a file whose module counts as edited by a, c or d.
    fn widen(&mut self, env: &Env, tables: &Tables) -> Result<(), Failure> {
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
                let Settled::Defs(ids) = &name.what else {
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
                                cache.insert(path.to_string(), self.identifiers(env, path)?);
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
        let modules: Vec<String> = counts
            .iter()
            .filter(|here| self.defs.get(*here).is_some_and(|(_, index)| *index == 0))
            .map(|here| self.path(here).unwrap_or_default().to_string())
            .collect();
        for path in modules {
            counts.extend(
                self.defs
                    .iter()
                    .filter(|(_, (p, _))| *p == path)
                    .map(|(here, _)| here.clone()),
            );
        }
        counts.extend(moved_files);
        self.edited = counts;
        Ok(())
    }

    /// Of the folder's definitions that `among` keeps (by address and path), those whose
    /// text in the folder writes one of the names `names` gives for their file's path:
    /// whose identifiers hold it, or cannot be had; or, in a file held at HEAD's
    /// reading, every definition of the file when its bytes on disk hold one as a whole
    /// word. A file whose bytes hold none of its names as a whole word is not parsed.
    fn writers(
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
            let identifiers = self.identifiers(env, path)?;
            for (here, index) in defs {
                let writes = match identifiers.get(index) {
                    Some(Some(ids)) => ids.iter().any(|i| names.contains(i)),
                    // Identifiers that cannot be had count as writing the name.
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
    fn edited_of(&self, here: impl IntoIterator<Item = String>) -> BTreeSet<String> {
        here.into_iter()
            .filter(|h| self.edited.contains(h))
            .collect()
    }
}

/// Whether `text` holds `word` with no character that continues an identifier, by
/// Unicode's rule, just before or just after it.
fn whole_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        let continues = |c: Option<char>| c.is_some_and(unicode_ident::is_xid_continue);
        !continues(before) && !continues(after)
    })
}

/// The names of the definitions of `places` that `w` gives as removed in the working
/// folder are taken as written nowhere: the removed definition is left out of the
/// table, and a name that resolves to it from elsewhere still resolves to it.
fn leave_out_removed(places: &mut Places, w: &Worktree) {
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

pub fn run(env: &mut Env, question: Question, asked: &Asked) -> Result<String, Failure> {
    if asked.at == WORKTREE {
        return at_folder(env, question, asked);
    }
    let env = &*env;
    let commit = env.repo.resolve(&asked.at)?;
    let tables = tables(env, &commit, &asked.at, asked)?;
    let view = View {
        at: commit.0.to_hex(),
        folder: None,
    };
    let resolve = |target: &str| -> Result<Target, Failure> {
        let found = find(env, &commit, &tables, target)?;
        Ok(Target::at_commit(&tables, found))
    };
    answer_question(env, &tables, &view, question, &resolve, asked)
}

/// The question asked of the working folder: its targets resolved among the folder's
/// definitions, and asked of HEAD's table for the definitions at HEAD they continue.
fn at_folder(env: &mut Env, question: Question, asked: &Asked) -> Result<String, Failure> {
    let folder = env.resolve(WORKTREE)?;
    let env = &*env;
    let base = env
        .repo
        .folder()
        .map(|f| f.base.clone())
        .ok_or_else(|| Failure::error("the working folder was not read"))?;
    let mut tables = tables(env, &base, "HEAD", asked)?;
    let mut w = Worktree::read(env, &base, &folder)?;
    w.widen(env, &tables)?;
    for places in &mut tables.tables {
        leave_out_removed(places, &w);
    }
    let view = View {
        at: env.shown(&folder),
        folder: Some(w),
    };
    let w = view
        .folder
        .as_ref()
        .expect("the view of the working folder");
    let resolve = |target: &str| find_in_folder(w, &tables, target);
    answer_question(env, &tables, &view, question, &resolve, asked)
}

/// The answer of `question`, its targets resolved by `find`.
fn answer_question(
    env: &Env,
    tables: &Tables,
    view: &View,
    question: Question,
    find: &dyn Fn(&str) -> Result<Target, Failure>,
    asked: &Asked,
) -> Result<String, Failure> {
    match question {
        Question::Users { target, path } => {
            users_of(env, tables, &find(target)?, path, view, asked)
        }
        Question::Uses { target } => uses_of(tables, &find(target)?, view, asked),
        Question::Reach { a, b } => {
            let a = find(a)?;
            let b = find(b)?;
            reach_of(&tables.tables, &a, &b, view, asked)
        }
    }
}

/// The table of each language with an indexer and a file at `commit`, the indexer run
/// when nothing is stored. The first that cannot be had fails the command, naming
/// `revision`.
fn tables(env: &Env, commit: &CommitId, revision: &str, asked: &Asked) -> Result<Tables, Failure> {
    let args = DepsArgs {
        run: true,
        budget_seconds: asked.indexer_budget,
        errors_file: false,
    };
    let mut deps = DepsFile::new(env);
    let mut tables = Vec::new();
    let mut languages = Vec::new();
    let mut without_indexer = false;
    for language in languages_at(env, commit)?.into_values() {
        if config_of(language).is_none() {
            without_indexer = true;
            continue;
        }
        let had = language_places(env, &mut deps, commit, language, &args, asked.fresh)?;
        match needed(language.name, revision, Without::NoWay, had)? {
            Ok(table) => {
                tables.push(table.places);
                languages.push(language.name);
            }
            Err(why) => {
                return Err(cannot_be_had(language.name, revision, &why, Without::NoWay));
            }
        }
    }
    Ok(Tables {
        tables,
        languages,
        without_indexer,
    })
}

/// The name of the definition `def` of `places`: what follows its file's path and `:` in
/// its address, empty for a module.
fn name_of(places: &Places, def: DefId) -> &str {
    let d = &places.defs[def as usize];
    let path = &places.files[d.file as usize].path;
    d.address
        .strip_prefix(path.as_str())
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or("")
}

/// Of `found`, by their addresses, the first of each address without ordinals: the
/// definitions they name, each once.
fn distinct<T: Copy>(found: impl Iterator<Item = (T, String)>) -> Vec<(T, String)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (item, address) in found {
        let address = without_ordinals(&address);
        if seen.insert(address.clone()) {
            out.push((item, address));
        }
    }
    out
}

/// The definition `target` names, an address or a name, resolved as `show` resolves it
/// by its first two tiers among the definitions of every table. None or several: exit
/// code 2, with `show`'s messages, or, for one `show` would find in a language with no
/// indexer, a message that says so.
fn find(env: &Env, commit: &CommitId, tables: &Tables, target: &str) -> Result<Found, Failure> {
    let all: Vec<Found> = tables
        .tables
        .iter()
        .enumerate()
        .flat_map(|(table, places)| {
            (0..places.defs.len() as DefId).map(move |def| Found { table, def })
        })
        .collect();
    let address_of = |f: &Found| tables.tables[f.table].defs[f.def as usize].address.as_str();
    let pairs = all
        .iter()
        .map(|f| (address_of(f), name_of(&tables.tables[f.table], f.def)));
    let found = distinct(
        by_address_or_name(pairs, target)
            .into_iter()
            .map(|i| (all[i], address_of(&all[i]).to_string())),
    );
    match found.as_slice() {
        [(one, _)] => Ok(*one),
        [] if tables.without_indexer => Err(without_indexer(env, commit, target)),
        many => Err(not_one(
            target,
            &many.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
        )),
    }
}

/// Whether `language` has no indexer.
fn no_indexer(language: &str) -> bool {
    by_name(language).and_then(config_of).is_none()
}

/// The failure of a `target` that no table holds, when a language with no indexer has a
/// file: the message of a definition of such a language that `show` would find, else
/// `show`'s.
fn without_indexer(env: &Env, commit: &CommitId, target: &str) -> Failure {
    let defs = match env.open_store().and_then(|mut store| {
        index_tree(&env.repo, &mut store, commit, &env.options)?;
        Ok(defs_at(&env.repo, &store, commit, &env.options)?)
    }) {
        Ok(defs) => defs,
        Err(failure) => return failure,
    };
    let defs: Vec<(String, &str)> = defs
        .iter()
        .filter(|d| no_indexer(&d.language))
        .map(|d| (address(&d.path, &d.def.name), d.def.name.as_str()))
        .collect();
    no_indexer_failure(&defs, target)
}

/// The failure of a `target` that no table holds, of `defs`, the addresses and names of
/// the definitions of the languages with no indexer.
fn no_indexer_failure(defs: &[(String, &str)], target: &str) -> Failure {
    let pairs = defs.iter().map(|(a, n)| (a.as_str(), *n));
    let found = distinct(
        by_address_or_name(pairs, target)
            .into_iter()
            .map(|i| ((), defs[i].0.clone())),
    );
    match found.as_slice() {
        [(_, address)] => Failure {
            code: 2,
            message: format!(
                "leyline: {} is in a language with no indexer; this question needs the \
                 dependency half",
                clean(address)
            ),
        },
        many => not_one(
            target,
            &many.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
        ),
    }
}

/// The definition `target` names among those of the working folder, resolved as
/// [`find`] resolves it at a commit, with the definition of `tables` at HEAD it
/// continues.
fn find_in_folder(w: &Worktree, tables: &Tables, target: &str) -> Result<Target, Failure> {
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
            ));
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

/// A table with nothing in it: where a target new in the working folder is answered
/// when its language has no table at HEAD.
fn no_table() -> Places {
    Places {
        texts: Vec::new(),
        files: Vec::new(),
        defs: Vec::new(),
        names: Vec::new(),
        unread: Vec::new(),
    }
}

/// The lists of a target that has nothing at HEAD.
fn no_lists() -> Lists {
    Lists {
        answer: Vec::new(),
        implied: Vec::new(),
        answer_places: 0,
        remainder: Vec::new(),
        elsewhere: Vec::new(),
        files_not_read: 0,
        target_not_covered: false,
        complete: true,
    }
}

/// The table of `target`: that of its definition at HEAD, else that of its language,
/// else none.
fn table_of<'t>(tables: &'t Tables, target: &Target, view: &View, empty: &'t Places) -> &'t Places {
    if let Some(f) = target.found {
        return &tables.tables[f.table];
    }
    let language = view
        .folder
        .as_ref()
        .and_then(|w| w.def(&target.here))
        .map(|(_, file, _)| file.language.name);
    match tables.languages.iter().position(|l| Some(*l) == language) {
        Some(table) => &tables.tables[table],
        None => empty,
    }
}

/// For each file of `places`, by path, the names under which an occurrence of the file
/// resolves to `target`, with those an import alias of the file pairs, at any remove,
/// with them or with `own`, the target's own name.
fn aliases(places: &Places, target: &[DefId], own: TextId) -> BTreeMap<String, BTreeSet<String>> {
    let mut found: BTreeMap<usize, BTreeSet<TextId>> = BTreeMap::new();
    for name in &places.names {
        if let Settled::Defs(ids) = &name.what
            && ids.iter().any(|d| target.contains(d))
        {
            let file = places.defs[name.def as usize].file as usize;
            found.entry(file).or_default().insert(name.text);
        }
    }
    let mut out = BTreeMap::new();
    for (f, file) in places.files.iter().enumerate() {
        let mut texts = found.remove(&f).unwrap_or_default();
        texts.insert(own);
        loop {
            let more: Vec<TextId> = file
                .aliases
                .iter()
                .flat_map(|&(a, b)| [(a, b), (b, a)])
                .filter(|(a, b)| texts.contains(a) && !texts.contains(b))
                .map(|(_, b)| b)
                .collect();
            if more.is_empty() {
                break;
            }
            texts.extend(more);
        }
        texts.remove(&own);
        if !texts.is_empty() {
            let names = texts.iter().map(|&t| places.texts[t as usize].clone());
            out.insert(file.path.clone(), names.collect());
        }
    }
    out
}

/// `users` of `target`, in the files under `path` when given.
fn users_of(
    env: &Env,
    tables: &Tables,
    target: &Target,
    path: Option<&str>,
    view: &View,
    asked: &Asked,
) -> Result<String, Failure> {
    if target.module {
        return Err(Failure {
            code: 2,
            message: format!(
                "leyline: {} is a module; users answers for a definition, not for a module",
                clean(&without_ordinals(&target.here))
            ),
        });
    }
    let empty = no_table();
    let places = table_of(tables, target, view, &empty);
    // The root is as no path.
    let under = path
        .map(|p| repo_path(env, p))
        .transpose()?
        .filter(|u| !u.is_empty());
    let mut files: Box<dyn Iterator<Item = &str>> = match &view.folder {
        None => Box::new(places.files.iter().map(|f| f.path.as_str())),
        Some(w) => Box::new(w.files.keys().map(String::as_str)),
    };
    if let (Some(path), Some(under)) = (path, &under)
        && !files.any(|f| within(f, under))
    {
        return Err(Failure {
            code: 2,
            message: format!(
                "leyline: no file read at {} matches {}",
                clean(&asked.at),
                clean(path)
            ),
        });
    }
    let inside_here = |file: &str| under.as_deref().is_none_or(|u| within(file, u));
    // A file of the table is under the path when it is there in the folder: its
    // module's address is its path.
    let inside = |file: &str| match &view.folder {
        None => inside_here(file),
        Some(w) => w.here(file).is_some_and(|here| inside_here(&here)),
    };
    let mut notes = Vec::new();
    let lists = match target.found {
        Some(f) => {
            if places.defs[f.def as usize].implied {
                notes.push(IMPLIED_USERS.to_string());
            }
            users(places, &self::target(places, f.def), &inside)
        }
        None => no_lists(),
    };
    let mut answer = answer(
        "users",
        places,
        &target.here,
        &lists,
        under.clone(),
        notes,
        view,
        asked,
    );
    if let Some(w) = &view.folder {
        // The edited users at HEAD.
        let were: BTreeSet<String> = lists
            .answer
            .iter()
            .chain(&lists.implied)
            .filter_map(|&d| view.here(&places.defs[d as usize].address))
            .collect();
        let mut edited = w.edited_of(were.iter().cloned());
        // The edited definitions that write the target's own name, at HEAD or in the
        // folder, or a name under which an occurrence of their file resolved to it at
        // HEAD.
        let own_here = w.own_name(&target.here);
        let mut names: Vec<String> = own_here.iter().cloned().collect();
        let mut own_at_head = None;
        let mut by_file = BTreeMap::new();
        if let Some(f) = target.found {
            let own = places.defs[f.def as usize].own;
            own_at_head = Some(places.texts[own as usize].clone());
            names.extend(own_at_head.clone());
            by_file = aliases(places, &self::target(places, f.def), own);
        }
        let names_in = |path: &str| {
            let mut all = names.clone();
            if let Some(more) = w.at_head(path).and_then(|head| by_file.get(&head)) {
                all.extend(more.iter().cloned());
            }
            all
        };
        let edited_here = |here: &str, path: &str| w.edited.contains(here) && inside_here(path);
        edited.extend(w.writers(env, &names_in, &edited_here)?);
        // Renamed: every definition that was no user at HEAD and writes the new name;
        // but not one whose references alone were updated and which did not write the
        // new name at HEAD, since each name it writes that differs is a rename.
        if let (Some(new), Some(old)) = (&own_here, &own_at_head)
            && new != old
        {
            let wrote_new: BTreeSet<String> = places
                .names
                .iter()
                .filter(|n| &places.texts[n.text as usize] == new)
                .filter_map(|n| view.here(&places.defs[n.def as usize].address))
                .collect();
            let renamed = |here: &str| w.renamed_only.contains(here) && !wrote_new.contains(here);
            let new = std::slice::from_ref(new);
            let not_a_user = |here: &str, path: &str| {
                !were.contains(here) && !renamed(here) && inside_here(path)
            };
            edited.extend(w.writers(env, &|_| new.to_vec(), &not_a_user)?);
        }
        edited.retain(|here| w.def(here).is_some_and(|(path, _, _)| inside_here(path)));
        if target.found.is_none() {
            edited.insert(target.here.clone());
        }
        view.finish(&mut answer, edited);
    }
    write(answer, asked)
}

/// `uses` of `target`.
fn uses_of(
    tables: &Tables,
    target: &Target,
    view: &View,
    asked: &Asked,
) -> Result<String, Failure> {
    let empty = no_table();
    let places = table_of(tables, target, view, &empty);
    let mut notes = Vec::new();
    let lists = match target.found {
        Some(f) => {
            let whole = self::target(places, f.def);
            let lists = uses(places, &whole);
            if holds_others(places, &whole) {
                notes.push(USES_WHOLE.to_string());
            }
            if !lists.implied.is_empty() {
                notes.push(IMPLIED_USES.to_string());
            }
            lists
        }
        None => no_lists(),
    };
    let mut answer = answer(
        "uses",
        places,
        &target.here,
        &lists,
        None,
        notes,
        view,
        asked,
    );
    if let Some(w) = &view.folder {
        let mut edited = w.edited_of(w.within(&target.here));
        if target.found.is_none() {
            edited.insert(target.here.clone());
        }
        view.finish(&mut answer, edited);
    }
    write(answer, asked)
}

/// Whether the whole of `target` is more than its own definitions.
fn holds_others(places: &Places, target: &[DefId]) -> bool {
    whole(places, target).len() > target.len()
}

/// The addresses of `ids` as `view` writes them, without ordinals, sorted, each once;
/// those removed in the working folder left out.
fn addresses(places: &Places, ids: &[DefId], view: &View) -> Vec<String> {
    let mut out: Vec<String> = ids
        .iter()
        .filter_map(|&d| view.here(&places.defs[d as usize].address))
        .map(|a| without_ordinals(&a))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The places of `unsettled`, each with the path of its file, as `view` writes them;
/// those in a definition removed in the working folder left out.
fn places_of(places: &Places, unsettled: &[Unsettled], view: &View) -> Vec<(Item, String)> {
    unsettled
        .iter()
        .filter_map(|u| {
            let name = &places.names[u.name as usize];
            let here = view.here(&places.defs[name.def as usize].address)?;
            let path = view.path_of(&here, &places.file_of(name).path).to_string();
            let item = Item {
                in_def: without_ordinals(&here),
                line: name.line,
                text: places.texts[name.text as usize].clone(),
                why: u.why.as_str(),
            };
            Some((item, path))
        })
        .collect()
}

/// The remainder of `count` places of which `placed` are listed.
fn remainder(count: u32, placed: Vec<(Item, String)>, all: bool) -> Remainder {
    let (items, paths): (Vec<Item>, Vec<String>) = placed.into_iter().unzip();
    let placed = items
        .into_iter()
        .zip(paths.iter().map(String::as_str))
        .collect();
    Remainder::new(count, placed, all)
}

/// What resolved to something else, by address without ordinals as `view` writes it,
/// `local` and `outside`: largest first, then a definition by its address, then
/// `local`, then `outside`, as [`Lists::elsewhere`] orders them. A definition removed in
/// the working folder is left out.
fn elsewhere(places: &Places, lists: &Lists, view: &View) -> Elsewhere {
    let mut by: BTreeMap<(u8, String), u32> = BTreeMap::new();
    for &(to, n) in &lists.elsewhere {
        let key = match to {
            To::Def(d) => match view.here(&places.defs[d as usize].address) {
                Some(here) => (0, without_ordinals(&here)),
                None => continue,
            },
            To::Local => (1, "local".to_string()),
            To::Outside => (2, "outside".to_string()),
        };
        *by.entry(key).or_default() += n;
    }
    let mut by: Vec<((u8, String), u32)> = by.into_iter().collect();
    // Stable: equal counts stay in the order of their keys.
    by.sort_by(|(_, a), (_, b)| b.cmp(a));
    Elsewhere {
        count: by.iter().map(|(_, n)| n).sum(),
        by: Counts(by.into_iter().map(|((_, key), n)| (key, n)).collect()),
    }
}

/// The files of `places` the indexer was not shown, and why.
fn files_not_covered(places: &Places) -> Vec<NotCoveredJson> {
    places
        .files
        .iter()
        .filter_map(|f| {
            f.not_covered.as_ref().map(|why| NotCoveredJson {
                path: f.path.clone(),
                why: why.clone(),
            })
        })
        .collect()
}

/// The answer of `users` or `uses` of the definition written `here`, from `lists` of
/// `places`.
#[allow(clippy::too_many_arguments)]
fn answer(
    question: &'static str,
    places: &Places,
    here: &str,
    lists: &Lists,
    within: Option<String>,
    mut notes: Vec<String>,
    view: &View,
    asked: &Asked,
) -> Answer<Vec<String>> {
    let answer = addresses(places, &lists.answer, view);
    let mut implied = addresses(places, &lists.implied, view);
    implied.retain(|a| !answer.contains(a));
    if lists.target_not_covered {
        notes.push(TARGET_NOT_COVERED.to_string());
    }
    if let Some(path) = &within {
        notes.push(format!("only files under {path}"));
    }
    let placed = places_of(places, &lists.remainder, view);
    Answer {
        question,
        target: without_ordinals(here),
        at: view.at.clone(),
        answer,
        complete: lists.complete,
        remainder: remainder(placed.len() as u32, placed, asked.all),
        elsewhere: elsewhere(places, lists, view),
        implied,
        within,
        files_not_read: lists.files_not_read,
        files_not_covered: files_not_covered(places),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: lists.target_not_covered,
        shallow: false,
        folder: None,
        edited: None,
    }
}

/// The answer of `users` or `uses`, in JSON or in text.
fn write(answer: Answer<Vec<String>>, asked: &Asked) -> Result<String, Failure> {
    if asked.json {
        return Ok(json(&answer)?);
    }
    Ok(text(&answer, &lines(&answer.answer), asked.remainder))
}

/// What `reach` answers.
#[derive(serde::Serialize)]
struct ReachAnswer {
    /// `yes` or `no`.
    answer: &'static str,
    /// From `a` to `b`, consecutive equal addresses once; empty for a `no`.
    chain: Vec<String>,
    /// How many definitions were reached: every one for a `no`; for a `yes`, those
    /// reached when the chain was found.
    reached: u32,
}

/// The search from `a` alone, with no end: a complete `no`, with `reached` as the
/// search from `a` gives it.
fn reach_from(places: &Places, a: DefId) -> Reach {
    let searched = reach(places, &target(places, a), &[]);
    Reach {
        chain: None,
        reached: searched.reached,
        unsettled: 0,
        named: Vec::new(),
        files_not_read: 0,
        complete: true,
    }
}

/// Whether the definition `a` reaches `b`, searched in the table of `a`, and the notes
/// of the answer. Two definitions of different tables, so of two languages, are joined
/// by no chain whatever the names on the way: the answer is a complete `no`, with
/// `reached` as the search from `a` gives it and a note that says why.
fn reach_between(tables: &[Places], a: Found, b: Found) -> (Reach, Vec<String>) {
    let places = &tables[a.table];
    if a.table != b.table {
        return (reach_from(places, a.def), vec![ACROSS.to_string()]);
    }
    let from = target(places, a.def);
    (reach(places, &from, &target(places, b.def)), Vec::new())
}

/// The addresses of `chain` as `view` writes them, without ordinals, consecutive equal
/// ones once.
fn chain_addresses(places: &Places, chain: &[DefId], view: &View) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for &d in chain {
        let Some(here) = view.here(&places.defs[d as usize].address) else {
            continue;
        };
        let address = without_ordinals(&here);
        if out.last() != Some(&address) {
            out.push(address);
        }
    }
    out
}

/// Whether `a` reaches `b`, as [`reach_between`] says. A target new in the working
/// folder has nothing at HEAD: the answer is `no`, from what `a` reaches when it is at
/// HEAD.
fn reach_of(
    tables: &[Places],
    a: &Target,
    b: &Target,
    view: &View,
    asked: &Asked,
) -> Result<String, Failure> {
    let empty = no_table();
    let places = match (a.found, b.found) {
        (Some(f), _) | (None, Some(f)) => &tables[f.table],
        (None, None) => &empty,
    };
    let (r, mut notes) = match (a.found, b.found) {
        (Some(fa), Some(fb)) => reach_between(tables, fa, fb),
        (Some(fa), None) => (reach_from(places, fa.def), Vec::new()),
        (None, _) => (
            Reach {
                chain: None,
                reached: 0,
                unsettled: 0,
                named: Vec::new(),
                files_not_read: 0,
                complete: true,
            },
            Vec::new(),
        ),
    };
    let holds = |f: Option<Found>| {
        f.is_some_and(|f| holds_others(&tables[f.table], &target(&tables[f.table], f.def)))
    };
    if holds(a.found) || holds(b.found) {
        notes.push(REACH_WHOLE.to_string());
    }
    let chain = chain_addresses(places, r.chain.as_deref().unwrap_or_default(), view);
    let placed = places_of(places, &r.named, view);
    let named_left_out = (r.named.len() - placed.len()) as u32;
    let mut answer = Answer {
        question: "reach",
        target: format!(
            "{} -> {}",
            without_ordinals(&a.here),
            without_ordinals(&b.here)
        ),
        at: view.at.clone(),
        answer: ReachAnswer {
            answer: if r.chain.is_some() { "yes" } else { "no" },
            chain,
            reached: r.reached,
        },
        complete: r.complete,
        remainder: remainder(r.unsettled - named_left_out, placed, asked.all),
        elsewhere: Elsewhere::none(),
        implied: Vec::new(),
        within: None,
        files_not_read: r.files_not_read,
        files_not_covered: files_not_covered(places),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: false,
        shallow: false,
        folder: None,
        edited: None,
    };
    if let Some(w) = &view.folder {
        // For a `yes`, the definitions on the chain; for a `no`, those reached.
        let on_the_way = match (&r.chain, a.found) {
            (Some(chain), _) => chain.clone(),
            (None, Some(fa)) => reached(places, &target(places, fa.def)),
            (None, None) => Vec::new(),
        };
        let mut edited = w.edited_of(
            on_the_way
                .iter()
                .filter_map(|&d| view.here(&places.defs[d as usize].address)),
        );
        for t in [a, b] {
            if t.found.is_none() {
                edited.insert(t.here.clone());
            }
        }
        // For a `no`, `B` when its address differs from HEAD's: a name of the new
        // address may now reach it.
        if r.chain.is_none()
            && let Some(fb) = b.found
            && tables[fb.table].defs[fb.def as usize].address != b.here
        {
            edited.insert(b.here.clone());
        }
        view.finish(&mut answer, edited);
    }
    if asked.json {
        return Ok(json(&answer)?);
    }
    let body = match answer.answer.answer {
        "yes" => {
            let chain: Vec<String> = answer.answer.chain.iter().map(|a| clean(a)).collect();
            format!("yes\n{}\n", chain.join(" -> "))
        }
        _ => "no\n".to_string(),
    };
    Ok(text(&answer, &body, asked.remainder))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_deps::{PlacedName, PlacesDef, PlacesFile};

    fn commit_view() -> View {
        View {
            at: String::new(),
            folder: None,
        }
    }

    /// A table of one file, `path`, with a module and the functions `f` and `g`; `f`
    /// writes `g`, resolved, and a name that is not settled.
    fn table(path: &str) -> Places {
        let def = |name: &str, container: Option<DefId>| PlacesDef {
            address: match name {
                "" => path.to_string(),
                name => format!("{path}:{name}"),
            },
            file: 0,
            container,
            own: 0,
            implied: false,
        };
        let name = |line: u32, what: Settled| PlacedName {
            def: 1,
            line,
            start: line * 10,
            text: 0,
            bare: true,
            follows: None,
            what,
        };
        Places {
            texts: vec![String::new()],
            files: vec![PlacesFile {
                path: path.to_string(),
                not_covered: None,
                aliases: Vec::new(),
                partial: false,
            }],
            defs: vec![def("", None), def("f", Some(0)), def("g", Some(0))],
            names: vec![
                name(2, Settled::Defs(vec![2])),
                name(3, Settled::Unresolved),
            ],
            unread: Vec::new(),
        }
    }

    #[test]
    fn reach_across_two_tables_is_a_complete_no() {
        let tables = [table("a.x"), table("b.y")];
        let a = Found { table: 0, def: 1 };
        let (r, notes) = reach_between(&tables, a, Found { table: 1, def: 2 });
        assert_eq!(r.chain, None);
        // `f` and the `g` it writes.
        assert_eq!(r.reached, 2);
        assert_eq!(r.unsettled, 0);
        assert!(r.named.is_empty());
        assert!(r.complete);
        assert_eq!(
            notes,
            [
                "the two are in different languages: the dependency half follows no name from \
              one to the other"
            ]
        );
        // In one table, the search as `reach` makes it, and no note.
        let (r, notes) = reach_between(&tables, a, Found { table: 0, def: 2 });
        assert_eq!(r.chain, Some(vec![1, 2]));
        assert!(notes.is_empty());
    }

    /// The fake index gives the parts of one definition one symbol, so a place resolves
    /// to both and is counted under the first: the merging of two parts' counts is
    /// checked here, with the order it gives.
    #[test]
    fn two_parts_are_one_key_with_their_counts_added() {
        let mut places = table("a.x");
        places.defs[2].address = "a.x:f#2".to_string();
        let lists = Lists {
            answer: Vec::new(),
            implied: Vec::new(),
            answer_places: 0,
            remainder: Vec::new(),
            elsewhere: vec![(To::Outside, 4), (To::Def(1), 3), (To::Def(2), 2)],
            files_not_read: 0,
            target_not_covered: false,
            complete: true,
        };
        let e = elsewhere(&places, &lists, &commit_view());
        assert_eq!(e.count, 9);
        assert_eq!(
            e.by.0,
            [("a.x:f".to_string(), 5), ("outside".to_string(), 4)]
        );
    }

    /// From the command line no chain holds two equal addresses in a row, since `reach`
    /// takes no edge between the parts of one definition; the rule is checked here.
    #[test]
    fn consecutive_equal_addresses_are_written_once() {
        let mut places = table("a.x");
        places.defs[2].address = "a.x:f#2".to_string();
        assert_eq!(
            chain_addresses(&places, &[0, 1, 2, 1], &commit_view()),
            ["a.x", "a.x:f"]
        );
    }
}
