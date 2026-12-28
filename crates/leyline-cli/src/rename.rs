//! `leyline rename TARGET NEW` (structural rename design, decisions 1 to 8): the target
//! found among HEAD's definitions as `users` finds one, the family of a method, the
//! refusals, the edits taken from HEAD's index, the two checks of the edited text, the
//! three lists of what was not updated, and the write of the files that hold an edit,
//! all or none, once both checks pass. The one command that writes in the working
//! folder; nothing goes into the lineage store.

mod lists;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use sorcerer_leyline_deps::{
    Ask, DefId, DepsConfig, NotCovered, TreeDeps, TreePositions, Unavailable, config_of,
    edited_tree, without_ordinals,
};
use sorcerer_leyline_history::{CommitId, Error, Folder, language_files};
use sorcerer_leyline_lang::{
    Budget, Language, ParsedFile, address, analyze_within, by_name, parse_file,
};

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::DependencyHalf;
use crate::adapters::env::Env;
use crate::adapters::system_clock::SystemClock;
use crate::cli::failure::{Failure, checks_failed};
use crate::cli::rename as report;
use crate::cli::render::json;
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::tables::{Tables, find_with, no_indexer_failure};
use crate::domain::rename::bytes::{head_bytes, over_budget, within_the_limit};
use crate::domain::rename::check::{self, Check, CheckFailure, ReadBack};
use crate::domain::rename::edits::{self, Edit, Refusal, Tree};
use crate::domain::rename::lists::Renaming;
use crate::domain::rename::target::{no_stub_beside, read_by_the_indexer, sharing_the_address};
use crate::domain::reports::rename::{self, Report};
use crate::domain::target::not_one;
use crate::error::Error as LeylineError;
use crate::ports::clock::Clock;
use crate::ports::notes::{Notes, RunReason};
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::deps_half::{
    HalfAsked, StoredTable, cannot_be_had, language_half, language_positions, needed,
};
use crate::usecases::questions::tables::{TablesAsked, tables};
use lists::Sources;

/// The revision a rename reads.
const HEAD: &str = "HEAD";
/// How long one run of the indexer may take, in seconds: the questions' default.
const INDEXER_BUDGET: u64 = 600;

/// The error of a rename refused for `refusal`.
fn refused(refusal: Refusal) -> LeylineError {
    LeylineError::RenameRefused { refusal }
}

/// The half of `language` at HEAD, the command's failure when it cannot be had.
fn had<T>(language: &'static Language, half: Result<T, Unavailable>) -> Result<T, Failure> {
    match needed(language.name, HEAD, Without::NoWay, half)? {
        Ok(half) => Ok(half),
        Err(why) => Err(cannot_be_had(language.name, HEAD, &why, Without::NoWay).into()),
    }
}

/// The status of a rename whose three lists of what was not updated are empty.
const SETTLED: u8 = 0;
/// The status of a rename with an item in one of the three lists.
const LISTED: u8 = 3;

