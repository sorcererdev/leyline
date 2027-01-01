//! `changed`: the definitions added, removed, changed, reordered or moved between two
//! revisions, under a path, and how each changed, from what `diff` and `defs` compute. It
//! does not ask for the dependency half.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::language_files::LanguageFiles;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::diff::semantic_diff;
use sorcerer_leyline_history::usecases::syntactic::{defs_at, language_files};
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::paths::{PathAsked, within};
use crate::domain::reports::changed::{Change, Changed, ChangedItem};
use crate::domain::revision::Revision;
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::{Reading, RepoView};
use crate::usecases::index_history::index_revs;

/// What `changed` is asked: two revisions, already resolved, and a path.
pub(crate) struct Request {
    pub(crate) from: Revision,
    pub(crate) to: Revision,
    /// The path the items are looked for under, never the root
    /// ([`PathAsked::narrowing`]); none for every file, as for the root.
    pub(crate) under: Option<PathAsked>,
}

/// Each definition of a revision by its address: its path and its kind.
type ByAddress<'d> = BTreeMap<String, (&'d str, &'d str)>;

/// Indexes the history reachable from both revisions and says so, reads the language
/// files of each (a path under which no file is read at either fails, exit 2), then the
/// semantic diff from one to the other and the definitions of each, and keeps the items
/// of the diff under the path, by address.
pub(crate) fn changed<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    request: &Request,
) -> Result<Changed, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    G: Grammars,
{
    let (from, to) = (&request.from.commit, &request.to.commit);
    index_revs(reading, &[from.clone(), to.clone()])?;
    let read = files_read(&reading.view, request)?;
    let view = &reading.view;
    let diff = semantic_diff(
        view.repo,
        &mut *reading.store,
        view.grammars,
        from,
        to,
        view.options,
    )?;
    let defs_a = defs_at(view.repo, &*reading.store, from, view.options)?;
    let defs_b = defs_at(view.repo, &*reading.store, to, view.options)?;
    let under = request.under.as_ref().map(|u| u.from_root.as_str());
    let inside = |file: &str| under.is_none_or(|u| within(file, u));
    let items = items_under_the_path(&diff, &by_address(&defs_a), &by_address(&defs_b), &inside)?;
    Ok(Changed {
        from: from.clone(),
        to: to.clone(),
        typed: [request.from.typed.clone(), request.to.typed.clone()],
        under: under.map(str::to_string),
        diff,
        defs_a,
        defs_b,
        files: read.files,
        unread: read.unread,
        items,
    })
}

/// The language files read and not read at either revision, under the path.
struct FilesRead {
    /// Each path once.
    files: u32,
    /// Each path once.
    unread: u32,
}

/// The language files of both revisions, counted under the path; fails when a path is
/// asked under which no file is read at either.
fn files_read<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    request: &Request,
) -> Result<FilesRead, Error> {
    let files_a = language_files(view.repo, &request.from.commit, view.options)?;
    let files_b = language_files(view.repo, &request.to.commit, view.options)?;
    let under = request.under.as_ref();
    let inside = |file: &str| under.is_none_or(|u| within(file, &u.from_root));
    if let Some(under) = under {
        refuse_a_path_that_reads_nothing(request, under, &inside, &files_a, &files_b)?;
    }
    let unread: BTreeSet<&String> = files_a
        .unread
        .iter()
        .chain(&files_b.unread)
        .filter(|p| inside(p))
        .collect();
    let files = files_a
        .files
        .iter()
        .chain(&files_b.files)
        .map(|(f, _)| f.path.as_str())
        .filter(|p| inside(p))
        .collect::<BTreeSet<_>>()
        .len() as u32;
    Ok(FilesRead {
        files,
        unread: unread.len() as u32,
    })
}

