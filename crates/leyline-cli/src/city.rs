//! `leyline city`: the description of what changed between two revisions, and the page
//! that carries it. It computes no change of its own: the items and the definitions are
//! what `changed` finds.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use sorcerer_leyline_city as city;
use sorcerer_leyline_history::{BlobId, DefAt};
use sorcerer_leyline_lang::{address, parse_address};
use sorcerer_leyline_store::SqliteStore;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::Env;
use crate::cli::changed::asked;
use crate::cli::diff::language_entries;
use crate::cli::failure::Failure;
use crate::cli::render::{DepLanguageJson, clean, json};
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::file_not_covered::FileNotCovered;
use crate::domain::paths::within;
use crate::domain::reports::changed::Changed;
use crate::domain::reports::diff::Half;
use crate::domain::revision::Revision;
use crate::usecases::changed::changed;
use crate::usecases::diff::{self, Strict, found};

/// The directory the files go to when `--out` names none, beside the store file.
const DEFAULT_DIR: &str = "city";

/// The definitions of one end, as the city takes them.
fn defs_of(defs: &[DefAt]) -> Vec<city::Def> {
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
            city::Def {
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

/// How the reach was found, between two commits.
const MEANING: &str = "meaning";
/// How the reach was found, from HEAD to the working folder.
const USES_AT_HEAD: &str = "uses_at_head";

/// A language's entry of the dependency half, as the city takes it.
fn reach_language(entry: DepLanguageJson, at_folder: bool) -> city::ReachLanguage {
    // At the folder, the files HEAD's indexer was not shown.
    let files: Option<Vec<FileNotCovered>> = if at_folder {
        entry.files_not_covered_from
    } else {
        entry.files_not_covered
    };
    city::ReachLanguage {
        language: entry.language,
        status: entry.status,
        reason: entry.reason,
        names: entry.names,
        unresolved: entry.unresolved,
        not_covered: files
            .unwrap_or_default()
            .into_iter()
            .map(|f| f.path)
            .collect(),
    }
}

/// What the dependency half found, as the city takes it: the causes and the lists as
/// `diff` writes them.
fn reach_of(half: Half) -> city::Reach {
    let addresses = |list: Vec<sorcerer_leyline_deps::Affected>| -> Vec<String> {
        list.into_iter().map(|a| a.address).collect()
    };
    let users = |list: Vec<sorcerer_leyline_deps::Affected>| -> Vec<city::User> {
        list.into_iter()
            .map(|a| city::User {
                address: a.address,
                direct: a.direct,
            })
            .collect()
    };
    let languages = language_entries(&half);
    match half {
        Half::NotAsked { .. } | Half::Commits { .. } => {
            let through = match half {
                Half::Commits { through, .. } => through,
                _ => None,
            };
            let (causes, unattributed) = match through {
                Some(through) => (through.causes, through.unattributed),
                None => (Vec::new(), Vec::new()),
            };
            city::Reach {
                basis: MEANING.to_string(),
                causes: causes
                    .into_iter()
                    .map(|c| (c.cause, users(c.definitions)))
                    .collect(),
                unattributed: addresses(unattributed),
                cannot_speak_for: Vec::new(),
                languages: languages
                    .into_iter()
                    .map(|entry| reach_language(entry, false))
                    .collect(),
                inputs_changed: Vec::new(),
            }
        }
        Half::Folder(folder) => {
            let (causes, unattributed, cannot_speak_for) = match folder.through {
                Some(through) => (
                    through.causes,
                    through.unattributed,
                    through.cannot_speak_for,
                ),
                None => (Vec::new(), Vec::new(), Vec::new()),
            };
            city::Reach {
                basis: USES_AT_HEAD.to_string(),
                causes: causes
                    .into_iter()
                    .map(|c| (c.cause, users(c.definitions)))
                    .collect(),
                unattributed: addresses(unattributed),
                cannot_speak_for,
                languages: languages
                    .into_iter()
                    .map(|entry| reach_language(entry, true))
                    .collect(),
                inputs_changed: folder.inputs_changed,
            }
        }
    }
}

/// What the dependency half of the change found, from `store`, which `changed` read: a
/// half that cannot be had fails, pointing at leaving out `--deps`, at the working folder
/// too.
fn found_for(
    env: &Env,
    store: &SqliteStore,
    changed: &Changed,
    [a, b]: [&str; 2],
    args: &DepsArgs,
) -> Result<Half, Failure> {
    let request = diff::Request {
        from: Revision {
            commit: changed.from.clone(),
            typed: a.to_string(),
        },
        to: Revision {
            commit: changed.to.clone(),
            typed: b.to_string(),
        },
        deps: Some(args),
        without: Without::LeaveOutDeps,
        strict: Strict::Fail,
    };
    let mut half = env.dependency_half();
    let folder = DiskFolder::new(&env.repo, &env.options);
    let view = env.view();
    Ok(found(
        &view,
        &mut half.asking(),
        store,
        &folder,
        &request,
        &changed.diff,
    )?)
}

/// Writes `bytes` to `path` under a temporary name beside it, then renames it onto
/// `path`, so that a file is never seen half written.
fn write_file(path: &Path, bytes: &str) -> Result<(), Failure> {
    let fail = |e: std::io::Error| {
        Failure::error(format!(
            "cannot write {}: {e}",
            clean(&path.display().to_string())
        ))
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let temporary = path.with_file_name(format!(
        ".{}.{}.tmp",
        name.unwrap_or_default(),
        std::process::id()
    ));
    let done = std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, path));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&temporary);
        return Err(fail(e));
    }
    Ok(())
}

