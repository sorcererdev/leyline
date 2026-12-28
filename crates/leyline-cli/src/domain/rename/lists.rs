//! What a rename's three lists of what was not updated hold, and the rules that fill
//! them from the values given.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sorcerer_leyline_deps::domain::graph::DefId;
use sorcerer_leyline_deps::domain::lists::{target, users, without_ordinals};
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::positions::{Place, Positions, What};
use sorcerer_leyline_deps::domain::tree::NotCovered;
use sorcerer_leyline_history::domain::git::TreeFile;
use sorcerer_leyline_history::domain::ignore::IgnoreSet;
use sorcerer_leyline_history::domain::options::MAX_FILE_BYTES;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_lang::budget::Budget;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::members::own_name;
use sorcerer_leyline_lang::domain::parsed::{ParsedFile, parse_file};
use sorcerer_leyline_lang::domain::registry::{Language, for_path};

use crate::domain::questions::worktree::{whole_word, whole_words};
use crate::domain::rename::edits::{Edit, EditKind, Left, Tree, Unedited, leaves_of};
use crate::error::Error;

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

/// What the lists are drawn from, as values: the rename, and what HEAD's index and table
/// of names say.
pub(crate) struct Renaming<'a> {
    pub(crate) tree: &'a Tree<'a>,
    /// The table of names of the target's language at HEAD.
    pub(crate) places: &'a Places,
    /// The target, or every member of its family: ids of the graph.
    pub(crate) members: &'a [DefId],
    /// The members of the target's family; empty when the target is no method.
    pub(crate) family: &'a [DefId],
    pub(crate) edits: &'a [Edit],
    /// The places of the index's occurrences of a member that are not edits, by path.
    pub(crate) unedited: &'a [Unedited],
    pub(crate) old: &'a str,
}

impl Renaming<'_> {
    /// The paths of the files the engine reads.
    pub(crate) fn files_read(&self) -> BTreeSet<&str> {
        self.tree
            .deps
            .files
            .iter()
            .map(|(p, _)| p.as_str())
            .collect()
    }
}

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

impl Lists {
    /// The three lists of these items, each sorted and each item once.
    pub(crate) fn sorted(
        mut not_settled: Vec<NotSettled>,
        mut mentions: Vec<Mention>,
        mut files_not_read: Vec<NotRead>,
    ) -> Lists {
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
        mentions.sort();
        mentions.dedup();
        files_not_read.sort();
        files_not_read.dedup();
        Lists {
            not_settled,
            mentions,
            files_not_read,
        }
    }
}

/// What a file of HEAD's tree asks of the lists, by its path and size alone.
pub(crate) enum OtherFile {
    /// The engine reads it, or it is a file of the language the engine left out: the
    /// lists say it otherwise.
    Left,
    /// A file of a language over the size limit: not read, and not searched.
    NotRead(NotRead),
    /// Searched for mentions once its bytes are read; `over` the size limit.
    Searched { over: bool },
}

/// What the file `path` of `size` bytes asks: [`OtherFile::Left`] when it is among
/// `read`, the files the engine reads, or `unread`, those of the language it left out. A
/// file of another language is text, so over the size limit it is not read; one that no
/// language claims is probed for text first, whatever its size.
pub(crate) fn other_file(
    path: &str,
    size: u64,
    read: &BTreeSet<&str>,
    unread: &BTreeSet<&str>,
) -> OtherFile {
    if read.contains(path) || unread.contains(path) {
        return OtherFile::Left;
    }
    let over = size > MAX_FILE_BYTES;
    if over && for_path(path).is_some() {
        return OtherFile::NotRead(not_read_over_the_limit(path));
    }
    OtherFile::Searched { over }
}

/// What the `bytes` of the file `path` give, `over` the size limit: nothing when it is no
/// text; the file as not read when it is over the limit; else each line with a whole
/// word of `old` ([`hits`]).
pub(crate) fn searched(
    path: &str,
    bytes: &[u8],
    over: bool,
    old: &str,
) -> Result<Vec<Mention>, NotRead> {
    if bytes[..bytes.len().min(TEXT_PROBE)].contains(&0) {
        return Ok(Vec::new());
    }
    if over {
        return Err(not_read_over_the_limit(path));
    }
    let lines = Lines::new(bytes);
    Ok(hits(bytes, old)
        .into_iter()
        .map(|at| Mention {
            path: path.to_string(),
            line: lines.at(at),
        })
        .collect())
}

