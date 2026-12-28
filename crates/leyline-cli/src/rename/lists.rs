//! What a rename did not update (structural rename design, decisions 4 and 8): every
//! place that might be a reference to the target and is not an edit, in three lists.
//! The places not settled, with the uncommitted work of the working folder; the
//! mentions, whole words that are no identifier; and the files that were not read.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sorcerer_leyline_deps::{
    DefId, NotCovered, Place, Places, Positions, What, target, users, without_ordinals,
};
use sorcerer_leyline_history::{CommitId, Error, Folder, MAX_FILE_BYTES};
use sorcerer_leyline_lang::{Budget, ParsedFile, address, for_path, own_name, parse_file};

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::cli::render::clean;
use crate::domain::questions::worktree::{whole_word, whole_words};
use crate::domain::rename::edits::{Edit, EditKind, Left, Tree, Unedited, leaves_of};

/// The reason of an occurrence of the target in the index that is not an edit.
const ANOTHER_TEXT: &str = "the index gives the target here, under another text";
/// The reason of an occurrence of the target in the index, spelled as the old name, that
/// the engine's graph settles on another definition.
const ANOTHER_DEFINITION: &str =
    "the index gives the target here; the engine reads another definition";
/// The reason of a method of the files read whose own name is the old name of a method
/// renamed, and that is not in its family: a call on a value that may be of either class
/// is edited as the indexer attributes it, and the other class keeps the old name.
const OUTSIDE_THE_FAMILY: &str = "a method of this name outside the family";
/// The reason of a name of the working folder's uncommitted work.
const NOT_COMMITTED: &str = "not committed";
/// The reason of a file of the working folder that a syntax error keeps from being read.
const NOT_PARSED: &str = "not committed, and not parsed for a syntax error";
/// The reason of a file the engine does not read where the index has the target.
const STUB: &str = "an occurrence of the target, in a file that is not read";
/// The reason of a file of the language the engine's ignore set leaves out.
const IGNORED: &str = "ignored";
/// The reason of a file of the language left out of the listing otherwise.
const NOT_LISTED: &str = "a symbolic link, or a path that is not UTF-8";
/// How many bytes of a file are looked at for a NUL, which makes it no text.
const TEXT_PROBE: usize = 8_000;

/// A place that writes the old name and that was not updated; in uncommitted work, one
/// that writes the old name or the new one.
#[derive(Serialize, Clone, PartialEq, Eq)]
pub struct NotSettled {
    pub path: String,
    /// From 1; none for a file listed whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// The address, without ordinals, of the definition that holds the place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub definition: Option<String>,
    pub text: String,
    pub reason: String,
}

/// A line that holds the old name as a whole word that is no identifier.
#[derive(Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mention {
    pub path: String,
    /// From 1.
    pub line: u32,
}

/// A file that was not read, and why.
#[derive(Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NotRead {
    pub path: String,
    pub reason: String,
}

/// The three lists, each sorted by path, then line, then text, each item once.
pub struct Lists {
    pub not_settled: Vec<NotSettled>,
    pub mentions: Vec<Mention>,
    pub files_not_read: Vec<NotRead>,
}

/// What the lists are drawn from.
pub struct Sources<'a> {
    pub env: &'a Env,
    pub commit: &'a CommitId,
    pub tree: &'a Tree<'a>,
    /// The table of names of the target's language at HEAD.
    pub places: &'a Places,
    /// The files of the language the indexer was not shown, and why.
    pub not_covered: &'a [NotCovered],
    /// The target, or every member of its family: ids of the graph.
    pub members: &'a [DefId],
    /// The members of the target's family; empty when the target is no method.
    pub family: &'a [DefId],
    pub edits: &'a [Edit],
    /// The places of the index's occurrences of a member that are not edits, by path.
    pub unedited: &'a [Unedited],
    pub folder: &'a Folder,
    pub old: &'a str,
    pub new: &'a str,
}

/// The three lists of what renaming `from.members` does not update.
pub fn lists(from: &Sources) -> Result<Lists, Failure> {
    let listing = from
        .env
        .repo
        .files_at(from.commit, &from.env.options.ignore)?;
    let mut not_settled = not_settled(from)?;
    not_settled.extend(outside_the_family(from));
    not_settled.extend(uncommitted(from)?);
    not_settled.sort_by(|a, b| {
        (&a.path, a.line, &a.text, &a.definition, &a.reason).cmp(&(
            &b.path,
            b.line,
            &b.text,
            &b.definition,
            &b.reason,
        ))
    });
    not_settled.dedup();

    let mut mentions = in_the_language(from);
    let mut files_not_read = Vec::new();
    let read: BTreeSet<&str> = from
        .tree
        .deps
        .files
        .iter()
        .map(|(p, _)| p.as_str())
        .collect();
    let unread: BTreeSet<&str> = from.places.unread.iter().map(String::as_str).collect();
    // Each other file of the tree, read once and dropped before the next.
    for file in &listing.files {
        let path = file.path.as_str();
        if read.contains(path) || unread.contains(path) {
            continue;
        }
        let over = file.size > MAX_FILE_BYTES;
        let not_read = || NotRead {
            path: file.path.clone(),
            reason: over_the_limit(),
        };
        // A file of another language is text: over the limit, it is not read. One that
        // no language claims is probed for text first, whatever its size.
        if over && for_path(path).is_some() {
            files_not_read.push(not_read());
            continue;
        }
        let bytes = from.env.repo.read_blob(&file.blob)?;
        if bytes[..bytes.len().min(TEXT_PROBE)].contains(&0) {
            continue;
        }
        if over {
            files_not_read.push(not_read());
            continue;
        }
        let lines = Lines::new(&bytes);
        mentions.extend(hits(&bytes, from.old).into_iter().map(|at| Mention {
            path: file.path.clone(),
            line: lines.at(at),
        }));
    }
    mentions.sort();
    mentions.dedup();

    let sizes: BTreeMap<&str, u64> = listing
        .files
        .iter()
        .filter(|f| unread.contains(f.path.as_str()))
        .map(|f| (f.path.as_str(), f.size))
        .collect();
    for path in &from.places.unread {
        let reason = match sizes.get(path.as_str()) {
            Some(&size) if size > MAX_FILE_BYTES => over_the_limit(),
            _ if from.env.options.ignore.is_ignored(path) => IGNORED.to_string(),
            _ => NOT_LISTED.to_string(),
        };
        files_not_read.push(NotRead {
            path: path.clone(),
            reason,
        });
    }
    files_not_read.extend(from.not_covered.iter().map(|n| NotRead {
        path: n.path.clone(),
        reason: format!("the indexer did not analyse it: {}", n.why),
    }));
    files_not_read.extend(stubs(from, &read));
    files_not_read.sort();
    files_not_read.dedup();

    Ok(Lists {
        not_settled,
        mentions,
        files_not_read,
    })
}

