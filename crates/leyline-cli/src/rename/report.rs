//! What a rename says (structural rename design, decision 8): the family, the edits by
//! definition and by file, the export-list entries edited, the three lists of what was
//! not updated, the users that read as changed and whether the files were written, in
//! JSON and in text.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sorcerer_leyline_deps::{DefId, without_ordinals};
use sorcerer_leyline_lang::address;

use crate::cli::render::clean;
use crate::domain::rename::edits::{Edit, EditKind, Tree};
use crate::domain::rename::lists::{Lists, Mention, NotRead, NotSettled};

/// What a rename says, in this order.
#[derive(Serialize)]
pub struct Report {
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
    /// The places that write the old name and were not updated; in uncommitted work, those
    /// that write the old name or the new one. A committed place that writes the new name
    /// is not listed.
    not_settled: Vec<NotSettled>,
    /// The lines that hold the old name as a whole word that is no identifier.
    mentions: Vec<Mention>,
    /// The files that were not read, and why.
    files_not_read: Vec<NotRead>,
    /// The addresses, sorted, of the users that read as changed under the read-back's
    /// first exception.
    read_as_changed: Vec<String>,
    /// Whether the files were written: never, in a dry run.
    written: bool,
}

impl Report {
    /// Whether one of the three lists of what was not updated holds an item.
    pub fn a_list_is_not_empty(&self) -> bool {
        !(self.not_settled.is_empty() && self.mentions.is_empty() && self.files_not_read.is_empty())
    }

    /// The same report, saying that the files were written.
    pub fn written(self) -> Report {
        Report {
            written: true,
            ..self
        }
    }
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

/// What the rename of `edits` says, with `lists` and the users that `read_as_changed`,
/// before anything is written. An edit belongs to the innermost definition that holds
/// it; one at a module's top level that no definition holds, to the module.
pub fn dry_run(
    tree: &Tree,
    target: String,
    new: &str,
    family: &[DefId],
    edits: &[Edit],
    lists: Lists,
    read_as_changed: Vec<String>,
) -> Report {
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
    Report {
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
        not_settled: lists.not_settled,
        mentions: lists.mentions,
        files_not_read: lists.files_not_read,
        read_as_changed,
        written: false,
    }
}

/// The report in text: the members of the family, when there are any; each definition
/// that holds edits with how many; the files; the export-list entries, when there are
/// any; each of the three lists, headed by its count and given whole; the users that
/// read as changed, when there are any; then a line that says what was written, or, when
/// nothing was, what would be.
pub fn text(answer: &Report, places: usize) -> String {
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
    out.push_str(&format!("not settled: {}\n", answer.not_settled.len()));
    for item in &answer.not_settled {
        let mut fields = vec![at(&item.path, item.line), clean(&item.text)];
        fields.extend(item.definition.as_deref().map(clean));
        fields.push(clean(&item.reason));
        out.push_str(&format!("  {}\n", fields.join("  ")));
    }
    out.push_str(&format!("mentions: {}\n", answer.mentions.len()));
    for item in &answer.mentions {
        out.push_str(&format!("  {}\n", at(&item.path, Some(item.line))));
    }
    out.push_str(&format!(
        "files not read: {}\n",
        answer.files_not_read.len()
    ));
    for item in &answer.files_not_read {
        out.push_str(&format!(
            "  {}  {}\n",
            clean(&item.path),
            clean(&item.reason)
        ));
    }
    if !answer.read_as_changed.is_empty() {
        out.push_str(&format!(
            "read as changed: {}\n",
            answer.read_as_changed.len()
        ));
        for address in &answer.read_as_changed {
            out.push_str(&format!("  {}\n", clean(address)));
        }
    }
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let what = format!(
        "{} to {}, {} in {}",
        clean(&answer.target),
        clean(&answer.new),
        plural(places, "place", "places"),
        plural(answer.files.len(), "file", "files"),
    );
    if answer.written {
        out.push_str(&format!("renamed {what}\n"));
    } else {
        out.push_str(&format!("dry run: {what}; nothing written\n"));
    }
    out
}

/// `path`, made safe, then `:` and `line` when there is one.
fn at(path: &str, line: Option<u32>) -> String {
    match line {
        Some(line) => format!("{}:{line}", clean(path)),
        None => clean(path),
    }
}