/// Fails (status 2) when no file read at either revision is inside the path.
fn refuse_a_path_that_reads_nothing(
    request: &Request,
    under: &PathAsked,
    inside: &impl Fn(&str) -> bool,
    files_a: &LanguageFiles,
    files_b: &LanguageFiles,
) -> Result<(), Error> {
    if !files_a
        .files
        .iter()
        .chain(&files_b.files)
        .any(|(f, _)| inside(&f.path))
    {
        return Err(Error::NoFileReadAtEither {
            from: request.from.typed.clone(),
            to: request.to.typed.clone(),
            path: under.typed.clone(),
        });
    }
    Ok(())
}

/// Each definition of a revision by its address: its path and its kind.
fn by_address(defs: &[DefAt]) -> ByAddress<'_> {
    defs.iter()
        .map(|d| {
            let entry = (d.path.as_str(), d.def.kind.as_str());
            (address(&d.path, &d.def.name), entry)
        })
        .collect()
}

/// The path and the kind of the definition at `address`, an address of the diff: from
/// `here`, else from `other`. One in neither is an internal fault, never an item with no
/// kind nor an item dropped.
fn def_at<'m>(
    address: &str,
    here: &ByAddress<'m>,
    other: &ByAddress<'m>,
) -> Result<(&'m str, &'m str), Error> {
    here.get(address)
        .or_else(|| other.get(address))
        .copied()
        .ok_or_else(|| Error::NoDefinitionOfEither {
            address: address.to_string(),
        })
}

/// One item for each definition in a list of `d`, its kind from `first` (for a removal)
/// or `second`, in the order of the lists.
fn changed_items(
    d: &SemanticDiff,
    first: &ByAddress<'_>,
    second: &ByAddress<'_>,
) -> Result<Vec<ChangedItem>, Error> {
    let kind = |address: &str| Ok::<_, Error>(def_at(address, second, first)?.1.to_string());
    let item = |address: String, from: Option<String>, change, guess| {
        Ok::<_, Error>(ChangedItem {
            kind: kind(&address)?,
            address,
            from,
            change,
            guess,
        })
    };
    // Where each definition of the second revision was, when that differs.
    let was: BTreeMap<&str, &str> = d
        .pairs
        .iter()
        .filter(|p| p.from != p.to)
        .map(|p| (p.to.as_str(), p.from.as_str()))
        .collect();
    let mut items = Vec::new();
    for address in &d.added {
        items.push(item(address.clone(), None, Change::Added, None)?);
    }
    for address in &d.removed {
        items.push(ChangedItem {
            kind: def_at(address, first, second)?.1.to_string(),
            address: address.clone(),
            from: None,
            change: Change::Removed,
            guess: None,
        });
    }
    for c in &d.changed {
        items.push(item(
            c.address.clone(),
            c.from.clone(),
            Change::Edited(c.kind),
            c.guess,
        )?);
    }
    for r in &d.reordered {
        items.push(item(
            r.address.clone(),
            r.from.clone(),
            Change::Reordered,
            r.guess,
        )?);
    }
    for m in &d.moved {
        let change = if m.references_updated {
            Change::ReferencesUpdated
        } else {
            Change::Moved
        };
        items.push(item(m.to.clone(), Some(m.from.clone()), change, m.guess)?);
    }
    for u in &d.references_updated {
        let from = was.get(u.address.as_str()).map(|f| f.to_string());
        items.push(item(
            u.address.clone(),
            from,
            Change::ReferencesUpdated,
            u.guess,
        )?);
    }
    Ok(items)
}

