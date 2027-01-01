//! `rename TARGET NEW` (structural rename design, decisions 1 to 8): the target found
//! among HEAD's definitions as `users` finds one, the family of a method, the refusals,
//! the edits taken from HEAD's index, the two checks of the edited text, the three lists
//! of what was not updated, and the write of the files that hold an edit, all or none,
//! once both checks pass. The one command that writes in the working folder; nothing
//! goes into the lineage store, which it never opens.

mod checked;
mod lists;
mod second_check;

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::domain::config::{DepsConfig, config_of};
use sorcerer_leyline_deps::domain::graph::DefId;
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::tree::{TreeDeps, TreePositions};
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::syntactic::language_files;
use sorcerer_leyline_lang::budget::Budget;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::extract::analyze_within;
use sorcerer_leyline_lang::domain::parsed::{ParsedFile, parse_file};
use sorcerer_leyline_lang::domain::ready::Ready;
use sorcerer_leyline_lang::domain::registry::{Language, by_name};
use sorcerer_leyline_lang::ports::grammars::Grammars;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::tables::{Found, Tables, find_with, no_indexer_failure};
use crate::domain::rename::bytes::{head_bytes, over_budget, within_the_limit};
use crate::domain::rename::check;
use crate::domain::rename::edits::{self, Edit, Refusal, Tree};
use crate::domain::rename::target::{no_stub_beside, read_by_the_indexer, sharing_the_address};
use crate::domain::reports::rename::{Renamed, Writing, report_of};
use crate::domain::revision::Revision;
use crate::domain::target::not_one;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::clock::Clock;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::{Notes, RunReason};
use crate::ports::reading::RepoView;
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::deps_half::{
    HalfAsked, StoredTable, cannot_be_had, language_half, language_positions, needed,
};
use crate::usecases::questions::tables::{TablesAsked, tables};
use checked::checked;
use lists::lists;

/// How long one run of the indexer may take, in seconds: the questions' default.
const INDEXER_BUDGET: u64 = 600;

/// HEAD's tables are had as a question asked at HEAD has them: a table stored answers.
const TABLES: TablesAsked = TablesAsked {
    stored: StoredTable::MayAnswer,
    indexer_budget: INDEXER_BUDGET,
};

/// The half and the positions are asked with the indexer allowed to run, within
/// [`INDEXER_BUDGET`], no file of its error output kept.
const HALF: DepsArgs = DepsArgs {
    run: true,
    budget_seconds: INDEXER_BUDGET,
    errors_file: false,
};

/// What a rename is asked.
pub(crate) struct Request<'a> {
    /// HEAD, resolved by the wiring as its first step, and as typed: the half that
    /// cannot be had is said at it.
    pub(crate) head: Revision,
    pub(crate) target: &'a str,
    pub(crate) new: &'a str,
    pub(crate) writing: Writing,
}

