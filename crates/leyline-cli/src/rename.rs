//! `leyline rename TARGET NEW` (structural rename design, decisions 1 to 5): the target
//! found among HEAD's definitions as `users` finds one, the family of a method, the
//! refusals, and the edits taken from HEAD's index. This build gives the dry run alone: nothing is written
//! in the working folder, and nothing goes into the lineage store.

mod edits;
mod family;

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sorcerer_leyline_deps::{DefId, DepsConfig, Unavailable, config_of, without_ordinals};
use sorcerer_leyline_history::{CommitId, Error, Folder, language_files};
use sorcerer_leyline_lang::{
    Budget, Language, ParsedFile, address, analyze_within, by_name, for_path, parse_file,
};

use crate::deps::{
    DepsArgs, DepsFile, Without, cannot_be_had, language_half, language_positions, needed,
};
use crate::question::{Asked, find_with, no_indexer_failure, tables};
use crate::render::{clean, json};
use crate::show::not_one;
use crate::{Env, Failure};
use edits::{Edit, EditKind, Refusal, Tree};

/// The revision a rename reads.
const HEAD: &str = "HEAD";
/// How long one run of the indexer may take, in seconds: the questions' default.
const INDEXER_BUDGET: u64 = 600;

/// The failure of `rename` without `--dry-run`, until the command writes.
pub fn writes_nothing_yet() -> Failure {
    Failure {
        code: 1,
        message: "leyline: rename writes nothing yet: pass --dry-run".to_string(),
    }
}

/// The failure of a refused rename: status 1 and the refusal's message.
fn refused(refusal: Refusal) -> Failure {
    Failure {
        code: 1,
        message: refusal.message(),
    }
}

/// The half of `language` at HEAD, the command's failure when it cannot be had.
fn had<T>(language: &'static Language, half: Result<T, Unavailable>) -> Result<T, Failure> {
    match needed(language.name, HEAD, Without::NoWay, half)? {
        Ok(half) => Ok(half),
        Err(why) => Err(cannot_be_had(language.name, HEAD, &why, Without::NoWay)),
    }
}

/// What the dry run says, in this order.
#[derive(Serialize)]
struct DryRun {
    /// The target's address, without ordinals.
    target: String,
    new: String,
    /// The address of each member of the target's family, sorted; empty when the target
    /// is no method.
    family: Vec<String>,
    /// One item per definition that holds an edit, by address.
    edits: Vec<Held>,
    /// Each file that holds an edit, by path.
    files: Vec<InFile>,
    /// Each export-list entry that is an edit, by path then line.
    exports: Vec<ExportAt>,
    /// Whether anything was written: never, in a dry run.
    written: bool,
}

/// A definition that holds edits, and how many.
#[derive(Serialize)]
struct Held {
    address: String,
    places: u32,
}

/// A file that holds edits, and how many.
#[derive(Serialize)]
struct InFile {
    path: String,
    places: u32,
}

/// An export-list entry that is an edit: its file and its line, from 1.
#[derive(Serialize)]
struct ExportAt {
    path: String,
    line: u32,
}

/// `rename TARGET NEW --dry-run`: the edits renaming `target` to `new` would make, in
/// JSON or in text; status 1 when the rename is refused.
pub fn run(env: &Env, target: &str, new: &str, json_out: bool) -> Result<String, Failure> {
    let commit = env.repo.resolve(HEAD)?;
    let asked = Asked {
        at: HEAD.to_string(),
        json: json_out,
        all: false,
        remainder: false,
        fresh: false,
        indexer_budget: INDEXER_BUDGET,
    };
    let tables = tables(env, &commit, HEAD, &asked)?;
    let found = find_with(&tables, target, &|| without_indexer(env, &commit, target))?;
    let places = &tables.tables[found.table];
    let language =
        by_name(tables.languages[found.table]).expect("a table's language is registered");
    let config = config_of(language).expect("a table's language has an indexer");
    let def = &places.defs[found.def as usize];
    let target_address = without_ordinals(&def.address);
    let target_path = places.files[def.file as usize].path.clone();

    let args = DepsArgs {
        run: true,
        budget_seconds: INDEXER_BUDGET,
        errors_file: false,
    };
    let mut file = DepsFile::new(env);
    let deps = had(
        language,
        language_half(env, &mut file, &commit, language, &args, None, &[], None)?,
    )?;
    let positions = had(
        language,
        language_positions(env, &mut file, &commit, language, &args)?,
    )?;
    if let Some(n) = positions.not_covered.iter().find(|n| n.path == target_path) {
        return Err(refused(Refusal::NotCovered {
            path: n.path.clone(),
            why: n.why.clone(),
        }));
    }
    if let Some(stub) = stub_beside(env, &commit, config, &target_path)? {
        return Err(refused(Refusal::Stub {
            stub,
            path: target_path,
        }));
    }

    let seconds = env.options.file_budget_seconds;
    let over = |path: &str| Error::OverBudget {
        path: path.to_string(),
        seconds,
    };
    let sources = deps
        .files
        .iter()
        .map(|(_, blob)| env.repo.read_blob(blob))
        .collect::<Result<Vec<_>, _>>()?;
    let parsed = deps
        .files
        .iter()
        .zip(&sources)
        .map(|((path, _), source)| {
            parse_file(language, source, Budget::seconds(seconds)).map_err(|_| over(path))
        })
        .collect::<Result<Vec<ParsedFile>, _>>()?;
    let tree = Tree::new(language, config, &deps, &parsed, &positions.positions)
        .map_err(|path| over(&path))?;
    // Every definition of the graph that shares the target's address.
    let ids: Vec<u32> = (0..deps.graph.defs.len() as u32)
        .filter(|&d| without_ordinals(&deps.graph.defs[d as usize].address) == target_address)
        .collect();
    let renamed = edits::edits(&tree, &ids, new).map_err(refused)?;
    let edits = renamed.edits;
    unchanged_in_folder(env, &commit, &edits)?;

    let answer = dry_run(&tree, target_address, new, &renamed.family, &edits);
    if json_out {
        return Ok(json(&answer)?);
    }
    Ok(text(&answer, edits.len()))
}

