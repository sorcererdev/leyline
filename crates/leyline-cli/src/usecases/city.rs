//! `city`: the description of what changed between two revisions, as the city crate
//! draws it. It computes no change of its own: the items and the definitions are what
//! `changed` finds, the reach, when asked, is the dependency half as `diff` asks it, and
//! the lines are those of the later commit's tables of names between two commits, and
//! HEAD's, carried into the folder, at the working folder.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use sorcerer_leyline_city::domain::describe::{Description, describe};
use sorcerer_leyline_city::domain::layout::{
    Def, Folder, Input, Item, Lines, Reach, Sources, code_bytes, code_paths,
};
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::BlobId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::domain::address::{address, parse_address};
use sorcerer_leyline_lang::domain::registry::by_name;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::paths::within;
use crate::domain::reports::changed::Changed;
use crate::domain::reports::city::{folder_lines_of, later_lines_of, reach_of};
use crate::domain::reports::diff::{Ends, Half};
use crate::domain::shown::{folder_keys, shown};
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::{Reading, RepoView};
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::changed::{self, changed};
use crate::usecases::deps_half::{StoredTable, language_places};
use crate::usecases::diff::{self, Strict};

/// What `city` is asked.
pub(crate) struct Request<'a> {
    /// The two revisions, already resolved, and the path, as `changed` is asked them.
    pub(crate) changed: changed::Request,
    /// How the reach is asked (`--deps`); none when it is not.
    pub(crate) deps: Option<&'a DepsArgs>,
    /// Whether the code of each change is carried, and up to how many bytes.
    pub(crate) code_limit: CodeLimit,
}

/// Whether the code of each change is carried, and up to how many bytes of line text.
#[derive(Clone, Copy)]
pub(crate) enum CodeLimit {
    /// Left out (`--no-code`).
    LeftOut,
    /// Carried, and the command fails when it is more than this many bytes
    /// (`--code-limit`, 2,000,000 when not given).
    Bytes(u64),
}

/// What `changed` finds (the history said first), then, with `deps`, what the
/// dependency half reaches as `diff` asks it (a half that cannot be had fails, pointing at
/// leaving out `--deps`, at the working folder too) and its lines, then the bytes of the
/// files whose code is carried, then the description; code over its limit fails.
pub(crate) fn city<R, S, N, D, W, I, F, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    folder: &F,
    request: &Request<'_>,
) -> Result<Description, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    F: WorkingFolder,
    G: Grammars,
{
    let found = changed(reading, &request.changed)?;
    let view = &reading.view;
    let (reach, lines) = match request.deps {
        Some(args) => {
            let (reach, lines) =
                reach(view, asking, &*reading.store, folder, request, args, &found)?;
            (Some(reach), lines)
        }
        None => (None, None),
    };
    let mut input = input(view, &found, reach);
    input.lines = lines;
    if let CodeLimit::Bytes(_) = request.code_limit {
        input.sources = Some(sources(view.repo, &input, &found)?);
    }
    let description = describe(&input);
    refuse_code_over_the_limit(&description, request.code_limit)?;
    Ok(description)
}

/// What the dependency half of the change reaches, from `store`, which `changed` read:
/// asked as `diff` asks it, a half that cannot be had failing as `--deps` says. With it,
/// the lines: between two commits those of the later commit ([`later_lines`]); at the
/// working folder HEAD's, carried into the folder ([`folder_lines_of`]), from the tables
/// the half already had, so nothing more is asked.
fn reach<R, N, D, W, I, S, F, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &S,
    folder: &F,
    request: &Request<'_>,
    args: &DepsArgs,
    changed: &Changed,
) -> Result<(Reach, Option<Lines>), Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    S: Store,
    F: WorkingFolder,
    G: Grammars,
{
    let asked = diff::Request {
        from: request.changed.from.clone(),
        to: request.changed.to.clone(),
        deps: Some(args),
        without: Without::LeaveOutDeps,
        strict: Strict::Fail,
    };
    let half = diff::found(view, asking, store, folder, &asked, &changed.diff)?;
    let lines = match &half {
        Half::Commits { ends, .. } => Some(later_lines(view, asking, changed, ends, args)?),
        Half::Folder(folder) => Some(folder_lines_of(folder, &changed.diff)),
        Half::NotAsked { .. } => None,
    };
    Ok((reach_of(half), lines))
}