/// `rename TARGET NEW`: the edits renaming `target` to `new`, written in the working
/// folder unless `dry_run`, and the report, in JSON or in text, with its status: 0, or 3
/// when a list of what was not updated holds an item, whether or not the files were
/// written. A rename refused, a check failed or a write that did not happen is a
/// failure, status 1, with nothing written.
pub fn run(
    env: &Env,
    target: &str,
    new: &str,
    dry_run: bool,
    json_out: bool,
) -> Result<(String, u8), Failure> {
    let commit = env.repo.resolve(HEAD)?;
    let tables = head_tables(env, &commit)?;
    let found = find_with(&tables, target, &mut || {
        without_indexer(env, &commit, target)
    })?;
    let places = &tables.tables[found.table];
    let language =
        by_name(tables.languages[found.table]).expect("a table's language is registered");
    let config = config_of(language).expect("a table's language has an indexer");
    let def = &places.defs[found.def as usize];
    let target_address = without_ordinals(&def.address);
    let target_path = places.files[def.file as usize].path.clone();

    let mut file = env.dependency_half();
    let (deps, positions) = halves(env, &mut file, &commit, language)?;
    target_file_is_read(env, &commit, config, &positions.not_covered, &target_path)?;

    let seconds = env.options.file_budget_seconds;
    let sources = sources_of(env, &deps)?;
    let parsed = parsed(language, &deps, &sources, seconds)?;
    let tree = Tree::new(language, config, &deps, &parsed, &positions.positions)
        .map_err(|path| over_budget(&path, seconds))?;
    let ids = sharing_the_address(&deps, &target_address);
    let renamed = edits::edits(&tree, &ids, new).map_err(refused)?;
    let edits = renamed.edits;
    let folder = Folder::read(&env.repo, &commit, &env.options)?;
    let on_disk = DiskFolder::new(&env.repo, &env.options);
    unchanged_in_folder(&on_disk, &folder, &edits)?;

    let members = if renamed.family.is_empty() {
        &ids
    } else {
        &renamed.family
    };
    let head = head_bytes(&deps, &sources, &edits);
    let edited = check::apply(&head, &edits, &renamed.old, new);
    within_the_limit(&edited).map_err(refused)?;
    let timing = Timing {
        clock: &SystemClock,
        notes: &env.notes,
    };
    let read_as_changed = checked(
        env,
        &timing,
        &commit,
        &positions,
        &sources,
        &ReadBack {
            tree: &tree,
            edited: &edited,
            edits: &edits,
            renamed: members,
            old: &renamed.old,
            new,
            seconds,
        },
    )?;

    let lists = lists::lists(&Sources {
        env,
        commit: &commit,
        renaming: Renaming {
            tree: &tree,
            places,
            members,
            family: &renamed.family,
            edits: &edits,
            unedited: &renamed.unedited,
            old: &renamed.old,
        },
        not_covered: &positions.not_covered,
        folder: &folder,
        on_disk: &on_disk,
        new,
    })?;
    let mut answer = rename::dry_run(
        &tree,
        target_address,
        new,
        &renamed.family,
        &edits,
        lists,
        read_as_changed,
    );
    if !dry_run {
        on_disk
            .write_all(&head, &edited)
            .map_err(|failure| LeylineError::RenameNotWritten { failure })?;
        answer = answer.written();
    }
    answer_and_status(&answer, json_out, edits.len())
}

/// HEAD's tables, read as a question asked at HEAD reads them.
fn head_tables(env: &Env, commit: &CommitId) -> Result<Tables, Failure> {
    let asked = TablesAsked {
        stored: StoredTable::MayAnswer,
        indexer_budget: INDEXER_BUDGET,
    };
    let mut deps = env.dependency_half();
    Ok(tables(
        &env.view(),
        &mut deps.asking(),
        commit,
        HEAD,
        &asked,
    )?)
}

/// The dependency half and the positions of `language` at HEAD, or why they cannot be had.
fn halves(
    env: &Env,
    file: &mut DependencyHalf,
    commit: &CommitId,
    language: &'static Language,
) -> Result<(TreeDeps, TreePositions), Failure> {
    let args = DepsArgs {
        run: true,
        budget_seconds: INDEXER_BUDGET,
        errors_file: false,
    };
    let deps = had(
        language,
        language_half(
            &env.view(),
            &mut file.asking(),
            HalfAsked {
                commit,
                language,
                args: &args,
                renames: None,
                leave_out: &[],
                reason: RunReason::Asked,
            },
        )?,
    )?;
    let positions = had(
        language,
        language_positions(&env.view(), &mut file.asking(), commit, language, &args)?,
    )?;
    Ok((deps, positions))
}

/// Refuses the rename when the indexer did not read the target's file, `target_path`, or
/// a stub is beside it; HEAD's files are listed between the two, for the second.
fn target_file_is_read(
    env: &Env,
    commit: &CommitId,
    config: &DepsConfig,
    not_covered: &[NotCovered],
    target_path: &str,
) -> Result<(), Failure> {
    read_by_the_indexer(not_covered, target_path).map_err(refused)?;
    let listing = env.repo.files_at(commit, &env.options.ignore)?;
    Ok(no_stub_beside(&listing.files, config, target_path).map_err(refused)?)
}

/// HEAD's bytes of each file of the dependency half, in its order.
fn sources_of(env: &Env, deps: &TreeDeps) -> Result<Vec<Vec<u8>>, Failure> {
    Ok(deps
        .files
        .iter()
        .map(|(_, blob)| env.repo.read_blob(blob))
        .collect::<Result<Vec<_>, _>>()?)
}