/// The bytes of each file whose code is carried, at each end: the blob of a definition of
/// the file at that end, read once. At the working folder these are the bytes the engine
/// read, and for a held file its last commit's.
fn sources_of(env: &Env, input: &city::Input, found: &Changed) -> Result<city::Sources, Failure> {
    let read = |defs: &[DefAt], paths: BTreeSet<String>| {
        let blobs: HashMap<&str, &BlobId> =
            defs.iter().map(|d| (d.path.as_str(), &d.blob)).collect();
        paths
            .into_iter()
            .map(|path| {
                let blob = blobs
                    .get(path.as_str())
                    .expect("a file the code needs is a file of that end's definitions");
                Ok((path, env.repo.read_blob(blob)?))
            })
            .collect::<Result<BTreeMap<String, Vec<u8>>, Failure>>()
    };
    let paths = city::code_paths(input);
    Ok(city::Sources {
        a: read(&found.defs_a, paths.a)?,
        b: read(&found.defs_b, paths.b)?,
    })
}

/// Writes the page and its description in `out`, or in `city` beside the store file, and
/// says where.
fn write_both(
    env: &Env,
    out: Option<&Path>,
    description: &city::Description,
    text: &str,
) -> Result<String, Failure> {
    let page = city::page(description);
    let dir: PathBuf = match out {
        Some(dir) => dir.to_path_buf(),
        None => match env.store_path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.join(DEFAULT_DIR),
            _ => PathBuf::from(DEFAULT_DIR),
        },
    };
    std::fs::create_dir_all(&dir).map_err(|e| {
        Failure::error(format!(
            "cannot create {}: {e}",
            clean(&dir.display().to_string())
        ))
    })?;
    let (html, data) = (dir.join("city.html"), dir.join("city.json"));
    write_file(&html, &page)?;
    write_file(&data, text)?;
    Ok(format!(
        "wrote {}\nwrote {}\n",
        clean(&html.display().to_string()),
        clean(&data.display().to_string())
    ))
}

/// What the command line asks of `city`, but for the two revisions.
pub struct Wanted<'a> {
    pub path: Option<&'a str>,
    pub out: Option<&'a Path>,
    pub as_json: bool,
    pub deps: Option<&'a DepsArgs>,
    /// The most bytes of line text the code may hold; `None`: the code is left out
    /// (`--no-code`).
    pub code_limit: Option<u64>,
}

/// `leyline city A B [PATH] [--out DIR] [--json] [--deps] [--no-code | --code-limit
/// BYTES]`. With `deps`, what uses what changed is asked as `diff` asks it, and a half
/// that cannot be had fails the command before anything is written. So does code over
/// the limit.
pub fn run(env: &mut Env, a: &str, b: &str, wanted: &Wanted) -> Result<String, Failure> {
    let (path, deps) = (wanted.path, wanted.deps);
    if deps.is_some() {
        // Before the store or an indexer is asked anything.
        Env::refuse_worktree(a)?;
        let from = env.resolve(a)?;
        env.resolve(b)?;
        if env.repo.folder().is_some_and(|folder| folder.base != from) {
            return Err(Failure::error(
                "--deps at the working folder is answered only from HEAD",
            ));
        }
    }
    let request = asked(env, a, b, path)?;
    let mut store = env.open_store()?;
    let found = changed(&mut env.reading(&mut store), &request)?;
    let reach = match deps {
        Some(args) => Some(reach_of(found_for(env, &store, &found, [a, b], args)?)),
        None => None,
    };
    let under = found.under.clone();
    let items: Vec<city::Item> = found
        .items
        .iter()
        .map(|i| city::Item {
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
    let mut input = city::Input {
        from: env.shown(&found.from),
        to: env.shown(&found.to),
        from_given: a.to_string(),
        to_given: b.to_string(),
        within: under,
        a: defs_of(&found.defs_a),
        b: defs_of(&found.defs_b),
        carried,
        files: found.files + outside.len() as u32,
        files_not_read: found.unread,
        folder: env.folder_keys().map(|k| city::Folder {
            base: k.base,
            held: k.held,
            broken: k.broken,
        }),
        items,
        reach,
        sources: None,
    };
    if wanted.code_limit.is_some() {
        input.sources = Some(sources_of(env, &input, &found)?);
    }
    let description = city::describe(&input);
    if let Some(limit) = wanted.code_limit {
        let size = city::code_bytes(&description);
        if size > limit {
            return Err(Failure::error(format!(
                "the code of this change is {size} bytes, over the limit of {limit}: --code-limit BYTES allows more, --no-code leaves the code out"
            )));
        }
    }
    let text = json(&description)?;
    if wanted.as_json {
        return Ok(text);
    }
    write_both(env, wanted.out, &description, &text)
}
