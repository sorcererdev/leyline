//! What a rename says (structural rename design, decision 8), as data: the family, the
//! edits by definition and by file, the export-list entries edited, the three lists of
//! what was not updated, the users that read as changed and whether the files were
//! written. The command line makes its text and its JSON.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sorcerer_leyline_deps::domain::graph::DefId;
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_lang::domain::address::address;

use crate::domain::rename::edits::{Edit, EditKind, Tree};
use crate::domain::rename::lists::Lists;

/// What a rename says, in this order.
#[derive(Serialize)]
pub(crate) struct Report {
    /// The target's address, without ordinals.
    pub(crate) target: String,
    pub(crate) new: String,
    /// The address of each member of the target's family, sorted; empty when the target
    /// is no method.
    pub(crate) family: Vec<String>,
    /// One item per definition that holds an edit, by address.
    pub(crate) edits: Vec<Held>,
    /// Each file that holds an edit, by path.
    pub(crate) files: Vec<InFile>,
    /// Each export-list entry that is an edit, by path then line.
    pub(crate) exports: Vec<ExportAt>,
    /// The places that write the old name and were not updated; in uncommitted work, those
    /// that write the old name or the new one. A committed place that writes the new name
    /// is not listed.
    pub(crate) not_settled: Vec<NotSettled>,
    /// The lines that hold the old name as a whole word that is no identifier.
    pub(crate) mentions: Vec<Mention>,
    /// The files that were not read, and why.
    pub(crate) files_not_read: Vec<NotRead>,
    /// The addresses, sorted, of the users that read as changed under the read-back's
    /// first exception.
    pub(crate) read_as_changed: Vec<String>,
    /// Whether the files were written: never, in a dry run.
    pub(crate) written: bool,
}

impl Report {
    /// Whether one of the three lists of what was not updated holds an item.
    pub(crate) fn a_list_is_not_empty(&self) -> bool {
        !(self.not_settled.is_empty() && self.mentions.is_empty() && self.files_not_read.is_empty())
    }

    /// The same report, saying that the files were written.
    pub(crate) fn written(self) -> Report {
        Report {
            written: true,
            ..self
        }
    }
}

/// A definition that holds edits, and how many.
#[derive(Serialize)]
pub(crate) struct Held {
    pub(crate) address: String,
    pub(crate) places: u32,
}

/// A file that holds edits, and how many.
#[derive(Serialize)]
pub(crate) struct InFile {
    pub(crate) path: String,
    pub(crate) places: u32,
}

/// An export-list entry that is an edit: its file and its line, from 1.
#[derive(Serialize)]
pub(crate) struct ExportAt {
    pub(crate) path: String,
    pub(crate) line: u32,
}

/// What the rename of `edits` says, with `lists` and the users that `read_as_changed`,
/// before anything is written. An edit belongs to the innermost definition that holds
/// it; one at a module's top level that no definition holds, to the module.
pub(crate) fn dry_run(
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
