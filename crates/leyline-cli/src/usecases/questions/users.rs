//! `users`: the definitions that use the one a target names, in the files under a path
//! when one is given, answered from the table of every name of the revision (design 6.2)
//! with the places it could not settle. Asked of the working folder, it is answered from
//! HEAD's table, with the definitions edited since that the answer cannot speak for.

use std::collections::BTreeSet;

use sorcerer_leyline_deps::domain::lists::{self, Lists, target, wanted_texts};
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use crate::domain::answer::Answer;
use crate::domain::paths::within;
use crate::domain::questions::lists::{
    IMPLIED_USERS, ListsOf, answer, no_lists, no_table, table_of,
};
use crate::domain::questions::tables::Target;
use crate::domain::questions::view::View;
use crate::domain::questions::worktree::{Worktree, aliases};
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::RepoView;
use crate::ports::store_file::StoreFile;
use crate::ports::typed_paths::TypedPaths;
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::questions::folder::writers;
use crate::usecases::questions::tables::{Asked, answered_from, find_target};

/// What `users` is asked.
pub(crate) struct Request {
    pub(crate) asked: Asked,
    /// The target as typed: an address or a name.
    pub(crate) target: String,
    /// The path the users are looked for under, as typed; none for every file.
    pub(crate) path: Option<String>,
}

/// The users of the definition the target names: the tables had (the indexer run when
/// nothing is stored, and at the working folder the folder read), the target found (a
/// module refused), the path made one from the root and refused when no file read is
/// under it, then the lists of the table and, at the folder, the edited definitions the
/// answer cannot speak for.
pub(crate) fn users<R, N, D, W, I, S, F, P, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &mut S,
    folder: &F,
    paths: &P,
    request: &Request,
) -> Result<Answer<Vec<String>>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    S: StoreFile,
    F: WorkingFolder,
    P: TypedPaths,
    G: Grammars,
{
    let from = answered_from(view, asking, store, folder, &request.asked)?;
    let target = find_target(view, store, &from, &request.target)?;
    refuse_a_module(&target)?;
    let empty = no_table();
    let places = table_of(&from.tables, &target, &from.view, &empty);
    let under = path_under(paths, places, &from.view, request)?;
    let asking = UsersOf {
        repo_view: view,
        places,
        target: &target,
        view: &from.view,
        under: under.as_deref(),
    };
    let mut notes = Vec::new();
    let lists = asking.lists(&mut notes);
    let of = ListsOf {
        question: "users",
        places,
        here: &target.here,
        view: &from.view,
        listing: request.asked.listing,
    };
    let mut answer = answer(&of, &lists, under.clone(), notes);
    if let Some(w) = &from.view.folder {
        asking.not_read_in_the_folder(&mut answer);
        let edited = asking.edited_users(w, &lists)?;
        from.view.finish(&mut answer, edited);
    }
    Ok(answer)
}

/// Fails when the target is a module, which `users` does not answer for.
fn refuse_a_module(target: &Target) -> Result<(), Error> {
    if target.module {
        return Err(Error::IsAModule {
            target: target.here.clone(),
        });
    }
    Ok(())
}

/// The path asked, as the repository names it; none when none is asked, or for the root,
/// which is as no path. Fails when no file read at the revision is under it.
fn path_under<P: TypedPaths>(
    paths: &P,
    places: &Places,
    view: &View,
    request: &Request,
) -> Result<Option<String>, Error> {
    let Some(path) = &request.path else {
        return Ok(None);
    };
    let under = paths.path_from_root(path)?;
    if under.is_empty() {
        return Ok(None);
    }
    refuse_a_path_that_reads_nothing(places, view, &request.asked.typed, path, &under)?;
    Ok(Some(under))
}

/// Fails when no file read at the revision `at` (as typed) is under `under`, the path
/// `path` as the repository names it.
fn refuse_a_path_that_reads_nothing(
    places: &Places,
    view: &View,
    at: &str,
    path: &str,
    under: &str,
) -> Result<(), Error> {
    let mut files: Box<dyn Iterator<Item = &str>> = match &view.folder {
        None => Box::new(places.files.iter().map(|f| f.path.as_str())),
        Some(w) => Box::new(w.files.keys().map(String::as_str)),
    };
    if !files.any(|f| within(f, under)) {
        return Err(Error::NoFileRead {
            at: at.to_string(),
            path: path.to_string(),
        });
    }
    Ok(())
}

/// What `users` of one target reads: the repository, the table, the view and the path it
/// looks under.
struct UsersOf<'a, R, N, G> {
    repo_view: &'a RepoView<'a, R, N, G>,
    places: &'a Places,
    target: &'a Target,
    view: &'a View,
    /// The path as the repository names it; none for the root.
    under: Option<&'a str>,
}