/// `rename TARGET NEW`: HEAD's tables (the indexer run when nothing is stored), the
/// dependency file closed, the target found among them, HEAD's half and positions of
/// its language, the refusals of its file, the edits renaming it, the working folder
/// read and its refusals, the size limit, the two checks (their times read from `clock`
/// and said), the three lists of what was not updated, and the files written in
/// `folder` unless it is a dry run. A rename refused, a check failed or a write that
/// did not happen is the error, nothing written.
pub(crate) fn rename<R, N, D, W, I, F, C, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    folder: &F,
    clock: &C,
    request: &Request<'_>,
) -> Result<Renamed, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    F: WorkingFolder,
    C: Clock,
    G: Grammars,
{
    let (head, new) = (&request.head, request.new);
    let tables = tables(view, asking, &head.commit, &head.typed, &TABLES);
    // Closed while the target is looked for, its log beside it checkpointed and gone, and
    // opened again by the half: a kill in the search leaves no `-wal` or `-shm` file.
    asking.deps.close();
    let tables = tables?;
    let found = find_with(&tables, request.target, &mut || {
        without_indexer(view, &head.commit, request.target)
    })?;
    let target = Target::of(&tables, found);
    let (deps, positions) = halves(view, asking, head, target.language)?;
    target_file_is_read(view, &head.commit, target.config, &positions, &target.path)?;

    let seconds = view.options.file_budget_seconds;
    let sources = sources_of(view.repo, &deps)?;
    // The half holds the target's file, so a file of the language is parsed here.
    let ready = view.grammars.ready(target.language)?;
    let parsed = parsed(ready, &deps, &sources, seconds)?;
    let tree = Tree::new(ready, target.config, &deps, &parsed, &positions.positions)
        .map_err(|path| over_budget(&path, seconds))?;
    let ids = sharing_the_address(&deps, &target.address);
    let renamed = edits::edits(&tree, &ids, new).map_err(refused)?;
    let read = folder.read_on(&head.commit)?;
    unchanged_in_folder(folder, &read, &renamed.edits)?;
    let before = head_bytes(&deps, &sources, &renamed.edits);
    let edited = check::apply(&before, &renamed.edits, &renamed.old, new);
    within_the_limit(&edited).map_err(refused)?;

    let made = Made {
        head: &head.commit,
        places: target.places,
        tree: &tree,
        renamed: &renamed,
        members: members_of(&renamed, &ids),
        positions: &positions,
        sources: &sources,
        read: &read,
        edited: &edited,
        new,
        seconds,
    };
    let read_as_changed = checked(view, asking, clock, &made)?;
    let lists = lists(view, folder, &made)?;
    let report = report_of(
        &tree,
        target.address,
        new,
        &renamed.family,
        &renamed.edits,
        lists,
        read_as_changed,
    );
    let written = write(folder, request.writing, &before, &edited)?;
    Ok(Renamed { report, written })
}

/// A rename's edits, made and within the size limit: what its checks and its lists are
/// given.
struct Made<'a> {
    /// HEAD's commit.
    head: &'a CommitId,
    /// The table of names of the target's language at HEAD.
    places: &'a Places,
    tree: &'a Tree<'a>,
    renamed: &'a edits::Renamed,
    /// The definitions renamed: the target, or each member of its family.
    members: &'a [DefId],
    /// What HEAD's index says of the target's language.
    positions: &'a TreePositions,
    /// HEAD's bytes of each file of the dependency half, in its order.
    sources: &'a [Vec<u8>],
    /// The working folder, as it was read after the edits were found.
    read: &'a Folder,
    /// The edited bytes of each file that holds an edit.
    edited: &'a BTreeMap<String, Vec<u8>>,
    new: &'a str,
    /// The file budget, in seconds.
    seconds: f64,
}

/// The target as HEAD's tables have it: the table of its language, the language and its
/// indexer's data, its address without ordinals and its file.
struct Target<'t> {
    places: &'t Places,
    language: &'static Language,
    config: &'static DepsConfig,
    address: String,
    path: String,
}

impl<'t> Target<'t> {
    /// The definition `found` of `tables`.
    fn of(tables: &'t Tables, found: Found) -> Target<'t> {
        let places = &tables.tables[found.table];
        let language =
            by_name(tables.languages[found.table]).expect("a table's language is registered");
        let config = config_of(language).expect("a table's language has an indexer");
        let def = &places.defs[found.def as usize];
        Target {
            places,
            language,
            config,
            address: without_ordinals(&def.address),
            path: places.files[def.file as usize].path.clone(),
        }
    }
}

/// The definitions renamed: every member of the target's family, or the target, `ids`
/// (each definition at its address) when it is no method.
fn members_of<'a>(renamed: &'a edits::Renamed, ids: &'a [DefId]) -> &'a [DefId] {
    if renamed.family.is_empty() {
        ids
    } else {
        &renamed.family
    }
}

/// Writes `edited` in `folder`, all or none, each file still its bytes `before`, unless
/// `writing` is a dry run; what was done.
fn write<F: WorkingFolder>(
    folder: &F,
    writing: Writing,
    before: &BTreeMap<String, Vec<u8>>,
    edited: &BTreeMap<String, Vec<u8>>,
) -> Result<Writing, Error> {
    if writing == Writing::InTheFolder {
        folder
            .write_all(before, edited)
            .map_err(|failure| Error::RenameNotWritten { failure })?;
    }
    Ok(writing)
}

/// The error of a rename refused for `refusal`.
fn refused(refusal: Refusal) -> Error {
    Error::RenameRefused { refusal }
}

/// The half of `language` at `head`, the command's failure when it cannot be had.
fn had<T>(
    language: &'static Language,
    head: &Revision,
    half: Result<T, Unavailable>,
) -> Result<T, Error> {
    match needed(language.name, &head.typed, Without::NoWay, half)? {
        Ok(half) => Ok(half),
        Err(why) => Err(cannot_be_had(
            language.name,
            &head.typed,
            &why,
            Without::NoWay,
        )),
    }
}

/// The dependency half and the positions of `language` at HEAD, or why they cannot be
/// had, asked through the half that had HEAD's tables.
fn halves<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    head: &Revision,
    language: &'static Language,
) -> Result<(TreeDeps, TreePositions), Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let asked = HalfAsked {
        commit: &head.commit,
        language,
        args: &HALF,
        renames: None,
        leave_out: &[],
        reason: RunReason::Asked,
    };
    let deps = had(language, head, language_half(view, asking, asked)?)?;
    let positions = language_positions(view, asking, &head.commit, language, &HALF)?;
    Ok((deps, had(language, head, positions)?))
}

