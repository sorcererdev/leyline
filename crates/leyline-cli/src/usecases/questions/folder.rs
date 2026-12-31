//! The working folder as the dependency questions read it: its definitions read from the
//! store, the definitions that count as edited, the files an indexer is shown that
//! changed, and the definitions that write a name. No file of the folder is opened here:
//! what is read of it comes from the folder as read, or through [`WorkingFolder`].

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::domain::config::config_of;
use sorcerer_leyline_deps::domain::graph::DefId;
use sorcerer_leyline_deps::domain::places::Settled;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::diff::semantic_diff;
use sorcerer_leyline_history::usecases::syntactic::defs_at;
use sorcerer_leyline_lang::budget::Budget;
use sorcerer_leyline_lang::domain::parsed::parse_file;
use sorcerer_leyline_lang::domain::registry::by_name;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::questions::tables::Tables;
use crate::domain::questions::worktree::{Worktree, whole_word};
use crate::domain::shown::folder_keys;
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::{Reading, RepoView};
use crate::ports::store_file::StoreFile;
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::index_history::index_revs;

/// The folder whose id is `folder`, on `base`: the store opened (and made), HEAD's
/// history and the folder's step indexed into it and said, and the semantic diff from
/// `base`; then the folder read as [`worktree_of`] reads it.
pub(crate) fn read_folder<R, N, S, G>(
    view: &RepoView<'_, R, N, G>,
    store: &mut S,
    base: &CommitId,
    folder: &CommitId,
) -> Result<Worktree, Error>
where
    R: Repository,
    N: Notes,
    S: StoreFile,
    G: Grammars,
{
    let store = store.open()?;
    let mut reading = Reading {
        view: RepoView {
            repo: view.repo,
            options: view.options,
            notes: view.notes,
            grammars: view.grammars,
        },
        store,
    };
    index_revs(&mut reading, std::slice::from_ref(folder))?;
    let diff = semantic_diff(
        view.repo,
        reading.store,
        view.grammars,
        base,
        folder,
        view.options,
    )?;
    worktree_of(view, &*reading.store, folder, &diff)
}