/// The lines of the tables of names at the later commit of `changed`, of each language
/// whose entry in `ends` was had and whose half there read a file: each table asked once,
/// as stored when that half was asked, so the indexer does not run for it. A language
/// with no file read there has no definition there and is not asked (its half there was
/// never asked, and asking now would run the indexer). A language whose table cannot be
/// had is said among the notes, and its definitions are things whose uses are not known;
/// the command goes on. A failure to ask fails it.
///
/// The table is the later commit's own, with nothing left out by request: a file `diff`
/// left out of that half only to match the earlier commit was analysed there, so its
/// lines are settled uses and are drawn, though the reach, which needs both ends, does
/// not know it.
fn later_lines<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    changed: &Changed,
    ends: &Ends,
    args: &DepsArgs,
) -> Result<Lines, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let (to, revision) = (&changed.to, changed.typed[1].as_str());
    let mut tables = Vec::new();
    let mut not_had = Vec::new();
    for (name, both) in ends {
        let read_at_to = matches!(both, Ok((_, at_to)) if !at_to.files.is_empty());
        let Some(language) = by_name(name).filter(|_| read_at_to) else {
            continue;
        };
        match language_places(view, asking, to, language, args, StoredTable::MayAnswer)? {
            Ok(table) => tables.push(table.places),
            Err(why) => {
                view.notes.lines_missing(name, revision, &why);
                not_had.push(*name);
            }
        }
    }
    let tables: Vec<&Places> = tables.iter().collect();
    Ok(later_lines_of(&tables, &not_had, &changed.defs_b))
}

/// What the city is given, the files' bytes aside: the revisions as the answer names them
/// and as given, the definitions of each end, the items, what was carried, the files
/// read, the folder's keys, and the reach.
fn input<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    found: &Changed,
    reach: Option<Reach>,
) -> Input {
    let under = found.under.clone();
    let items: Vec<Item> = found
        .items
        .iter()
        .map(|i| Item {
            address: i.address.clone(),
            from: i.from.clone(),
            kind: i.kind.clone(),
            change: i.change.as_str().to_string(),
            guess: i.guess,
        })
        .collect();
    // The files `changed` read, and one more for each file an item is at that the path
    // does not hold: an item that crossed its edge.
    let outside: BTreeSet<&str> = items
        .iter()
        .map(|i| parse_address(&i.address).0)
        .filter(|file| under.as_deref().is_some_and(|u| !within(file, u)))
        .collect();
    let carried = found
        .diff
        .pairs
        .iter()
        .filter(|p| p.from != p.to)
        .map(|p| (p.from.clone(), p.to.clone()))
        .collect();
    let folder = view.repo.folder();
    let [from_given, to_given] = found.typed.clone();
    Input {
        from: shown(folder, &found.from),
        to: shown(folder, &found.to),
        from_given,
        to_given,
        within: under,
        a: defs_of(&found.defs_a),
        b: defs_of(&found.defs_b),
        carried,
        files: found.files + outside.len() as u32,
        files_not_read: found.unread,
        folder: folder_keys(folder).map(|k| Folder {
            base: k.base,
            held: k.held,
            broken: k.broken,
        }),
        items,
        reach,
        sources: None,
        lines: None,
    }
}

/// The definitions of one end, as the city takes them.
fn defs_of(defs: &[DefAt]) -> Vec<Def> {
    let names: HashMap<(&str, u32), &str> = defs
        .iter()
        .map(|d| ((d.path.as_str(), d.index), d.def.name.as_str()))
        .collect();
    defs.iter()
        .map(|d| {
            let parent = d
                .def
                .parent
                .and_then(|p| names.get(&(d.path.as_str(), p)).copied());
            // A name is its parent's name, one character that joins, and its own.
            let own = match parent {
                Some(name) if !name.is_empty() => {
                    d.def.name.chars().skip(name.chars().count() + 1).collect()
                }
                _ => d.def.name.clone(),
            };
            Def {
                address: address(&d.path, &d.def.name),
                parent: parent.map(|name| address(&d.path, name)),
                own,
                path: d.path.clone(),
                kind: d.def.kind.clone(),
                language: d.language.clone(),
                shape: d.def.shape.to_hex(),
                size: d.def.size,
                start_byte: d.def.start_byte,
                end_byte: d.def.end_byte,
                start_line: d.def.start_line,
                end_line: d.def.end_line,
            }
        })
        .collect()
}

