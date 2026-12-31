//! `reach`: whether the definition one target names reaches the one another names along
//! the uses of the table of every name of the revision (design 6.2), and by which chain.
//! Asked of the working folder, it is answered from HEAD's table, with the definitions
//! edited on the way since, which the answer cannot speak for.

use std::collections::BTreeSet;

use sorcerer_leyline_deps::domain::lists::{Reach, reached, target};
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use crate::domain::answer::Answer;
use crate::domain::questions::lists::{
    REACH_WHOLE, ReachOf, Reaches, holds_others, no_table, reach_answer, reach_between, reach_from,
};
use crate::domain::questions::tables::{Found, Target};
use crate::domain::questions::worktree::Worktree;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::RepoView;
use crate::ports::store_file::StoreFile;
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::questions::tables::{Asked, answered_from, find_target};

/// What `reach` is asked.
pub(crate) struct Request {
    pub(crate) asked: Asked,
    /// The target the search starts from, as typed.
    pub(crate) a: String,
    /// The target it looks for, as typed.
    pub(crate) b: String,
}

/// Whether the definition `a` names reaches the one `b` names: the tables had (the
/// indexer run when nothing is stored, and at the working folder the folder read), the
/// two targets found in that order, the search in the table of `a` (two of different
/// languages are joined by no chain), then at the folder the definitions edited on the
/// way.
pub(crate) fn reach<R, N, D, W, I, S, F, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &mut S,
    folder: &F,
    request: &Request,
) -> Result<Answer<Reaches>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    S: StoreFile,
    F: WorkingFolder,
    G: Grammars,
{
    let from = answered_from(view, asking, store, folder, &request.asked)?;
    let a = find_target(view, store, &from, &request.a)?;
    let b = find_target(view, store, &from, &request.b)?;
    let tables = &from.tables.tables;
    let empty = no_table();
    let places = match (a.found, b.found) {
        (Some(f), _) | (None, Some(f)) => &tables[f.table],
        (None, None) => &empty,
    };
    let (searched, notes) = searched(tables, places, &a, &b);
    let of = ReachOf {
        places,
        a: &a,
        b: &b,
        view: &from.view,
        listing: request.asked.listing,
    };
    let mut answer = reach_answer(&of, &searched, notes);
    if let Some(w) = &from.view.folder {
        let edited = edited_on_the_way(w, tables, &of, &searched);
        from.view.finish(&mut answer, edited);
    }
    Ok(answer)
}

/// The search from `a` to `b` in `places`, and the notes of the answer, as
/// [`reach_between`] makes them. A target new in the working folder has nothing at HEAD:
/// the answer is a complete `no`, from what `a` reaches when it is at HEAD.
fn searched(tables: &[Places], places: &Places, a: &Target, b: &Target) -> (Reach, Vec<String>) {
    let (searched, mut notes) = match (a.found, b.found) {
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
    (searched, notes)
}

/// The definitions of the working folder `w` edited on the way: on the chain when `a`
/// reaches `b`, else among those reached, each with what is inside it in the folder,
/// and `a`'s whole (a definition added inside one is a way on that HEAD's table does not
/// have); a target new in the folder; and, when it does not reach, `b` when its address
/// differs from HEAD's (a name of the new address may now reach it).
fn edited_on_the_way(
    w: &Worktree,
    tables: &[Places],
    of: &ReachOf<'_>,
    searched: &Reach,
) -> BTreeSet<String> {
    let ReachOf {
        places, a, b, view, ..
    } = *of;
    let on_the_way = match (&searched.chain, a.found) {
        (Some(chain), _) => chain.clone(),
        (None, Some(fa)) => reached(places, &target(places, fa.def)),
        (None, None) => Vec::new(),
    };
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
    if searched.chain.is_none()
        && let Some(fb) = b.found
        && tables[fb.table].defs[fb.def as usize].address != b.here
    {
        edited.insert(b.here.clone());
    }
    edited
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At as Place, FakeIndex};
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardFolder, HeardHalf, HeardStoreFile};
    use crate::domain::questions::lists::Listing;
    use crate::usecases::deps_half::StoredTable;
    use crate::usecases::questions::tables::{At, TablesAsked};

    const A: &str = "def target():\n    return 1\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

    /// `reach A B` at HEAD of one commit of `a.py` and `b.py`, `caller` calling `target`,
    /// over stand-in ports: what it answers, and the notes heard after the half's.
    fn reach_at_head(a: &str, b: &str) -> (Result<Reaches, Error>, Vec<String>) {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("one");
        let mut bench = Bench::new(repo);
        let commit = bench.env.resolve("HEAD").unwrap();
        let language = for_path("a.py").expect("a registered language");
        let index = FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(Place("b.py", "target", 2), "a.py:target")
            .scip();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, Ok(index), &["a.py", "b.py"]);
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
            a: a.to_string(),
            b: b.to_string(),
        };
        let view = bench.view(&heard);
        let answer = reach(&view, &mut half.asking(), &mut store, &folder, &request);
        drop((half, store));
        let notes = heard.notes();
        let after = notes.iter().rposition(|n| n.starts_with("indexer_ended"));
        let after = after.expect("the indexer ran") + 1;
        (answer.map(|a| a.answer), notes[after..].to_vec())
    }

    /// The answer holds whether it reaches, with the chain only when it does; at a commit
    /// no store is opened.
    #[test]
    fn reach_answers_whether_and_by_which_chain_and_opens_no_store() {
        let (answer, heard) = reach_at_head("caller", "target");
        let answer = answer.unwrap();
        assert!(answer.reaches);
        assert_eq!(answer.chain, ["b.py:caller", "a.py:target"]);
        assert!(heard.is_empty(), "{heard:?}");
        let (answer, _) = reach_at_head("target", "caller");
        let answer = answer.unwrap();
        assert!(!answer.reaches);
        assert!(answer.chain.is_empty());
    }

    /// `a` is found before `b`: when neither names a definition, the failure is `a`'s.
    #[test]
    fn the_first_target_is_found_first() {
        let (answer, _) = reach_at_head("nosuch_a", "nosuch_b");
        match answer {
            Err(Error::NotOne { target, .. }) => assert_eq!(target, "nosuch_a"),
            Err(e) => panic!("{e:?}"),
            Ok(_) => panic!("an answer"),
        }
    }
}
