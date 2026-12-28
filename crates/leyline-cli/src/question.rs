//! `leyline users`, `uses` and `reach`: the three dependency questions, each answered
//! from the table of every name of the revision (design 6.2), with the places it could
//! not settle. Asked of the working folder, each is answered from HEAD's table, with
//! the definitions edited since that the answer cannot speak for.

mod folder;
mod through;

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{
    DefId, Elsewhere as To, Lists, Places, Reach, Unsettled, config_of, reach, reached, target,
    users, uses, wanted_texts, whole, without_ordinals,
};
use sorcerer_leyline_history::{CommitId, defs_at, index_tree, language_files};
use sorcerer_leyline_lang::{address, by_name, for_path};

use crate::adapters::env::Env;
use crate::adapters::typed_path::repo_path;
use crate::cli::deps_words::files_not_covered;
use crate::cli::failure::Failure;
use crate::cli::render::{clean, json};
use crate::cli::status_line::{lines, text};
use crate::domain::answer::{
    Answer, Counts, Elsewhere, Item, NOT_COVERED, Remainder, TARGET_NOT_COVERED,
};
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::folder_keys::WORKTREE;
use crate::domain::paths::within;
use crate::domain::target::{by_address_or_name, not_one};
use crate::usecases::deps_half::{
    StoredTable, cannot_be_had, language_places, languages_at, needed,
};
use folder::{View, Worktree, aliases, find_in_folder, leave_out_removed};
pub(crate) use folder::{whole_word, whole_words};
pub(crate) use through::{AtFolder, FolderThrough, diff_at_folder};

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
pub(crate) struct Tables {
    pub(crate) tables: Vec<Places>,
    /// The language of each table.
    pub(crate) languages: Vec<&'static str>,
    /// Whether a language with no indexer has a file at the revision.
    without_indexer: bool,
}