/// The bytes of each file whose code is carried, at each end: the blob of a definition of
/// the file at that end, read once. At the working folder these are the bytes the engine
/// read, and for a held file its last commit's.
fn sources<R: Repository>(repo: &R, input: &Input, found: &Changed) -> Result<Sources, Error> {
    let read = |defs: &[DefAt], paths: BTreeSet<String>| {
        let blobs: HashMap<&str, &BlobId> =
            defs.iter().map(|d| (d.path.as_str(), &d.blob)).collect();
        paths
            .into_iter()
            .map(|path| {
                let blob = blobs
                    .get(path.as_str())
                    .expect("a file the code needs is a file of that end's definitions");
                Ok((path, repo.read_blob(blob)?))
            })
            .collect::<Result<BTreeMap<String, Vec<u8>>, Error>>()
    };
    let paths = code_paths(input);
    Ok(Sources {
        a: read(&found.defs_a, paths.a)?,
        b: read(&found.defs_b, paths.b)?,
    })
}

/// Fails when the code the description carries is more bytes of line text than the
/// limit allows.
fn refuse_code_over_the_limit(description: &Description, limit: CodeLimit) -> Result<(), Error> {
    if let CodeLimit::Bytes(limit) = limit {
        let size = code_bytes(description);
        if size > limit {
            return Err(Error::CodeOverLimit { size, limit });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::Unavailable;
    use sorcerer_leyline_deps::testing::{At as Place, FakeIndex};
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use sorcerer_leyline_city::domain::layout::Drawn;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardFolder, HeardHalf, ReadOnceDepsFile};
    use crate::domain::revision::Revision;

    const A: &str = "def target():\n    return 1\n";
    /// `target` with its body edited.
    const A_EDITED: &str = "def target():\n    return 2\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

    /// What the indexer says of `a.py` and `b.py`, at either commit.
    fn index() -> Vec<u8> {
        let language = for_path("a.py").expect("a registered language");
        FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(Place("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// The description from the first of two commits to the second, which edits `target`,
    /// with the reach asked when `deps`, the indexer giving `index`: what it made and the
    /// notes heard.
    fn described(
        deps: bool,
        code_limit: CodeLimit,
        index: Result<Vec<u8>, Unavailable>,
    ) -> (Result<Description, Error>, Vec<String>) {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("one");
        repo.write("a.py", A_EDITED);
        repo.commit("two");
        let mut bench = Bench::new(repo);
        let revision = |bench: &mut Bench, typed: &str| Revision {
            commit: bench.env.resolve(typed).unwrap(),
            typed: typed.to_string(),
        };
        let args = DepsArgs {
            run: true,
            budget_seconds: 60,
            errors_file: false,
        };
        let request = Request {
            changed: changed::Request {
                from: revision(&mut bench, "HEAD~1"),
                to: revision(&mut bench, "HEAD"),
                under: None,
            },
            deps: deps.then_some(&args),
            code_limit,
        };
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, index, &["a.py", "b.py"]);
        let folder = HeardFolder {
            heard: &heard,
            changed: Vec::new(),
        };
        let made = city(
            &mut bench.reading(&mut store, &heard),
            &mut half.asking(),
            &folder,
            &request,
        );
        drop(half);
        (made, heard.notes())
    }

    /// Without `--deps`, only the history is said, nothing is asked of the half, and the
    /// description carries the items of `changed`, the revisions as given, and the code.
    #[test]
    fn without_the_reach_only_the_history_is_said() {
        let (made, heard) = described(false, CodeLimit::Bytes(2_000_000), Ok(index()));
        let made = made.unwrap();
        assert_eq!(heard, ["history_indexed 2"]);
        let changes: Vec<&str> = made.changes.iter().map(|i| i.address.as_str()).collect();
        assert_eq!(changes, ["a.py:target"]);
        assert_eq!(
            (made.from_given.as_str(), made.to_given.as_str()),
            ("HEAD~1", "HEAD")
        );
        assert!(made.reach.is_none());
        assert!(code_bytes(&made) > 0);
    }

    /// With `--deps`, the two ends are asked after the history, and the edit of `target`
    /// reaches its caller, found by meaning.
    #[test]
    fn with_the_reach_the_ends_are_asked_after_the_history() {
        let (made, heard) = described(true, CodeLimit::LeftOut, Ok(index()));
        let made = made.unwrap();
        assert_eq!(heard[0], "history_indexed 2");
        assert_eq!(heard.iter().filter(|n| *n == "run").count(), 2, "{heard:?}");
        let reach = made.reach.expect("the reach was asked");
        assert_eq!(reach.basis, "meaning");
        let causes: Vec<&str> = reach.causes.iter().map(|c| c.cause.as_str()).collect();
        assert_eq!(causes, ["a.py:target"]);
        assert!(made.code.is_none());
    }

    /// A half that cannot be had fails after the history, pointing at leaving out
    /// `--deps`, before the code is looked at.
    #[test]
    fn a_half_that_cannot_be_had_fails_pointing_at_leaving_out_deps() {
        let failed = Err(Unavailable::Failed {
            indexer: "an-indexer".to_string(),
            reason: "no".to_string(),
        });
        let (made, heard) = described(true, CodeLimit::Bytes(1), failed);
        assert!(
            matches!(&made, Err(Error::HalfCannotBeHad { revision, without: Without::LeaveOutDeps, .. })
                if revision == "HEAD~1"),
            "{:?}",
            made.err()
        );
        assert_eq!(heard[0], "history_indexed 2");
    }

    /// Code over its limit fails with its size and the limit; at the size itself it does
    /// not.
    #[test]
    fn code_over_its_limit_fails_with_its_size() {
        let (made, _) = described(false, CodeLimit::Bytes(2_000_000), Ok(index()));
        let size = code_bytes(&made.unwrap());
        let (made, heard) = described(false, CodeLimit::Bytes(size - 1), Ok(index()));
        assert!(
            matches!(&made, Err(Error::CodeOverLimit { size: s, limit }) if *s == size && *limit == size - 1),
            "{:?}",
            made.err()
        );
        assert_eq!(heard, ["history_indexed 2"]);
        let (made, _) = described(false, CodeLimit::Bytes(size), Ok(index()));
        assert!(made.is_ok());
    }

    /// The description of [`described`] with the reach asked, the dependency file one
    /// that lends nothing back once written ([`ReadOnceDepsFile`]): each half is had from
    /// its run, and the later commit's table, asked after, cannot be.
    fn described_reading_once() -> (Result<Description, Error>, Vec<String>) {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("one");
        repo.write("a.py", A_EDITED);
        repo.commit("two");
        let mut bench = Bench::new(repo);
        let revision = |bench: &mut Bench, typed: &str| Revision {
            commit: bench.env.resolve(typed).unwrap(),
            typed: typed.to_string(),
        };
        let args = DepsArgs {
            run: true,
            budget_seconds: 60,
            errors_file: false,
        };
        let request = Request {
            changed: changed::Request {
                from: revision(&mut bench, "HEAD~1"),
                to: revision(&mut bench, "HEAD"),
                under: None,
            },
            deps: Some(&args),
            code_limit: CodeLimit::LeftOut,
        };
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let half = HeardHalf::new(&heard, Ok(index()), &["a.py", "b.py"]);
        let mut deps = ReadOnceDepsFile::new();
        let folder = HeardFolder {
            heard: &heard,
            changed: Vec::new(),
        };
        let made = city(
            &mut bench.reading(&mut store, &heard),
            &mut Asking {
                deps: &mut deps,
                workplace: &half.workplace,
                indexers: &half.indexers,
            },
            &folder,
            &request,
        );
        drop(half);
        (made, heard.notes())
    }

    /// A table that cannot be had although its half was: the command goes on, the reach
    /// is what it is otherwise, no line is drawn in the language's files, every thing of
    /// them is one whose uses are not known, and the notes say so.
    #[test]
    fn a_table_that_cannot_be_had_leaves_the_reach_and_says_the_uses_are_not_known() {
        let (made, heard) = described_reading_once();
        let made = made.unwrap();
        let (usual, _) = described(true, CodeLimit::LeftOut, Ok(index()));
        let usual = usual.unwrap();
        assert_eq!(made.reach, usual.reach);
        assert!(!usual.lines.as_ref().unwrap().between.is_empty());
        let lines = made.lines.expect("lines between two commits");
        // Every file here is of the one language.
        assert_eq!(lines.between, Vec::<[u32; 8]>::new());
        assert_eq!(lines.unfollowed, Vec::<[u32; 2]>::new());
        let present: Vec<u32> = made
            .blocks
            .iter()
            .map(|b| b.drawn)
            .chain(made.buildings.iter().map(|b| b.drawn))
            .enumerate()
            .filter(|(_, drawn)| *drawn == Drawn::Present)
            .map(|(i, _)| i as u32)
            .collect();
        // `a.py`, `b.py`, `target` and `caller`.
        assert_eq!(present.len(), 4);
        assert_eq!(lines.not_yet, present);
        assert_eq!(heard.iter().filter(|n| *n == "run").count(), 2, "{heard:?}");
        assert_eq!(
            heard
                .iter()
                .filter(|n| n.starts_with("lines_missing"))
                .collect::<Vec<_>>(),
            [&format!(
                "lines_missing {} HEAD",
                for_path("a.py").unwrap().name
            )]
        );
    }
}
