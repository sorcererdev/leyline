//! `leyline rename TARGET NEW` (structural rename design, decisions 1 to 8): the target
//! found among HEAD's definitions as `users` finds one, the family of a method, the
//! refusals, the edits taken from HEAD's index, the two checks of the edited text, the
//! three lists of what was not updated, and the write of the files that hold an edit,
//! all or none, once both checks pass. The one command that writes in the working
//! folder; nothing goes into the lineage store.

pub(crate) mod family;
mod lists;
mod report;
mod write;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use sorcerer_leyline_deps::{
    Ask, DefId, DepsConfig, NotCovered, TreeDeps, TreePositions, Unavailable, config_of,
    edited_tree, without_ordinals,
};
use sorcerer_leyline_history::{CommitId, Error, Folder, MAX_FILE_BYTES, language_files};
use sorcerer_leyline_lang::{
    Budget, Language, ParsedFile, address, analyze_within, by_name, for_path, parse_file,
};

use crate::adapters::env::DependencyHalf;
use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::cli::render::{clean, json};
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::tables::{Tables, find_with, no_indexer_failure};
use crate::domain::rename::check::{self, Check, CheckFailure, ReadBack};
use crate::domain::rename::edits::{self, Edit, Refusal, Tree};
use crate::domain::target::not_one;
use crate::error::Error as LeylineError;
use crate::ports::notes::RunReason;
use crate::usecases::deps_half::{
    HalfAsked, StoredTable, cannot_be_had, language_half, language_positions, needed,
};
use crate::usecases::questions::tables::{TablesAsked, tables};
use lists::Sources;
use report::Report;

/// The revision a rename reads.
const HEAD: &str = "HEAD";
/// How long one run of the indexer may take, in seconds: the questions' default.
const INDEXER_BUDGET: u64 = 600;