/// The folder whose id is `folder`, read with `diff`, the semantic diff from its base, in
/// `store`, where the folder's step is indexed: its keys, then its definitions.
/// [`Error::FolderNotRead`] when the repository holds no folder.
pub(crate) fn worktree_of<R: Repository, N, S: Store, G>(
    view: &RepoView<'_, R, N, G>,
    store: &S,
    folder: &CommitId,
    diff: &SemanticDiff,
) -> Result<Worktree, Error> {
    let keys = folder_keys(view.repo.folder()).ok_or(Error::FolderNotRead)?;
    let defs = defs_at(view.repo, store, folder, view.options)?;
    Ok(Worktree::of(keys, defs, diff))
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
pub(crate) fn widen<R: Repository, N, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    w: &mut Worktree,
    tables: &Tables,
) -> Result<(), Error> {
    let mut counts = w.edited.clone();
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
            if let Some(here) = w.here(&def.address)
                && w.path(&here).is_some_and(|p| p != head_path(d as DefId))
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
            let Some(user) = w.here(&places.defs[name.def as usize].address) else {
                continue;
            };
            if counts.contains(&user) {
                continue;
            }
            for &id in ids {
                let used = &places.defs[id as usize].address;
                let Some(now) = w.here(used) else {
                    counts.insert(user.clone());
                    break;
                };
                if &now == used {
                    continue;
                }
                let stayed = w.path(&now) == Some(head_path(id));
                let writes_new = match (stayed, w.def(&user), w.own_name(&now)) {
                    (true, Some((path, _, index)), Some(own)) => {
                        if !cache.contains_key(path) {
                            cache.insert(path.to_string(), names_written(view, w, path)?);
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
        counts.extend(w.within(&here));
    }
    counts.extend(moved_files);
    w.edited = counts;
    Ok(())
}

/// Compares with HEAD's the files the indexers of `languages` would be shown that no
/// language claims: those that differ are the answer's `inputs_changed`.
pub(crate) fn compare_inputs<R: Repository, N, F: WorkingFolder, G>(
    view: &RepoView<'_, R, N, G>,
    folder: &F,
    w: &mut Worktree,
    languages: &[&str],
) -> Result<(), Error> {
    let exports: Vec<_> = languages
        .iter()
        .filter_map(|l| by_name(l).and_then(config_of))
        .map(|c| c.export_set())
        .collect();
    let shown = |path: &str| exports.iter().any(|e| e.is_match(path));
    let base = view
        .repo
        .folder()
        .map(|f| f.base.clone())
        .ok_or(Error::FolderNotRead)?;
    w.inputs_changed = folder.inputs_changed(&base, &shown)?;
    Ok(())
}

/// Of the folder's definitions that `among` keeps (by address and path), those whose
/// text in the folder writes one of the names `names` gives for their file's path:
/// whose names ([`names_written`]) hold it, or cannot be had; or, in a file held at HEAD's
/// reading, every definition of the file when its bytes on disk hold one as a whole
/// word. A file whose bytes hold none of its names as a whole word is not parsed.
pub(crate) fn writers<R: Repository, N, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    w: &Worktree,
    names: &dyn Fn(&str) -> Vec<String>,
    among: &dyn Fn(&str, &str) -> bool,
) -> Result<BTreeSet<String>, Error> {
    let mut by_file: BTreeMap<&str, Vec<(&str, usize)>> = BTreeMap::new();
    for here in &w.order {
        if let Some((path, _, index)) = w.def(here)
            && among(here, path)
        {
            by_file.entry(path).or_default().push((here, index));
        }
    }
    let mut out = BTreeSet::new();
    for (path, defs) in by_file {
        let names: Vec<String> = names(path).into_iter().filter(|n| !n.is_empty()).collect();
        let bytes = bytes(view, w, path)?;
        let text = String::from_utf8_lossy(&bytes);
        if !names.iter().any(|n| whole_word(&text, n)) {
            continue;
        }
        if w.held(path) {
            out.extend(defs.iter().map(|(here, _)| here.to_string()));
            continue;
        }
        let written = names_written(view, w, path)?;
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

// ---- what is read of the folder's files ----

/// The bytes of the folder's file at `path`: those the folder read for a file held
/// at HEAD's reading, else those of its blob. No file of the folder is opened here:
/// each is read once, when the folder is.
fn bytes<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    w: &Worktree,
    path: &str,
) -> Result<Vec<u8>, Error> {
    if w.held(path) {
        return view
            .repo
            .folder()
            .and_then(|f| f.held_bytes(path))
            .map(<[u8]>::to_vec)
            .ok_or_else(|| Error::FileNotRead {
                path: path.to_string(),
            });
    }
    Ok(view.repo.read_blob(&w.files[path].blob)?)
}

/// The names each definition of the folder's file at `path` writes, as the
/// dependency half reads them at a commit: the texts of its name leaves, in the
/// file's order; none for one whose names cannot be had. Those that bind are kept:
/// an import binds the names a commit's alias pairs are made of, which HEAD's table
/// cannot have for the folder.
fn names_written<R: Repository, N, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    w: &Worktree,
    path: &str,
) -> Result<Vec<Option<Vec<String>>>, Error> {
    let file = &w.files[path];
    let source = view.repo.read_blob(&file.blob)?;
    let seconds = view.options.file_budget_seconds;
    let over = |_| {
        Error::History(HistoryError::OverBudget {
            path: path.to_string(),
            seconds,
        })
    };
    let ready = view.grammars.ready(file.language)?;
    let parsed = parse_file(ready, &source, Budget::seconds(seconds)).map_err(over)?;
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

#[cfg(test)]
mod tests {
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardFolder, HeardStoreFile};
    use crate::domain::folder_keys::WORKTREE;

    /// A bench of one commit of `a.py` with `f`, whose folder adds `g` and is read.
    fn folder_adding_g() -> (Bench, CommitId, CommitId) {
        let repo = TestRepo::new();
        repo.write("a.py", "def f():\n    return 1\n");
        repo.commit("one");
        repo.write(
            "a.py",
            "def f():\n    return 1\n\ndef g():\n    return f()\n",
        );
        let mut bench = Bench::new(repo);
        let base = bench.env.resolve("HEAD").unwrap();
        let folder = bench.env.resolve(WORKTREE).unwrap();
        (bench, base, folder)
    }

    /// The store is opened when the folder is read, before the history is said, and
    /// once; the folder's definitions are read from it, the one it adds edited.
    #[test]
    fn the_folder_is_read_from_the_store_opened_then_its_history_said() {
        let (bench, base, folder) = folder_adding_g();
        let heard = Heard::default();
        let mut store = HeardStoreFile::new(&heard, &bench.env);
        let w = read_folder(&bench.view(&heard), &mut store, &base, &folder).unwrap();
        store.open().unwrap();
        assert_eq!(heard.notes(), ["store_opened", "history_indexed 1"]);
        assert_eq!(w.order, ["a.py", "a.py:f", "a.py:g"]);
        assert_eq!(w.edited.iter().collect::<Vec<_>>(), ["a.py:g"]);
    }

    /// The inputs changed are asked of the working folder on the folder's base, and kept
    /// as it gives them.
    #[test]
    fn the_inputs_changed_are_asked_on_the_base() {
        let (bench, base, folder) = folder_adding_g();
        let heard = Heard::default();
        let mut store = HeardStoreFile::new(&heard, &bench.env);
        let view = bench.view(&heard);
        let mut w = read_folder(&view, &mut store, &base, &folder).unwrap();
        let disk = HeardFolder {
            heard: &heard,
            changed: vec!["x.cfg".to_string()],
        };
        compare_inputs(&view, &disk, &mut w, &[]).unwrap();
        assert_eq!(w.inputs_changed, ["x.cfg"]);
        let asked = format!("inputs_changed {}", &base.0.to_hex()[..12]);
        assert_eq!(heard.notes()[2..], [asked]);
    }
}
