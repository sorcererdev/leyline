//! `uses`: what the definition a target names uses, answered from the table of every name
//! of the revision (design 6.2) with the places it could not settle. Asked of the working
//! folder, it is answered from HEAD's table, with the definitions edited inside the
//! target since, which the answer cannot speak for.

use sorcerer_leyline_deps::domain::lists::{self, Lists, target};
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use crate::domain::answer::Answer;
use crate::domain::questions::lists::{
    IMPLIED_USES, ListsOf, USES_WHOLE, answer, holds_others, no_lists, no_table, table_of,
};
use crate::domain::questions::tables::Target;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::RepoView;
use crate::ports::store_file::StoreFile;
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::questions::tables::{Asked, answered_from, find_target};

/// What `uses` is asked.
pub(crate) struct Request {
    pub(crate) asked: Asked,
    /// The target as typed: an address or a name.
    pub(crate) target: String,
}

/// What the definition the target names uses: the tables had (the indexer run when
/// nothing is stored, and at the working folder the folder read), the target found, then
/// the lists of its table and, at the folder, the definitions edited inside it.
pub(crate) fn uses<R, N, D, W, I, S, F, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &mut S,
    folder: &F,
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
    G: Grammars,
{
    let from = answered_from(view, asking, store, folder, &request.asked)?;
    let target = find_target(view, store, &from, &request.target)?;
    let empty = no_table();
    let places = table_of(&from.tables, &target, &from.view, &empty);
    let mut notes = Vec::new();
    let lists = used(places, &target, &mut notes);
    let of = ListsOf {
        question: "uses",
        places,
        here: &target.here,
        view: &from.view,
        listing: request.asked.listing,
    };
    let mut answer = answer(&of, &lists, None, notes);
    if let Some(w) = &from.view.folder {
        let mut edited = w.edited_of(w.within(&target.here));
        if target.found.is_none() {
            edited.insert(target.here.clone());
        }
        from.view.finish(&mut answer, edited);
    }
    Ok(answer)
}

/// The lists of what `target` uses in `places`, nothing for one new in the working
/// folder; `notes` gains the note of a target that holds other definitions, then that of
/// what is implied.
fn used(places: &Places, target: &Target, notes: &mut Vec<String>) -> Lists {
    let Some(f) = target.found else {
        return no_lists();
    };
    let whole = self::target(places, f.def);
    let lists = lists::uses(places, &whole);
    if holds_others(places, &whole) {
        notes.push(USES_WHOLE.to_string());
    }
    if !lists.implied.is_empty() {
        notes.push(IMPLIED_USES.to_string());
    }
    lists
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At as Place, FakeIndex};
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardFolder, HeardHalf, HeardStoreFile};
    use crate::domain::folder_keys::WORKTREE;
    use crate::domain::questions::lists::Listing;
    use crate::usecases::deps_half::StoredTable;
    use crate::usecases::questions::tables::{At, TablesAsked};

    const A: &str = "def target():\n    return 1\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";
    /// `caller` with its body edited, still calling `target`.
    const B_EDITED: &str = "from a import target\n\n\ndef caller():\n    return target() + 1\n";

    /// What the indexer says of `a.py` and `b.py`.
    fn index() -> Vec<u8> {
        let language = for_path("a.py").expect("a registered language");
        FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(Place("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// At the working folder, HEAD's half is had first, then the store is opened and the
    /// history said, then the inputs changed are asked on the base; the answer is HEAD's,
    /// at `WORKTREE`, with the target edited since.
    #[test]
    fn uses_at_the_folder_has_heads_half_then_reads_the_folder() {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("one");
        repo.write("b.py", B_EDITED);
        let mut bench = Bench::new(repo);
        let base = bench.env.resolve("HEAD").unwrap();
        let id = bench.env.resolve(WORKTREE).unwrap();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, Ok(index()), &["a.py", "b.py"]);
        let mut store = HeardStoreFile::new(&heard, &bench.env);
        let folder = HeardFolder {
            heard: &heard,
            changed: Vec::new(),
        };
        let request = Request {
            asked: Asked {
                at: At::Folder(id),
                typed: WORKTREE.to_string(),
                tables: TablesAsked {
                    stored: StoredTable::MayAnswer,
                    indexer_budget: 60,
                },
                listing: Listing::UpToTheLimit,
            },
            target: "caller".to_string(),
        };
        let view = bench.view(&heard);
        let answer = uses(&view, &mut half.asking(), &mut store, &folder, &request).unwrap();
        assert_eq!(answer.answer, ["a.py:target"]);
        assert_eq!(answer.at, WORKTREE);
        assert_eq!(answer.edited, Some(vec!["b.py:caller".to_string()]));
        assert!(!answer.complete);
        drop((half, store));
        let notes = heard.notes();
        let ended = notes.iter().position(|n| n.starts_with("indexer_ended"));
        let after = ended.expect("the indexer ran") + 1;
        let inputs = format!("inputs_changed {}", &base.0.to_hex()[..12]);
        assert_eq!(
            notes[after..],
            [
                "store_opened".to_string(),
                "history_indexed 1".to_string(),
                inputs
            ]
        );
    }
}