/// Each file of the dependency half parsed from `sources` within the file budget.
fn parsed<'s>(
    language: &'static Language,
    deps: &TreeDeps,
    sources: &'s [Vec<u8>],
    seconds: f64,
) -> Result<Vec<ParsedFile<'s>>, Failure> {
    Ok(deps
        .files
        .iter()
        .zip(sources)
        .map(|((path, _), source)| {
            parse_file(language, source, Budget::seconds(seconds))
                .map_err(|_| over_budget(path, seconds))
        })
        .collect::<Result<Vec<ParsedFile>, _>>()?)
}

/// What rename's checks are timed with: the clock the time is read from, and the notes
/// that say how long they took.
struct Timing<'a, C, N> {
    clock: &'a C,
    notes: &'a N,
}

/// The two checks of the edited bytes: what the read-back reads as changed, or the failure.
/// How long each took is read and said through `timing`.
fn checked<C: Clock, N: Notes>(
    env: &Env,
    timing: &Timing<C, N>,
    commit: &CommitId,
    positions: &TreePositions,
    sources: &[Vec<u8>],
    r: &ReadBack,
) -> Result<Vec<String>, Failure> {
    let deps = r.tree.deps;
    let failed = |failures: Vec<CheckFailure>| {
        let lines = lines_named(env, commit, r, sources, &failures);
        checks_failed(&failures, &|path, byte| lines[&(path.to_string(), byte)])
    };

    // The read-back first; the indexer runs only when it passes. The time of each check
    // run goes to stderr, pass or fail, so that the answer of one request is the same
    // bytes each time.
    let started = timing.clock.now();
    let read = check::read_back(r)?;
    let read_back = timing.clock.now().duration_since(started);
    let read_as_changed = match read {
        Ok(read) => read,
        Err(failure) => {
            timing.notes.checks_timed(read_back, None);
            return Err(failed(vec![failure]));
        }
    };
    let started = timing.clock.now();
    let second = second_check(
        env,
        commit,
        r.tree.language,
        deps,
        positions,
        r.edited,
        r.edits,
        r.tree,
        r.renamed,
        (r.old, r.new),
    )?;
    let indexed_again = timing.clock.now().duration_since(started);
    timing.notes.checks_timed(read_back, Some(indexed_again));
    second.map_err(failed)?;
    Ok(read_as_changed)
}

/// The report, in JSON or in text, and the status it gives the rename.
fn answer_and_status(
    answer: &Report,
    json_out: bool,
    edits: usize,
) -> Result<(String, u8), Failure> {
    let status = if answer.a_list_is_not_empty() {
        LISTED
    } else {
        SETTLED
    };
    let out = if json_out {
        json(answer)?
    } else {
        report::text(answer, edits)
    };
    Ok((out, status))
}