impl<R: Repository, N, G: Grammars> UsersOf<'_, R, N, G> {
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
                lists::users(self.places, &target(self.places, f.def), &|file: &str| {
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
    fn edited_users(&self, w: &Worktree, lists: &Lists) -> Result<BTreeSet<String>, Error> {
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
        edited.extend(writers(self.repo_view, w, &names_in, &edited_here)?);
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
    ) -> Result<(), Error> {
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
        edited.extend(writers(self.repo_view, w, &|_| new.to_vec(), &not_a_user)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At as Place, FakeIndex};
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{
        Bench, Heard, HeardFolder, HeardHalf, HeardPaths, HeardStoreFile,
    };
    use crate::domain::questions::lists::Listing;
    use crate::usecases::deps_half::StoredTable;
    use crate::usecases::questions::tables::{At, TablesAsked};

    const A: &str = "def target():\n    return 1\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";
    /// A file of a language with no indexer.
    const Q: &str = "module Q where\n\nqq :: Int\nqq = 1\n";

    /// A bench of one commit of `a.py`, `b.py`, where `caller` calls `target`, and `q.hs`.
    fn bench() -> Bench {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B).write("q.hs", Q);
        repo.commit("one");
        Bench::new(repo)
    }

    /// What the indexer says of `a.py` and `b.py`.
    fn index() -> Vec<u8> {
        let language = for_path("a.py").expect("a registered language");
        FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(Place("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// `users TARGET [PATH]` at HEAD of [`bench`], over stand-in ports: the answer, and
    /// the notes heard, the ports' calls among them, from the first after the half's.
    fn users_at_head(
        target: &str,
        path: Option<&str>,
    ) -> (Result<Vec<String>, Error>, Vec<String>) {
        let mut bench = bench();
        let commit = bench.env.resolve("HEAD").unwrap();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, Ok(index()), &["a.py", "b.py"]);
        let mut store = HeardStoreFile::new(&heard, &bench.env);
        let folder = HeardFolder {
            heard: &heard,
            changed: Vec::new(),
        };
        let request = Request {
            asked: Asked {
                at: At::Commit(commit),
                typed: "HEAD".to_string(),
                tables: TablesAsked {
                    stored: StoredTable::MayAnswer,
                    indexer_budget: 60,
                },
                listing: Listing::UpToTheLimit,
            },
            target: target.to_string(),
            path: path.map(str::to_string),
        };
        let answer = users(
            &bench.view(&heard),
            &mut half.asking(),
            &mut store,
            &folder,
            &HeardPaths(&heard),
            &request,
        );
        drop((half, store));
        let notes = heard.notes();
        let after = notes.iter().rposition(|n| n.starts_with("indexer_ended"));
        let after = after.expect("the indexer ran") + 1;
        (answer.map(|a| a.answer), notes[after..].to_vec())
    }

    /// At a commit, the users of a definition of a table are its lists'; the path is made
    /// one from the root after the half is had, and the store is never opened.
    #[test]
    fn users_at_a_commit_open_no_store_and_make_the_path_after_the_half() {
        let (answer, heard) = users_at_head("target", None);
        assert_eq!(answer.unwrap(), ["b.py:caller"]);
        assert!(heard.is_empty(), "{heard:?}");
        let (answer, heard) = users_at_head("target", Some("b.py"));
        assert_eq!(answer.unwrap(), ["b.py:caller"]);
        assert_eq!(heard, ["path_from_root b.py"]);
    }

    /// A target found only in a language with no indexer opens the store, then fails
    /// naming it; one that names nothing opens it too, and fails as `show` would.
    #[test]
    fn a_target_without_an_indexer_is_looked_for_in_the_store_opened_then() {
        let (answer, heard) = users_at_head("qq", Some("b.py"));
        assert!(
            matches!(&answer, Err(Error::NoIndexer { address }) if address == "q.hs:qq"),
            "{answer:?}"
        );
        assert_eq!(heard, ["store_opened"]);
        let (answer, heard) = users_at_head("nosuch", None);
        assert!(matches!(&answer, Err(Error::NotOne { .. })), "{answer:?}");
        assert_eq!(heard, ["store_opened"]);
    }

    /// A module is refused before the path is made; a path under which no file is read
    /// fails naming the revision and the path as typed.
    #[test]
    fn a_module_is_refused_before_the_path_and_a_path_that_reads_nothing_after() {
        let (answer, heard) = users_at_head("b.py", Some("../x"));
        assert!(
            matches!(&answer, Err(Error::IsAModule { target }) if target == "b.py"),
            "{answer:?}"
        );
        assert!(heard.is_empty(), "{heard:?}");
        let (answer, _) = users_at_head("target", Some("no/such"));
        assert!(
            matches!(&answer, Err(Error::NoFileRead { at, path }) if at == "HEAD" && path == "no/such"),
            "{answer:?}"
        );
    }
}