/// Refuses the rename when the indexer did not read the target's file, `target_path`, or
/// a stub is beside it; HEAD's files are listed between the two, for the second.
fn target_file_is_read<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    commit: &CommitId,
    config: &DepsConfig,
    positions: &TreePositions,
    target_path: &str,
) -> Result<(), Error> {
    read_by_the_indexer(&positions.not_covered, target_path).map_err(refused)?;
    let listing = view.repo.files_at(commit, &view.options.ignore)?;
    no_stub_beside(&listing.files, config, target_path).map_err(refused)
}

/// HEAD's bytes of each file of the dependency half, in its order.
fn sources_of<R: Repository>(repo: &R, deps: &TreeDeps) -> Result<Vec<Vec<u8>>, Error> {
    Ok(deps
        .files
        .iter()
        .map(|(_, blob)| repo.read_blob(blob))
        .collect::<Result<Vec<_>, _>>()?)
}

/// Each file of the dependency half parsed from `sources` within the file budget, as
/// `ready`, the half's language, parses it.
fn parsed<'s>(
    ready: &'static Ready,
    deps: &TreeDeps,
    sources: &'s [Vec<u8>],
    seconds: f64,
) -> Result<Vec<ParsedFile<'s>>, Error> {
    Ok(deps
        .files
        .iter()
        .zip(sources)
        .map(|((path, _), source)| {
            parse_file(ready, source, Budget::seconds(seconds))
                .map_err(|_| over_budget(path, seconds))
        })
        .collect::<Result<Vec<ParsedFile>, _>>()?)
}

/// The failure of a `target` that no table holds when a language with no indexer has a
/// file, as `users` gives it, from the definitions of those languages read from the
/// commit's files without the lineage store; `show`'s failure when they cannot be read.
fn without_indexer<R: Repository, N, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    commit: &CommitId,
    target: &str,
) -> Error {
    match no_indexer_defs(view, commit) {
        Ok(defs) => {
            let defs: Vec<(String, &str)> =
                defs.iter().map(|(a, n)| (a.clone(), n.as_str())).collect();
            no_indexer_failure(&defs, target)
        }
        // A grammar that cannot be had stops the command: it is never "names nothing".
        Err(HistoryError::NoGrammar(e)) => Error::NoGrammar(e),
        Err(_) => not_one(target, &[]),
    }
}

/// The address and name of each definition of the files at `commit` of the languages
/// with no indexer, each file read from its blob and analysed under the file budget, its
/// language made ready by the view's grammars when the file is read.
fn no_indexer_defs<R: Repository, N, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    commit: &CommitId,
) -> Result<Vec<(String, String)>, HistoryError> {
    let seconds = view.options.file_budget_seconds;
    let mut out = Vec::new();
    for (file, language) in language_files(view.repo, commit, view.options)?.files {
        if config_of(language).is_some() {
            continue;
        }
        let bytes = view.repo.read_blob(&file.blob)?;
        let ready = view.grammars.ready(language)?;
        let defs = analyze_within(ready, &bytes, Budget::seconds(seconds))
            .map_err(|_| over_budget(&file.path, seconds))?;
        for def in defs.defs {
            out.push((address(&file.path, &def.name), def.name));
        }
    }
    Ok(out)
}