/// The failure of a `target` that no table holds when a language with no indexer has a
/// file, as `users` gives it, from the definitions of those languages read from the
/// commit's files without the lineage store; `show`'s message when they cannot be read.
fn without_indexer(env: &Env, commit: &CommitId, target: &str) -> Failure {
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
/// folder, or is missing from it, read as the working-folder step reads it: a file held
/// at HEAD's reading, or not read, for a syntax error differs.
fn unchanged_in_folder(env: &Env, commit: &CommitId, edits: &[Edit]) -> Result<(), Failure> {
    let folder = Folder::read(&env.repo, commit, &env.options)?;
    let gone: BTreeMap<String, bool> = folder
        .changes()
        .into_iter()
        .map(|c| (c.path, c.new.is_none()))
        .collect();
    let unread: BTreeSet<&String> = folder.held.iter().chain(&folder.broken).collect();
    let holding: BTreeSet<&String> = edits.iter().map(|e| &e.path).collect();
    let mut differ = Vec::new();
    let mut missing = Vec::new();
    for path in holding {
        match (unread.contains(path), gone.get(path)) {
            (true, _) | (false, Some(false)) => differ.push(path.clone()),
            (false, Some(true)) => missing.push(path.clone()),
            (false, None) => {}
        }
    }
    if differ.is_empty() && missing.is_empty() {
        return Ok(());
    }
    Err(refused(Refusal::Folder { differ, missing }))
}

/// What the dry run of `edits` says. An edit belongs to the innermost definition that
/// holds it; one at a module's top level that no definition holds, to the module.
fn dry_run(tree: &Tree, target: String, new: &str, family: &[DefId], edits: &[Edit]) -> DryRun {
    let file_of: BTreeMap<&str, usize> = tree
        .deps
        .files
        .iter()
        .enumerate()
        .map(|(i, (path, _))| (path.as_str(), i))
        .collect();
    let mut held: BTreeMap<String, u32> = BTreeMap::new();
    let mut files: BTreeMap<&str, u32> = BTreeMap::new();
    let mut exports = Vec::new();
    for edit in edits {
        let file = file_of[edit.path.as_str()];
        let parsed = &tree.parsed[file];
        let owner = parsed.owner_of(edit.range.start).unwrap_or(0);
        let name = &parsed.defs().defs[owner].name;
        *held
            .entry(without_ordinals(&address(&edit.path, name)))
            .or_default() += 1;
        *files.entry(&edit.path).or_default() += 1;
        if edit.kind == EditKind::Export {
            let before = &parsed.source()[..edit.range.start];
            exports.push(ExportAt {
                path: edit.path.clone(),
                line: before.iter().filter(|&&b| b == b'\n').count() as u32 + 1,
            });
        }
    }
    let members: BTreeSet<String> = family
        .iter()
        .map(|&d| without_ordinals(&tree.deps.graph.defs[d as usize].address))
        .collect();
    DryRun {
        target,
        new: new.to_string(),
        family: members.into_iter().collect(),
        edits: held
            .into_iter()
            .map(|(address, places)| Held { address, places })
            .collect(),
        files: files
            .into_iter()
            .map(|(path, places)| InFile {
                path: path.to_string(),
                places,
            })
            .collect(),
        exports,
        written: false,
    }
}

/// The dry run in text: the members of the family, when there are any; each definition
/// that holds edits with how many; the files; the export-list entries, when there are
/// any; then a line that says what would be done.
fn text(answer: &DryRun, places: usize) -> String {
    let mut out = String::new();
    if !answer.family.is_empty() {
        out.push_str("family:\n");
        for member in &answer.family {
            out.push_str(&format!("  {}\n", clean(member)));
        }
    }
    for held in &answer.edits {
        out.push_str(&format!("{}  {}\n", clean(&held.address), held.places));
    }
    out.push_str("files:\n");
    for file in &answer.files {
        out.push_str(&format!("  {}  {}\n", clean(&file.path), file.places));
    }
    if !answer.exports.is_empty() {
        out.push_str("exports:\n");
        for entry in &answer.exports {
            out.push_str(&format!("  {}:{}\n", clean(&entry.path), entry.line));
        }
    }
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    out.push_str(&format!(
        "dry run: {} to {}, {} in {}; nothing written\n",
        clean(&answer.target),
        clean(&answer.new),
        plural(places, "place", "places"),
        plural(answer.files.len(), "file", "files"),
    ));
    out
}