/// The failure of a refused rename: status 1 and the refusal's message.
pub(crate) fn refused(refusal: Refusal) -> Failure {
    Failure {
        code: 1,
        message: refusal.message(),
    }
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
    target_file_is_read(env, &commit, config, &positions.not_covered, target_path)?;

    let seconds = env.options.file_budget_seconds;
    let sources = sources_of(env, &deps)?;
    let parsed = parsed(language, &deps, &sources, seconds)?;
    let tree = Tree::new(language, config, &deps, &parsed, &positions.positions)
        .map_err(|path| over_budget(&path, seconds))?;
    let ids = sharing_the_address(&deps, &target_address);
    let renamed = edits::edits(&tree, &ids, new).map_err(refused)?;
    let edits = renamed.edits;
    let folder = Folder::read(&env.repo, &commit, &env.options)?;
    let root = env.repo.work_dir().ok_or(Error::NoWorkingFolder)?;
    unchanged_in_folder(&root, &folder, &edits)?;

    let members = if renamed.family.is_empty() {
        &ids
    } else {
        &renamed.family
    };
    let head = head_bytes(&deps, &sources, &edits);
    let edited = check::apply(&head, &edits, &renamed.old, new);
    within_the_limit(&edited)?;
    let read_as_changed = checked(
        env,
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
        tree: &tree,
        places,
        not_covered: &positions.not_covered,
        members,
        family: &renamed.family,
        edits: &edits,
        unedited: &renamed.unedited,
        folder: &folder,
        old: &renamed.old,
        new,
    })?;
    let mut answer = report::dry_run(
        &tree,
        target_address,
        new,
        &renamed.family,
        &edits,
        lists,
        read_as_changed,
    );
    if !dry_run {
        write::write_all(&root, &head, &edited).map_err(|failure| Failure {
            code: 1,
            message: failure.message(),
        })?;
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

/// Refuses the rename when the indexer did not read the target's file or a stub is beside it.
fn target_file_is_read(
    env: &Env,
    commit: &CommitId,
    config: &DepsConfig,
    not_covered: &[NotCovered],
    target_path: String,
) -> Result<(), Failure> {
    if let Some(n) = not_covered.iter().find(|n| n.path == target_path) {
        return Err(refused(Refusal::NotCovered {
            path: n.path.clone(),
            why: n.why.clone(),
        }));
    }
    if let Some(stub) = stub_beside(env, commit, config, &target_path)? {
        return Err(refused(Refusal::Stub {
            stub,
            path: target_path,
        }));
    }
    Ok(())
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

/// The error of the file `path` read past the file budget of `seconds`.
pub(crate) fn over_budget(path: &str, seconds: f64) -> Error {
    Error::OverBudget {
        path: path.to_string(),
        seconds,
    }
}

/// Every definition of the graph that shares the target's address.
fn sharing_the_address(deps: &TreeDeps, target_address: &str) -> Vec<u32> {
    (0..deps.graph.defs.len() as u32)
        .filter(|&d| without_ordinals(&deps.graph.defs[d as usize].address) == target_address)
        .collect()
}

/// HEAD's bytes of each file that holds an edit, by path.
fn head_bytes(deps: &TreeDeps, sources: &[Vec<u8>], edits: &[Edit]) -> BTreeMap<String, Vec<u8>> {
    edits
        .iter()
        .map(|e| &e.path)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|path| {
            let file = deps.files.iter().position(|(p, _)| p == path);
            let file = file.expect("a file that holds an edit is read");
            (path.clone(), sources[file].clone())
        })
        .collect()
}

/// The two checks of the edited bytes: what the read-back reads as changed, or the failure.
fn checked(
    env: &Env,
    commit: &CommitId,
    positions: &TreePositions,
    sources: &[Vec<u8>],
    r: &ReadBack,
) -> Result<Vec<String>, Failure> {
    let deps = r.tree.deps;
    let line_of = |path: &str, byte: usize| -> u32 {
        let bytes = r.edited.get(path).or_else(|| {
            let file = deps.files.iter().position(|(p, _)| p == path)?;
            Some(&sources[file])
        });
        match bytes {
            Some(bytes) => line_at(bytes, byte),
            None => line_in_tree(env, commit, path, byte),
        }
    };
    let failed = |failures: Vec<CheckFailure>| Failure {
        code: 1,
        message: failures
            .iter()
            .map(|f| f.message(&line_of))
            .collect::<Vec<_>>()
            .join("\n"),
    };

    // The read-back first; the indexer runs only when it passes. The time of each check
    // run goes to stderr, pass or fail, so that the answer of one request is the same
    // bytes each time.
    let started = Instant::now();
    let read = check::read_back(r)?;
    let read_back = started.elapsed().as_secs_f64();
    let read_as_changed = match read {
        Ok(read) => read,
        Err(failure) => {
            eprintln!("checks: read back {read_back:.3} s");
            return Err(failed(vec![failure]));
        }
    };
    let started = Instant::now();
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
    let indexed_again = started.elapsed().as_secs_f64();
    eprintln!("checks: read back {read_back:.3} s, indexed again {indexed_again:.3} s");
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

/// Refuses the rename when the edited bytes take a file past the size limit the engine
/// applies to a file it reads: a commit of that text would not be read, so no check of
/// it would mean anything. The first such file, by path, is named.
fn within_the_limit(edited: &BTreeMap<String, Vec<u8>>) -> Result<(), Failure> {
    match edited
        .iter()
        .find(|(_, bytes)| bytes.len() as u64 > MAX_FILE_BYTES)
    {
        Some((path, bytes)) => Err(Failure {
            code: 1,
            message: format!(
                "leyline: renaming makes {} {} bytes long, over the size limit of \
                 {MAX_FILE_BYTES} bytes on a file the engine reads: a commit of it would \
                 not be read",
                clean(path),
                bytes.len()
            ),
        }),
        None => Ok(()),
    }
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

/// The path of a stub beside `path` at `commit`: a file of the tree with the same path
/// but for its extension, that the indexer is shown and that the engine does not read.
fn stub_beside(
    env: &Env,
    commit: &CommitId,
    config: &DepsConfig,
    path: &str,
) -> Result<Option<String>, Failure> {
    let shown = config.export_set();
    let listing = env.repo.files_at(commit, &env.options.ignore)?;
    Ok(listing
        .files
        .into_iter()
        .map(|f| f.path)
        .find(|p| p != path && stem(p) == stem(path) && shown.is_match(p) && for_path(p).is_none()))
}

/// `path` without the extension of its last component, if it has one.
fn stem(path: &str) -> &str {
    let name = path.rfind('/').map_or(0, |i| i + 1);
    match path[name..].rfind('.') {
        Some(dot) if dot > 0 => &path[..name + dot],
        _ => path,
    }
}

/// Refuses the rename when a file that holds an edit differs from HEAD in the working
/// folder under `root`, or is missing from it, read as the working-folder step reads it:
/// a file held at HEAD's reading, or not read, for a syntax error differs. A file the
/// step does not read because it is a symbolic link, or is reached through one, is named
/// as such.
fn unchanged_in_folder(root: &Path, folder: &Folder, edits: &[Edit]) -> Result<(), Failure> {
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
            (false, Some(true)) if write::link_on_the_way(root, path).is_some() => {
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