/// The diff's items whose address, at either revision, is inside the path, sorted by
/// address.
fn items_under_the_path(
    d: &SemanticDiff,
    first: &ByAddress<'_>,
    second: &ByAddress<'_>,
    inside: &impl Fn(&str) -> bool,
) -> Result<Vec<ChangedItem>, Error> {
    // A definition is under the path when its address at either revision is.
    let mut items: Vec<ChangedItem> = Vec::new();
    for i in changed_items(d, first, second)? {
        let (here, _) = match i.change {
            Change::Removed => def_at(&i.address, first, second)?,
            _ => def_at(&i.address, second, first)?,
        };
        let was = match &i.from {
            Some(from) => Some(def_at(from, first, second)?.0),
            None => None,
        };
        if inside(here) || was.is_some_and(inside) {
            items.push(i);
        }
    }
    // Stable: two items of one address stay in the order of the lists.
    items.sort_by(|x, y| x.address.cmp(&y.address));
    Ok(items)
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_store::domain::lineage::EventKind;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard};

    #[test]
    fn an_address_of_the_diff_in_neither_revision_is_a_failure() {
        let first: ByAddress<'_> = [("a.x:f".to_string(), ("a.x", "function"))].into();
        let second: ByAddress<'_> = [("b.x:C".to_string(), ("b.x", "class"))].into();
        assert_eq!(
            def_at("a.x:f", &first, &second).ok(),
            Some(("a.x", "function"))
        );
        // The other revision when not in the one named first.
        assert_eq!(
            def_at("b.x:C", &first, &second).ok(),
            Some(("b.x", "class"))
        );
        let Err(failure) = def_at("a.x:gone", &first, &second) else {
            panic!("a failure")
        };
        assert!(
            matches!(&failure, Error::NoDefinitionOfEither { address } if address == "a.x:gone"),
            "{failure:?}"
        );
    }

    /// Two commits: the second changes `f`, adds `g` in `b.py` and removes `old`.
    fn bench() -> Bench {
        let repo = TestRepo::new();
        repo.write(
            "a.py",
            "def f():\n    return 1\n\n\ndef old():\n    return 0\n",
        );
        repo.commit("one");
        repo.write("a.py", "def f():\n    return 2\n");
        repo.write("b.py", "def g():\n    return 3\n");
        repo.commit("two");
        Bench::new(repo)
    }

    /// `changed HEAD~1 HEAD [PATH]` of [`bench`]: what it found, and the notes heard.
    fn changed_under(path: Option<&str>) -> (Result<Changed, Error>, Vec<String>) {
        let mut bench = bench();
        let revision = |bench: &mut Bench, typed: &str| Revision {
            commit: bench.env.resolve(typed).unwrap(),
            typed: typed.to_string(),
        };
        let request = Request {
            from: revision(&mut bench, "HEAD~1"),
            to: revision(&mut bench, "HEAD"),
            under: path.map(|p| PathAsked {
                typed: format!("./{p}"),
                from_root: p.to_string(),
            }),
        };
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let found = changed(&mut bench.reading(&mut store, &heard), &request);
        (found, heard.notes())
    }

    /// Every item of the diff, each with its kind and how it changed, by address.
    #[test]
    fn the_items_are_the_diff_s_with_their_kinds_by_address() {
        let (found, heard) = changed_under(None);
        assert_eq!(heard, ["history_indexed 2"]);
        let found = found.unwrap();
        let items: Vec<(&str, &str, Change)> = found
            .items
            .iter()
            .map(|i| (i.address.as_str(), i.kind.as_str(), i.change))
            .collect();
        assert_eq!(
            items,
            [
                ("a.py:f", "function", Change::Edited(EventKind::BodyChanged)),
                ("a.py:old", "function", Change::Removed),
                ("b.py", "module", Change::Added),
                ("b.py:g", "function", Change::Added),
            ]
        );
        assert_eq!((found.files, found.unread, found.under), (2, 0, None));
    }

    /// Under a path only the items of its files are kept and counted; a path under which
    /// no file is read at either revision fails after the history is said, naming both
    /// revisions and the path as typed.
    #[test]
    fn a_path_keeps_its_items_and_one_that_reads_nothing_fails_after_the_history() {
        let (found, _) = changed_under(Some("b.py"));
        let found = found.unwrap();
        let addresses: Vec<&str> = found.items.iter().map(|i| i.address.as_str()).collect();
        assert_eq!(addresses, ["b.py", "b.py:g"]);
        assert_eq!((found.files, found.under.as_deref()), (1, Some("b.py")));
        let (found, heard) = changed_under(Some("no/such"));
        assert!(
            matches!(&found, Err(Error::NoFileReadAtEither { from, to, path })
                if from == "HEAD~1" && to == "HEAD" && path == "./no/such"),
            "{:?}",
            found.err()
        );
        assert_eq!(heard, ["history_indexed 2"]);
    }
}