/// A definition of one of the tables: the table, and its id there.
#[derive(Clone, Copy)]
pub(crate) struct Found {
    pub(crate) table: usize,
    pub(crate) def: DefId,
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
    w.compare_inputs(env, &tables.languages)?;
    // The files of each language not read are those of the commit the folder becomes.
    let unread = language_files(&env.repo, &folder, &env.options)?.unread;
    for (places, language) in tables.tables.iter_mut().zip(&tables.languages) {
        leave_out_removed(places, &w);
        places.unread = unread
            .iter()
            .filter(|path| for_path(path).is_some_and(|l| l.name == *language))
            .cloned()
            .collect();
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
pub(crate) fn tables(
    env: &Env,
    commit: &CommitId,
    revision: &str,
    asked: &Asked,
) -> Result<Tables, Failure> {
    let args = DepsArgs {
        run: true,
        budget_seconds: asked.indexer_budget,
        errors_file: false,
    };
    let mut deps = env.dependency_half();
    let mut tables = Vec::new();
    let mut languages = Vec::new();
    let mut without_indexer = false;
    for language in languages_at(&env.view(), commit)?.into_values() {
        if config_of(language).is_none() {
            without_indexer = true;
            continue;
        }
        let stored = if asked.fresh {
            StoredTable::Ignored
        } else {
            StoredTable::MayAnswer
        };
        let had = language_places(
            &env.view(),
            &mut deps.asking(),
            commit,
            language,
            &args,
            stored,
        )?;
        match needed(language.name, revision, Without::NoWay, had)? {
            Ok(table) => {
                tables.push(table.places);
                languages.push(language.name);
            }
            Err(why) => {
                return Err(cannot_be_had(language.name, revision, &why, Without::NoWay).into());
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
pub(crate) fn find(
    env: &Env,
    commit: &CommitId,
    tables: &Tables,
    target: &str,
) -> Result<Found, Failure> {
    find_with(tables, target, &|| without_indexer(env, commit, target))
}

/// [`find`], `none` giving the failure of a `target` that no table holds when a
/// language with no indexer has a file.
pub(crate) fn find_with(
    tables: &Tables,
    target: &str,
    none: &dyn Fn() -> Failure,
) -> Result<Found, Failure> {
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
        [] if tables.without_indexer => Err(none()),
        many => Err(not_one(
            target,
            &many.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
        )
        .into()),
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
        Err(e) => return e.into(),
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
pub(crate) fn no_indexer_failure(defs: &[(String, &str)], target: &str) -> Failure {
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
        )
        .into(),
    }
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

/// `users` of `target`, in the files under `path` when given.
fn users_of(
    env: &Env,
    tables: &Tables,
    target: &Target,
    path: Option<&str>,
    view: &View,
    asked: &Asked,
) -> Result<String, Failure> {
    refuse_a_module(target)?;
    let empty = no_table();
    let places = table_of(tables, target, view, &empty);
    // The root is as no path.
    let under = path
        .map(|p| repo_path(env, p))
        .transpose()?
        .filter(|u| !u.is_empty());
    if let (Some(path), Some(under)) = (path, &under) {
        refuse_a_path_that_reads_nothing(places, view, asked, path, under)?;
    }
    let asking = UsersOf {
        env,
        places,
        target,
        view,
        under: under.as_deref(),
    };
    let mut notes = Vec::new();
    let lists = asking.lists(&mut notes);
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
        asking.not_read_in_the_folder(&mut answer);
        let edited = asking.edited_users(w, &lists)?;
        view.finish(&mut answer, edited);
    }
    write(answer, asked)
}

/// Fails (status 2) when the target is a module, which `users` does not answer for.
fn refuse_a_module(target: &Target) -> Result<(), Failure> {
    if target.module {
        return Err(Failure {
            code: 2,
            message: format!(
                "leyline: {} is a module; users answers for a definition, not for a module",
                clean(&without_ordinals(&target.here))
            ),
        });
    }
    Ok(())
}

/// Fails (status 2) when no file read at the revision is under `under`, the path
/// `path` as the repository names it.
fn refuse_a_path_that_reads_nothing(
    places: &Places,
    view: &View,
    asked: &Asked,
    path: &str,
    under: &str,
) -> Result<(), Failure> {
    let mut files: Box<dyn Iterator<Item = &str>> = match &view.folder {
        None => Box::new(places.files.iter().map(|f| f.path.as_str())),
        Some(w) => Box::new(w.files.keys().map(String::as_str)),
    };
    if !files.any(|f| within(f, under)) {
        return Err(Failure {
            code: 2,
            message: format!(
                "leyline: no file read at {} matches {}",
                clean(&asked.at),
                clean(path)
            ),
        });
    }
    Ok(())
}

/// What `users` of one target reads: the table, the view and the path it looks under.
struct UsersOf<'a> {
    env: &'a Env,
    places: &'a Places,
    target: &'a Target,
    view: &'a View,
    /// The path as the repository names it; none for the root.
    under: Option<&'a str>,
}

impl UsersOf<'_> {
    /// Whether `file` is under the path, as it is named in the working folder.
    fn inside_here(&self, file: &str) -> bool {
        self.under.is_none_or(|u| within(file, u))
    }

    /// Whether a file of the table is under the path. In the folder it is there when its
    /// module's address, its path, is.
    fn inside(&self, file: &str) -> bool {
        match &self.view.folder {
            None => self.inside_here(file),
            Some(w) => w.here(file).is_some_and(|here| self.inside_here(&here)),
        }
    }

    /// The lists of the target's users in the files under the path; `notes` gains the
    /// note of an implied member.
    fn lists(&self, notes: &mut Vec<String>) -> Lists {
        match self.target.found {
            Some(f) => {
                if self.places.defs[f.def as usize].implied {
                    notes.push(IMPLIED_USERS.to_string());
                }
                users(self.places, &target(self.places, f.def), &|file: &str| {
                    self.inside(file)
                })
            }
            None => no_lists(),
        }
    }

    /// Counts the files not read as the folder has them: under the path as they are
    /// there.
    fn not_read_in_the_folder(&self, answer: &mut Answer<Vec<String>>) {
        let counted = self.places.unread.iter().filter(|p| self.inside(p)).count() as u32;
        let unread = self
            .places
            .unread
            .iter()
            .filter(|p| self.inside_here(p))
            .count() as u32;
        answer.files_not_read = answer.files_not_read.saturating_sub(counted) + unread;
        answer.complete = answer.complete && answer.files_not_read == 0;
    }

    /// The edited users at HEAD, and the edited definitions that write the target's name
    /// in the folder.
    fn edited_users(&self, w: &Worktree, lists: &Lists) -> Result<BTreeSet<String>, Failure> {
        let (places, target, view) = (self.places, self.target, self.view);
        let were: BTreeSet<String> = lists
            .answer
            .iter()
            .chain(&lists.implied)
            .filter_map(|&d| view.here(&places.defs[d as usize].address))
            .collect();
        let mut edited = w.edited_of(were.iter().cloned());
        // The edited definitions that write the target's own name, at HEAD or in the
        // folder, or a name under which an occurrence of any file resolved to it at
        // HEAD.
        let own_here = w.own_name(&target.here);
        let mut names: Vec<String> = own_here.iter().cloned().collect();
        let mut own_at_head = None;
        if let Some(f) = target.found {
            let own = places.defs[f.def as usize].own;
            own_at_head = Some(places.texts[own as usize].clone());
            names.extend(own_at_head.clone());
            let whole = self::target(places, f.def);
            names.extend(aliases(places, &whole, own));
            // And every text the commit's path wants for the target.
            names.extend(
                wanted_texts(places, &whole)
                    .into_iter()
                    .map(|t| places.texts[t as usize].clone()),
            );
        }
        let names_in = |_: &str| names.clone();
        let edited_here =
            |here: &str, path: &str| w.edited.contains(here) && self.inside_here(path);
        edited.extend(w.writers(self.env, &names_in, &edited_here)?);
        if let (Some(new), Some(old)) = (&own_here, &own_at_head)
            && new != old
        {
            self.writers_of_the_new_name(w, &were, new, &mut edited)?;
        }
        edited.retain(|here| {
            w.def(here)
                .is_some_and(|(path, _, _)| self.inside_here(path))
        });
        if target.found.is_none() {
            edited.insert(target.here.clone());
        }
        Ok(edited)
    }

    /// Adds to `edited` every definition that was no user at HEAD and writes the new
    /// name; but not one whose references alone were updated and which did not write the
    /// new name at HEAD, since each name it writes that differs is a rename.
    fn writers_of_the_new_name(
        &self,
        w: &Worktree,
        were: &BTreeSet<String>,
        new: &String,
        edited: &mut BTreeSet<String>,
    ) -> Result<(), Failure> {
        let places = self.places;
        let wrote_new: BTreeSet<String> = places
            .names
            .iter()
            .filter(|n| &places.texts[n.text as usize] == new)
            .filter_map(|n| self.view.here(&places.defs[n.def as usize].address))
            .collect();
        let renamed = |here: &str| w.renamed_only.contains(here) && !wrote_new.contains(here);
        let new = std::slice::from_ref(new);
        let not_a_user = |here: &str, path: &str| {
            !were.contains(here) && !renamed(here) && self.inside_here(path)
        };
        edited.extend(w.writers(self.env, &|_| new.to_vec(), &not_a_user)?);
        Ok(())
    }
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
        inputs_changed: None,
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
        inputs_changed: None,
    };
    if let Some(w) = &view.folder {
        // For a `yes`, the definitions on the chain; for a `no`, those reached.
        let on_the_way = match (&r.chain, a.found) {
            (Some(chain), _) => chain.clone(),
            (None, Some(fa)) => reached(places, &target(places, fa.def)),
            (None, None) => Vec::new(),
        };
        // Each of them with what is inside it in the folder, and `A`'s whole: a
        // definition added inside one is a way on that HEAD's table does not have.
        let on_the_way: BTreeSet<String> = on_the_way
            .iter()
            .filter_map(|&d| view.here(&places.defs[d as usize].address))
            .chain([a.here.clone()])
            .collect();
        let mut edited = w.edited_of(on_the_way.iter().flat_map(|here| w.within(here)));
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
    use sorcerer_leyline_deps::{PlacedName, PlacesDef, PlacesFile, Settled};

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
