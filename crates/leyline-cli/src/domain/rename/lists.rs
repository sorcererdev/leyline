//! What a rename's three lists of what was not updated hold, and the rules that fill
//! them from the values given.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sorcerer_leyline_deps::domain::lists::{target, users, without_ordinals};
use sorcerer_leyline_deps::domain::positions::{Place, Positions, What};
use sorcerer_leyline_history::domain::options::MAX_FILE_BYTES;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::members::own_name;
use sorcerer_leyline_lang::domain::parsed::ParsedFile;

use crate::cli::failure::Failure;
use crate::domain::questions::worktree::whole_words;
use crate::domain::rename::edits::{EditKind, Left, Unedited};
use crate::rename::lists::Sources;

/// The reason of an occurrence of the target in the index that is not an edit.
pub(crate) const ANOTHER_TEXT: &str = "the index gives the target here, under another text";
/// The reason of an occurrence of the target in the index, spelled as the old name, that
/// the engine's graph settles on another definition.
pub(crate) const ANOTHER_DEFINITION: &str =
    "the index gives the target here; the engine reads another definition";
/// The reason of a method of the files read whose own name is the old name of a method
/// renamed, and that is not in its family: a call on a value that may be of either class
/// is edited as the indexer attributes it, and the other class keeps the old name.
pub(crate) const OUTSIDE_THE_FAMILY: &str = "a method of this name outside the family";
/// The reason of a name of the working folder's uncommitted work.
pub(crate) const NOT_COMMITTED: &str = "not committed";
/// The reason of a file of the working folder that a syntax error keeps from being read.
pub(crate) const NOT_PARSED: &str = "not committed, and not parsed for a syntax error";
/// The reason of a file the engine does not read where the index has the target.
pub(crate) const STUB: &str = "an occurrence of the target, in a file that is not read";
/// The reason of a file of the language the engine's ignore set leaves out.
pub(crate) const IGNORED: &str = "ignored";
/// The reason of a file of the language left out of the listing otherwise.
pub(crate) const NOT_LISTED: &str = "a symbolic link, or a path that is not UTF-8";

/// A place that writes the old name and that was not updated; in uncommitted work, one
/// that writes the old name or the new one.
#[derive(Serialize, Clone, PartialEq, Eq)]
pub(crate) struct NotSettled {
    pub(crate) path: String,
    /// From 1; none for a file listed whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) line: Option<u32>,
    /// The address, without ordinals, of the definition that holds the place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) definition: Option<String>,
    pub(crate) text: String,
    pub(crate) reason: String,
}

/// A line that holds the old name as a whole word that is no identifier.
#[derive(Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Mention {
    pub(crate) path: String,
    /// From 1.
    pub(crate) line: u32,
}

/// A file that was not read, and why.
#[derive(Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NotRead {
    pub(crate) path: String,
    pub(crate) reason: String,
}

/// The three lists, each sorted by path, then line, then text, each item once.
pub(crate) struct Lists {
    pub(crate) not_settled: Vec<NotSettled>,
    pub(crate) mentions: Vec<Mention>,
    pub(crate) files_not_read: Vec<NotRead>,
}

/// The reason of a file over the size limit.
pub(crate) fn over_the_limit() -> String {
    format!("over the size limit of {MAX_FILE_BYTES} bytes")
}

/// Where `bytes` holds `word` as a whole word ([`whole_words`]): each run of valid UTF-8
/// is searched as it is, so each hit is the byte of the file at which it starts. A byte
/// that is not UTF-8 continues no identifier.
pub(crate) fn hits(bytes: &[u8], word: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut offset = 0;
    for chunk in bytes.utf8_chunks() {
        let valid = chunk.valid();
        out.extend(whole_words(valid, word).map(|at| offset + at));
        offset += valid.len() + chunk.invalid().len();
    }
    out
}

/// The starts of the lines of a text, to give the line of a byte.
pub(crate) struct Lines(Vec<usize>);

impl Lines {
    pub(crate) fn new(bytes: &[u8]) -> Lines {
        let mut starts = vec![0];
        starts.extend(
            bytes
                .iter()
                .enumerate()
                .filter(|&(_, &b)| b == b'\n')
                .map(|(i, _)| i + 1),
        );
        Lines(starts)
    }

    /// The line, from 1, of the byte `at`.
    pub(crate) fn at(&self, at: usize) -> u32 {
        self.0.partition_point(|&start| start <= at) as u32
    }
}

/// The address, without ordinals, of the innermost definition of `file`, at `path`,
/// whose nodes hold the byte `at`; the module's when no other does.
pub(crate) fn holder(file: &ParsedFile, path: &str, at: usize) -> String {
    let owner = file.owner_of(at).unwrap_or(0);
    without_ordinals(&address(path, &file.defs().defs[owner].name))
}

