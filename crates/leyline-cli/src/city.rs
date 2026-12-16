//! `leyline city`: the description of what changed between two revisions, and the page
//! that carries it. It computes no change of its own: the items and the definitions are
//! what `changed` finds.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use sorcerer_leyline_city as city;
use sorcerer_leyline_history::DefAt;
use sorcerer_leyline_lang::{address, parse_address};

use crate::defs::within;
use crate::history_questions::changed_between;
use crate::render::{clean, json};
use crate::{Env, Failure};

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
            }
        })
        .collect()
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

/// `leyline city A B [PATH] [--out DIR] [--json]`.
pub fn run(
    env: &mut Env,
    a: &str,
    b: &str,
    path: Option<&str>,
    out: Option<&Path>,
    as_json: bool,
) -> Result<String, Failure> {
    let found = changed_between(env, a, b, path)?;
    let under = found.answer.within.clone();
    let items: Vec<city::Item> = found
        .answer
        .answer
        .iter()
        .map(|i| city::Item {
            address: i.address.clone(),
            from: i.from.clone(),
            kind: i.kind.clone(),
            change: i.change.to_string(),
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
    let input = city::Input {
        from: env.shown(&found.from),
        to: env.shown(&found.to),
        within: under,
        a: defs_of(&found.defs_a),
        b: defs_of(&found.defs_b),
        carried,
        files: found.files + outside.len() as u32,
        files_not_read: found.answer.files_not_read,
        folder: env.folder_keys().map(|k| city::Folder {
            base: k.base,
            held: k.held,
            broken: k.broken,
        }),
        items,
        reach: None,
    };
    let description = city::describe(&input);
    let text = json(&description)?;
    if as_json {
        return Ok(text);
    }
    let page = city::page(&description);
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
    write_file(&data, &text)?;
    Ok(format!(
        "wrote {}\nwrote {}\n",
        clean(&html.display().to_string()),
        clean(&data.display().to_string())
    ))
}
