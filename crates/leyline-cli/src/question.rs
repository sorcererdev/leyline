//! `leyline users`, `uses` and `reach`: the three dependency questions, each answered
//! from the table of every name of the revision (design 6.2), with the places it could
//! not settle. Asked of the working folder, each is answered from HEAD's table, with
//! the definitions edited since that the answer cannot speak for.

use std::collections::BTreeSet;

use sorcerer_leyline_deps::{
    Lists, Places, Reach, reached, target, users, uses, wanted_texts, without_ordinals,
};
use sorcerer_leyline_history::language_files;
use sorcerer_leyline_lang::for_path;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::Env;
use crate::adapters::sqlite_store_file::SqliteStoreFile;
use crate::adapters::typed_path::repo_path;
use crate::cli::deps_words::files_not_covered;
use crate::cli::failure::Failure;
use crate::cli::render::{clean, json};
use crate::cli::status_line::{lines, text};
use crate::domain::answer::{Answer, Elsewhere, NOT_COVERED};
use crate::domain::folder_keys::WORKTREE;
use crate::domain::paths::within;
use crate::domain::questions::lists::{
    IMPLIED_USERS, IMPLIED_USES, REACH_WHOLE, USES_WHOLE, answer, chain_addresses, holds_others,
    no_lists, no_table, places_of, reach_between, reach_from, remainder, table_of,
};
use crate::domain::questions::tables::{Found, Tables, Target};
use crate::domain::questions::view::View;
use crate::domain::questions::worktree::{Worktree, aliases, find_in_folder, leave_out_removed};
use crate::error::Error;
use crate::usecases::questions::folder::{compare_inputs, read_folder, widen, writers};
use crate::usecases::questions::tables::{find, tables};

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
        .ok_or(Error::FolderNotRead)?;
    let mut tables = tables(env, &base, "HEAD", asked)?;
    let mut w = read_folder(&env.view(), &mut SqliteStoreFile::new(env), &base, &folder)?;
    widen(&env.view(), &mut w, &tables)?;
    let disk = DiskFolder::new(&env.repo, &env.options);
    compare_inputs(&env.view(), &disk, &mut w, &tables.languages)?;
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
        edited.extend(writers(&self.env.view(), w, &names_in, &edited_here)?);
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
        edited.extend(writers(
            &self.env.view(),
            w,
            &|_| new.to_vec(),
            &not_a_user,
        )?);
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