/// At HEAD, the places `users` gives as not settled for each member, except those that
/// hold an edit, each with its reason; then each place of `from.unedited` not among them, under its own text. A
/// member the table of names lacks is an internal fault: the list would leave out what
/// it was not asked of.
pub(crate) fn not_settled(from: &Sources) -> Result<Vec<NotSettled>, Failure> {
    let places = from.places;
    let mut seen: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut out = Vec::new();
    let everywhere = |_: &str| true;
    for &member in from.members {
        let graph_address = &from.tree.deps.graph.defs[member as usize].address;
        let Some(id) = places.id(graph_address) else {
            return Err(Failure::error(format!(
                "the table of names has no definition {graph_address}, a definition renamed"
            )));
        };
        for u in users(places, &target(places, id), &everywhere).remainder {
            let name = &places.names[u.name as usize];
            let path = places.file_of(name).path.clone();
            // A place that holds an edit was updated, whatever `users` could say of it.
            let start = name.start as usize;
            if from
                .edits
                .iter()
                .any(|e| e.path == path && e.range.start == start)
            {
                continue;
            }
            if !seen.insert((path.clone(), name.start as usize)) {
                continue;
            }
            out.push(NotSettled {
                path,
                line: Some(name.line),
                definition: Some(without_ordinals(&places.defs[name.def as usize].address)),
                text: places.texts[name.text as usize].clone(),
                reason: u.why.as_str().to_string(),
            });
        }
    }
    let file_of: BTreeMap<&str, usize> = from
        .tree
        .deps
        .files
        .iter()
        .enumerate()
        .map(|(i, (path, _))| (path.as_str(), i))
        .collect();
    for Unedited { path, range, left } in from.unedited {
        if seen.contains(&(path.clone(), range.start)) {
            continue;
        }
        let reason = match left {
            Left::AnotherText => ANOTHER_TEXT,
            Left::AnotherDefinition => ANOTHER_DEFINITION,
        };
        let file = &from.tree.parsed[file_of[path.as_str()]];
        let source = file.source();
        out.push(NotSettled {
            path: path.clone(),
            line: Some(Lines::new(&source[..range.start]).at(range.start)),
            definition: Some(holder(file, path, range.start)),
            text: String::from_utf8_lossy(&source[range.clone()]).into_owned(),
            reason: reason.to_string(),
        });
    }
    Ok(out)
}

/// When the target is a method, each method of the files the engine reads whose own name
/// is the old name and that is not in the family, at the line of its name, the method
/// itself as its holder. A call on a value that may be of its class or of a member's is
/// edited as the indexer attributes it; this method keeps the old name.
pub(crate) fn outside_the_family(from: &Sources) -> Vec<NotSettled> {
    if from.family.is_empty() {
        return Vec::new();
    }
    let tree = from.tree;
    let family: BTreeSet<(usize, usize)> = from.family.iter().map(|&d| tree.at(d)).collect();
    let mut out = Vec::new();
    for (file, (path, _)) in tree.deps.files.iter().enumerate() {
        let parsed = &tree.parsed[file];
        let defs = &parsed.defs().defs;
        for index in 1..defs.len() {
            if family.contains(&(file, index))
                || without_ordinals(own_name(defs, index)) != from.old
                || !tree.is_method(file, index)
            {
                continue;
            }
            let start = parsed
                .own_name_ranges(index)
                .unwrap_or_default()
                .first()
                .map_or(0, |r| r.start);
            out.push(NotSettled {
                path: path.clone(),
                line: Some(Lines::new(&parsed.source()[..start]).at(start)),
                definition: Some(without_ordinals(&address(path, &defs[index].name))),
                text: from.old.to_string(),
                reason: OUTSIDE_THE_FAMILY.to_string(),
            });
        }
    }
    out
}

/// In each file of the language the engine reads, each line with a whole-word hit of
/// the old name that is no identifier leaf and no export-list entry that is an edit.
pub(crate) fn in_the_language(from: &Sources) -> Vec<Mention> {
    let exported: BTreeSet<(&str, usize, usize)> = from
        .edits
        .iter()
        .filter(|e| e.kind == EditKind::Export)
        .map(|e| (e.path.as_str(), e.range.start, e.range.end))
        .collect();
    let mut out = Vec::new();
    for (file, (path, _)) in from.tree.deps.files.iter().enumerate() {
        let source = from.tree.parsed[file].source();
        let lines = Lines::new(source);
        for at in hits(source, from.old) {
            let end = at + from.old.len();
            if from.tree.is_leaf(file, at, end) || exported.contains(&(path.as_str(), at, end)) {
                continue;
            }
            out.push(Mention {
                path: path.clone(),
                line: lines.at(at),
            });
        }
    }
    out
}

/// Each file the engine does not read in which the index has an occurrence of a
/// member, one item a file.
pub(crate) fn stubs(from: &Sources, read: &BTreeSet<&str>) -> Vec<NotRead> {
    let mut own: BTreeSet<Place> = BTreeSet::new();
    for &d in from.members {
        let (file, index) = from.tree.at(d);
        for range in from.tree.parsed[file]
            .own_name_ranges(index)
            .unwrap_or_default()
        {
            own.insert(Place {
                path: from.tree.deps.files[file].0.clone(),
                range,
            });
        }
    }
    let positions: &Positions = from.tree.positions;
    let mut paths = BTreeSet::new();
    for at in positions.files.iter().chain(&positions.definitions) {
        if read.contains(at.path.as_str()) {
            continue;
        }
        let names_target = at.names.iter().any(
            |n| matches!(&n.what, What::Defined(places) if places.iter().any(|p| own.contains(p))),
        );
        if names_target {
            paths.insert(at.path.clone());
        }
    }
    paths
        .into_iter()
        .map(|path| NotRead {
            path,
            reason: STUB.to_string(),
        })
        .collect()
}