/// The file `path` as not read, over the size limit.
fn not_read_over_the_limit(path: &str) -> NotRead {
    NotRead {
        path: path.to_string(),
        reason: over_the_limit(),
    }
}

/// Each file of the language the engine left out of `places`, with why: over the size
/// limit, by its size among `files`, HEAD's files; ignored by `ignore`; or left out of
/// the listing otherwise.
pub(crate) fn not_listed(places: &Places, files: &[TreeFile], ignore: &IgnoreSet) -> Vec<NotRead> {
    let unread: BTreeSet<&str> = places.unread.iter().map(String::as_str).collect();
    let sizes: BTreeMap<&str, u64> = files
        .iter()
        .filter(|f| unread.contains(f.path.as_str()))
        .map(|f| (f.path.as_str(), f.size))
        .collect();
    places
        .unread
        .iter()
        .map(|path| {
            let reason = match sizes.get(path.as_str()) {
                Some(&size) if size > MAX_FILE_BYTES => over_the_limit(),
                _ if ignore.is_ignored(path) => IGNORED.to_string(),
                _ => NOT_LISTED.to_string(),
            };
            NotRead {
                path: path.clone(),
                reason,
            }
        })
        .collect()
}

/// Each file of the language the indexer did not analyse, with its reason.
pub(crate) fn not_analysed(not_covered: &[NotCovered]) -> Vec<NotRead> {
    not_covered
        .iter()
        .map(|n| NotRead {
            path: n.path.clone(),
            reason: format!("the indexer did not analyse it: {}", n.why),
        })
        .collect()
}

/// Whether the file `path` is of `language`.
pub(crate) fn of_the_language(language: &Language, path: &str) -> bool {
    for_path(path).is_some_and(|l| l.name == language.name)
}

/// In the file `path` of the working folder's uncommitted work, changed or new, with
/// `bytes`: each identifier leaf spelled as one of `words`, the old name and the new.
/// The file over the file budget of `seconds` is the error.
pub(crate) fn uncommitted_in(
    language: &'static Language,
    path: &str,
    bytes: &[u8],
    words: [&str; 2],
    seconds: f64,
) -> Result<Vec<NotSettled>, HistoryError> {
    let over = || HistoryError::OverBudget {
        path: path.to_string(),
        seconds,
    };
    let parsed = parse_file(language, bytes, Budget::seconds(seconds)).map_err(|_| over())?;
    let leaves = leaves_of(&parsed).map_err(|_| over())?;
    let lines = Lines::new(bytes);
    let mut out = Vec::new();
    for (start, end) in leaves {
        let text = &bytes[start..end];
        if !words.iter().any(|w| w.as_bytes() == text) {
            continue;
        }
        out.push(NotSettled {
            path: path.to_string(),
            line: Some(lines.at(start)),
            definition: Some(holder(&parsed, path, start)),
            text: String::from_utf8_lossy(text).into_owned(),
            reason: NOT_COMMITTED.to_string(),
        });
    }
    Ok(out)
}

/// The file `path` of the working folder, held or broken for a syntax error, with
/// `bytes`, as one item with no line when it holds one of `words` as a whole word.
pub(crate) fn unparsed_in(path: &str, bytes: &[u8], words: [&str; 2]) -> Option<NotSettled> {
    let text = String::from_utf8_lossy(bytes);
    let word = words.iter().find(|w| whole_word(&text, w))?;
    Some(NotSettled {
        path: path.to_string(),
        line: None,
        definition: None,
        text: word.to_string(),
        reason: NOT_PARSED.to_string(),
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
pub(crate) fn not_settled(from: &Renaming) -> Result<Vec<NotSettled>, Error> {
    let places = from.places;
    let mut seen: BTreeSet<(String, usize)> = BTreeSet::new();
    let mut out = Vec::new();
    let everywhere = |_: &str| true;
    for &member in from.members {
        let graph_address = &from.tree.deps.graph.defs[member as usize].address;
        let Some(id) = places.id(graph_address) else {
            return Err(Error::NotInTheTable {
                address: graph_address.clone(),
            });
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
pub(crate) fn outside_the_family(from: &Renaming) -> Vec<NotSettled> {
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
pub(crate) fn in_the_language(from: &Renaming) -> Vec<Mention> {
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
pub(crate) fn stubs(from: &Renaming, read: &BTreeSet<&str>) -> Vec<NotRead> {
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