/// The reason of a file over the size limit.
fn over_the_limit() -> String {
    format!("over the size limit of {MAX_FILE_BYTES} bytes")
}

/// Where `bytes` holds `word` as a whole word ([`whole_words`]): each run of valid UTF-8
/// is searched as it is, so each hit is the byte of the file at which it starts. A byte
/// that is not UTF-8 continues no identifier.
fn hits(bytes: &[u8], word: &str) -> Vec<usize> {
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
struct Lines(Vec<usize>);

impl Lines {
    fn new(bytes: &[u8]) -> Lines {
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
    fn at(&self, at: usize) -> u32 {
        self.0.partition_point(|&start| start <= at) as u32
    }
}

/// The address, without ordinals, of the innermost definition of `file`, at `path`,
/// whose nodes hold the byte `at`; the module's when no other does.
fn holder(file: &ParsedFile, path: &str, at: usize) -> String {
    let owner = file.owner_of(at).unwrap_or(0);
    without_ordinals(&address(path, &file.defs().defs[owner].name))
}

/// At HEAD, the places `users` gives as not settled for each member, except those that
/// hold an edit, each with its reason; then each place of `from.unedited` not among them, under its own text. A
/// member the table of names lacks is an internal fault: the list would leave out what
/// it was not asked of.
fn not_settled(from: &Sources) -> Result<Vec<NotSettled>, Failure> {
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
fn outside_the_family(from: &Sources) -> Vec<NotSettled> {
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

/// The uncommitted work of the working folder, in the files of the language that hold
/// no edit: in each file changed or new, each identifier leaf spelled as the old name or
/// as the new one; each file held or broken for a syntax error that holds either word
/// as a whole word, as one item with no line.
fn uncommitted(from: &Sources) -> Result<Vec<NotSettled>, Failure> {
    let language = from.tree.language;
    let of_language = |path: &str| for_path(path).is_some_and(|l| l.name == language.name);
    let seconds = from.env.options.file_budget_seconds;
    let over = |path: &str| Error::OverBudget {
        path: path.to_string(),
        seconds,
    };
    let words = [from.old, from.new];
    let mut out = Vec::new();
    for change in from.folder.changes() {
        let Some(blob) = &change.new else {
            continue;
        };
        if !of_language(&change.path) {
            continue;
        }
        let Some(bytes) = from.folder.bytes(blob) else {
            continue;
        };
        let parsed = parse_file(language, bytes, Budget::seconds(seconds))
            .map_err(|_| over(&change.path))?;
        let leaves = leaves_of(&parsed).map_err(|_| over(&change.path))?;
        let lines = Lines::new(bytes);
        for (start, end) in leaves {
            let text = &bytes[start..end];
            if !words.iter().any(|w| w.as_bytes() == text) {
                continue;
            }
            out.push(NotSettled {
                path: change.path.clone(),
                line: Some(lines.at(start)),
                definition: Some(holder(&parsed, &change.path, start)),
                text: String::from_utf8_lossy(text).into_owned(),
                reason: NOT_COMMITTED.to_string(),
            });
        }
    }
    let root = from.env.repo.work_dir().ok_or(Error::NoWorkingFolder)?;
    let held = from.folder.held.iter().map(|path| (path, true));
    for (path, is_held) in held.chain(from.folder.broken.iter().map(|path| (path, false))) {
        if !of_language(path) {
            continue;
        }
        let bytes = match from.folder.held_bytes(path) {
            Some(bytes) if is_held => bytes.to_vec(),
            // A broken file's bytes are not kept by the folder: it is read again here.
            _ => std::fs::read(root.join(path)).map_err(|e| Failure {
                code: 1,
                message: format!("leyline: cannot read {}: {e}", clean(path)),
            })?,
        };
        let text = String::from_utf8_lossy(&bytes);
        if let Some(word) = words.iter().find(|w| whole_word(&text, w)) {
            out.push(NotSettled {
                path: path.clone(),
                line: None,
                definition: None,
                text: word.to_string(),
                reason: NOT_PARSED.to_string(),
            });
        }
    }
    Ok(out)
}

/// In each file of the language the engine reads, each line with a whole-word hit of
/// the old name that is no identifier leaf and no export-list entry that is an edit.
fn in_the_language(from: &Sources) -> Vec<Mention> {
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
fn stubs(from: &Sources, read: &BTreeSet<&str>) -> Vec<NotRead> {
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