/// Refuses the rename when a file that holds an edit differs from HEAD in the working
/// folder, as `read` holds it, or is missing from it, read as the working-folder step
/// reads it: a file held at HEAD's reading, or not read, for a syntax error differs. A
/// file the step does not read because it is a symbolic link, or is reached through one,
/// is named as such, asked of `on_disk`.
fn unchanged_in_folder(
    on_disk: &impl WorkingFolder,
    read: &Folder,
    edits: &[Edit],
) -> Result<(), Error> {
    let gone: BTreeMap<String, bool> = read
        .changes()
        .into_iter()
        .map(|c| (c.path, c.new.is_none()))
        .collect();
    let unread: BTreeSet<&String> = read.held.iter().chain(&read.broken).collect();
    let holding: BTreeSet<&String> = edits.iter().map(|e| &e.path).collect();
    let mut differ = Vec::new();
    let mut missing = Vec::new();
    let mut links = Vec::new();
    for path in holding {
        match (unread.contains(path), gone.get(path)) {
            (true, _) | (false, Some(false)) => differ.push(path.clone()),
            (false, Some(true)) if on_disk.link_on_the_way(path).is_some() => {
                links.push(path.clone())
            }
            (false, Some(true)) => missing.push(path.clone()),
            (false, None) => {}
        }
    }
    if differ.is_empty() && missing.is_empty() && links.is_empty() {
        return Ok(());
    }
    Err(refused(Refusal::Folder {
        differ,
        missing,
        links,
    }))
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At, FakeIndex};
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::disk_folder::DiskFolder;
    use crate::adapters::testing::{Bench, Heard, HeardClock, HeardDisk, HeardHalf};

    /// `a.py`'s `f`, used in its own file, imported by `pkg`, used as `a.f` in `b.py` and
    /// as `pkg.f` in `c.py`.
    const FILES: [(&str, &str); 4] = [
        (
            "a.py",
            "def f():\n    return 1\n\n\ndef g():\n    return f()\n",
        ),
        ("pkg/__init__.py", "from a import f\n"),
        ("b.py", "import a\n\n\ndef h():\n    return a.f()\n"),
        ("c.py", "import pkg\n\n\ndef k():\n    return pkg.f()\n"),
    ];

    /// What the indexer says of [`FILES`].
    fn index() -> FakeIndex {
        FakeIndex::new(for_path("a.py").unwrap(), &FILES)
            .refer(At("a.py", "f", 2), "a.py:f")
            .refer(At("pkg/__init__.py", "f", 1), "a.py:f")
            .refer(At("b.py", "f", 1), "a.py:f")
            .refer(At("c.py", "f", 1), "a.py:f")
    }

    /// What renaming `a.py:f` to `new` in a commit of [`FILES`] gives, `writing` or not,
    /// the indexer's run on the edited tree carrying HEAD's index through the rename to
    /// `start`; and the notes heard of the indexer's runs, the working folder, the clock
    /// and the checks' times, in order.
    fn renaming(new: &str, writing: Writing) -> (Result<Renamed, Error>, Vec<String>) {
        let (renamed, notes) = renaming_target("f", new, writing);
        let kept = ["run", "read_on", "now", "checks_timed", "write_all"];
        let notes = notes
            .into_iter()
            .filter(|note| kept.iter().any(|k| note.starts_with(k)))
            .collect();
        (renamed, notes)
    }

    /// What renaming `target` to `new` in a commit of [`FILES`] gives, as [`renaming`]
    /// says, and every note heard, in order.
    fn renaming_target(
        target: &str,
        new: &str,
        writing: Writing,
    ) -> (Result<Renamed, Error>, Vec<String>) {
        let repo = TestRepo::new();
        for (path, text) in FILES {
            repo.write(path, text);
        }
        repo.commit("head");
        let bench = Bench::new(repo);
        let head = Revision {
            typed: "HEAD".to_string(),
            commit: bench.env.repo.resolve("HEAD").unwrap(),
        };
        let heard = Heard::default();
        let paths: Vec<&str> = FILES.iter().map(|(path, _)| *path).collect();
        let edited = index().renamed(&["a.py:f"], "start").scip();
        let mut half = HeardHalf::new(&heard, Ok(index().scip()), &paths).edited(edited);
        let folder = HeardDisk {
            heard: &heard,
            disk: DiskFolder::new(&bench.env.repo, &bench.env.options, bench.env.grammars),
        };
        let request = Request {
            head,
            target,
            new,
            writing,
        };
        let clock = HeardClock::new(&heard);
        let renamed = rename(
            &bench.view(&heard),
            &mut half.asking(),
            &folder,
            &clock,
            &request,
        );
        (renamed, heard.notes())
    }

    /// The notes among `notes` of the dependency file and of the indexer's runs.
    fn of_the_file(notes: Vec<String>) -> Vec<String> {
        let kept = ["deps_", "run"];
        notes
            .into_iter()
            .filter(|note| kept.iter().any(|k| note.starts_with(k)))
            .collect()
    }

    /// The dependency file is closed once HEAD's tables are had, before the target is
    /// looked for, and opened again for the half and the positions; it stays open from
    /// then to the end, through the indexer's run on the edited tree.
    #[test]
    fn the_dependency_file_is_closed_between_the_tables_and_the_half() {
        let (renamed, notes) = renaming_target("f", "start", Writing::DryRun);
        renamed.unwrap();
        assert_eq!(
            of_the_file(notes),
            ["deps_opened", "run", "deps_closed", "deps_opened", "run"]
        );
    }

    /// A target that is not found is looked for with the dependency file closed: the
    /// search fails after the close, and the file is not opened again.
    #[test]
    fn a_target_not_found_is_looked_for_with_the_dependency_file_closed() {
        let (renamed, notes) = renaming_target("missing", "start", Writing::DryRun);
        assert!(matches!(renamed, Err(Error::NotOne { .. })));
        assert_eq!(of_the_file(notes), ["deps_opened", "run", "deps_closed"]);
    }

    /// A dry run reads the clock four times, around the read-back and around the second
    /// check, whose run of the indexer is between the last two, then says the times once,
    /// each its own span; it writes nothing.
    #[test]
    fn a_dry_run_reads_the_clock_four_times_and_says_the_times_once() {
        let (renamed, notes) = renaming("start", Writing::DryRun);
        let renamed = renamed.unwrap();
        assert_eq!(renamed.written, Writing::DryRun);
        assert_eq!(renamed.report.places, 5);
        let head = notes[1].clone();
        assert!(head.starts_with("read_on "), "{notes:?}");
        assert_eq!(
            notes,
            [
                "run",
                &head,
                "now",
                "now",
                "now",
                "run",
                "now",
                "checks_timed 3ms Some(7ms)"
            ]
        );
    }

    /// A read-back that fails reads the clock twice and says its time alone, then fails;
    /// the indexer does not run on the edited tree.
    #[test]
    fn a_read_back_that_fails_reads_the_clock_twice() {
        let (renamed, notes) = renaming("class", Writing::DryRun);
        let Err(Error::RenameChecksFailed { failures, .. }) = renamed else {
            panic!("the read-back fails");
        };
        assert_eq!(failures.len(), 1);
        let head = notes[1].clone();
        assert_eq!(notes, ["run", &head, "now", "now", "checks_timed 3ms None"]);
    }

    /// A rename that is no dry run writes the files that hold an edit after the times of
    /// the checks are said.
    #[test]
    fn a_rename_writes_its_files_after_the_times_are_said() {
        let (renamed, notes) = renaming("start", Writing::InTheFolder);
        assert_eq!(renamed.unwrap().written, Writing::InTheFolder);
        let head = notes[1].clone();
        assert_eq!(
            notes,
            [
                "run",
                &head,
                "now",
                "now",
                "now",
                "run",
                "now",
                "checks_timed 3ms Some(7ms)",
                "write_all a.py b.py c.py pkg/__init__.py"
            ]
        );
    }
}