/// The second check: the indexer run once on HEAD's tree with `edited` laid over, shown
/// the files HEAD's run was shown, then "indexed again" and "resolved again" both judged
/// from that one run; the failures of either or both. The places of files the engine
/// does not read where HEAD's index gives one of `members`, the definitions renamed, are
/// not compared: they are told as not updated. A run that cannot be had fails
/// the check with its reason.
#[allow(clippy::too_many_arguments)]
fn second_check(
    env: &Env,
    commit: &CommitId,
    language: &'static Language,
    deps: &TreeDeps,
    positions: &TreePositions,
    edited: &BTreeMap<String, Vec<u8>>,
    edits: &[Edit],
    tree: &Tree,
    members: &[DefId],
    (old, new): (&str, &str),
) -> Result<Result<(), Vec<CheckFailure>>, Failure> {
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(INDEXER_BUDGET),
        renames: None,
        find: &sorcerer_leyline_deps::find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let left_out: &[NotCovered] = &positions.not_covered;
    let run = edited_tree(
        &env.repo,
        &env.deps_dir(),
        commit,
        language,
        &env.options,
        &ask,
        edited,
        left_out,
    )?;
    let run = match run {
        Ok(run) => run,
        Err(why) => {
            return Ok(Err(vec![CheckFailure::because(
                Check::IndexedAgain,
                format!(
                    "the indexer's run on the edited tree failed: {}",
                    why.reason()
                ),
            )]));
        }
    };
    let failures: Vec<CheckFailure> = [
        check::indexed_again(
            positions,
            &run.positions,
            edits,
            old,
            new,
            &check::told(tree, members),
        ),
        check::resolved_again(deps, &run.graph, edits, old, new),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    Ok(if failures.is_empty() {
        Ok(())
    } else {
        Err(failures)
    })
}

/// The line, from 1, of each byte `failures` name, when their words are written: of the
/// edited bytes of a file that holds an edit, else of HEAD's bytes of a file the engine
/// reads, else of the file in HEAD's tree, read now.
fn lines_named(
    env: &Env,
    commit: &CommitId,
    r: &ReadBack,
    sources: &[Vec<u8>],
    failures: &[CheckFailure],
) -> BTreeMap<(String, usize), u32> {
    let deps = r.tree.deps;
    let mut lines = BTreeMap::new();
    for (path, byte) in failures.iter().flat_map(CheckFailure::bytes_named) {
        if lines.contains_key(&(path.to_string(), byte)) {
            continue;
        }
        let bytes = r.edited.get(path).or_else(|| {
            let file = deps.files.iter().position(|(p, _)| p == path)?;
            Some(&sources[file])
        });
        let line = match bytes {
            Some(bytes) => line_at(bytes, byte),
            None => line_in_tree(env, commit, path, byte),
        };
        lines.insert((path.to_string(), byte), line);
    }
    lines
}

/// The line, from 1, of `byte` of `bytes`.
fn line_at(bytes: &[u8], byte: usize) -> u32 {
    let before = &bytes[..byte.min(bytes.len())];
    before.iter().filter(|&&b| b == b'\n').count() as u32 + 1
}

/// The line, from 1, of `byte` of the file `path` of `commit`'s tree, a file the engine
/// does not read; 1 when the tree has no such file to be read.
fn line_in_tree(env: &Env, commit: &CommitId, path: &str, byte: usize) -> u32 {
    let listing = env.repo.files_at(commit, &env.options.ignore);
    let blob = listing
        .ok()
        .and_then(|l| l.files.into_iter().find(|f| f.path == path))
        .and_then(|f| env.repo.read_blob(&f.blob).ok());
    blob.map_or(1, |bytes| line_at(&bytes, byte))
}

/// The failure of a `target` that no table holds when a language with no indexer has a
/// file, as `users` gives it, from the definitions of those languages read from the
/// commit's files without the lineage store; `show`'s message when they cannot be read.
fn without_indexer(env: &Env, commit: &CommitId, target: &str) -> LeylineError {
    match no_indexer_defs(env, commit) {
        Ok(defs) => {
            let defs: Vec<(String, &str)> =
                defs.iter().map(|(a, n)| (a.clone(), n.as_str())).collect();
            no_indexer_failure(&defs, target)
        }
        Err(_) => not_one(target, &[]),
    }
}

/// The address and name of each definition of the files at `commit` of the languages
/// with no indexer, each file read from its blob and analysed under the file budget.
fn no_indexer_defs(env: &Env, commit: &CommitId) -> Result<Vec<(String, String)>, Error> {
    let seconds = env.options.file_budget_seconds;
    let mut out = Vec::new();
    for (file, language) in language_files(&env.repo, commit, &env.options)?.files {
        if config_of(language).is_some() {
            continue;
        }
        let bytes = env.repo.read_blob(&file.blob)?;
        let defs = analyze_within(language, &bytes, Budget::seconds(seconds)).map_err(|_| {
            Error::OverBudget {
                path: file.path.clone(),
                seconds,
            }
        })?;
        for def in defs.defs {
            out.push((address(&file.path, &def.name), def.name));
        }
    }
    Ok(out)
}

/// Refuses the rename when a file that holds an edit differs from HEAD in the working
/// folder `on_disk`, or is missing from it, read as the working-folder step reads it:
/// a file held at HEAD's reading, or not read, for a syntax error differs. A file the
/// step does not read because it is a symbolic link, or is reached through one, is named
/// as such.
fn unchanged_in_folder(
    on_disk: &impl WorkingFolder,
    folder: &Folder,
    edits: &[Edit],
) -> Result<(), Failure> {
    let gone: BTreeMap<String, bool> = folder
        .changes()
        .into_iter()
        .map(|c| (c.path, c.new.is_none()))
        .collect();
    let unread: BTreeSet<&String> = folder.held.iter().chain(&folder.broken).collect();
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
    })
    .into())
}
