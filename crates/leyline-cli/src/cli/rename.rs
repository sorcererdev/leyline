//! `leyline rename TARGET NEW`: the rename asked of the use case over the repository,
//! the dependency half, the working folder on the disk and the system's clock; its report
//! in text or in JSON, and the status it gives the command.

use serde::Serialize;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::system_clock::SystemClock;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::json;
use crate::domain::clean::clean;
use crate::domain::reports::rename::{
    ExportAt, Held, InFile, Mention, NotRead, NotSettled, Renamed, Report, Writing,
};
use crate::domain::revision::Revision;
use crate::error::Error;
use crate::usecases::rename::{Request, rename};

/// The revision a rename reads.
const HEAD: &str = "HEAD";

/// `rename TARGET NEW`: opens the repository, resolves HEAD, and asks the use case to
/// rename `target` to `new`, writing in the working folder unless `dry_run`; the report
/// in `format`, with its status: 0, or 3 when a list of what was not updated holds an
/// item, whether or not the files were written. A rename refused, a check failed or a
/// write that did not happen is a failure, status 1, with nothing written.
pub(crate) fn run(
    global: &GlobalOptions,
    target: &str,
    new: &str,
    dry_run: bool,
    format: Format,
) -> Result<(String, u8), Failure> {
    let env = Env::new(global)?;
    let head = Revision {
        commit: env.repo.resolve(HEAD).map_err(Error::from)?,
        typed: HEAD.to_string(),
    };
    let writing = if dry_run {
        Writing::DryRun
    } else {
        Writing::InTheFolder
    };
    let mut half = env.dependency_half();
    let folder = DiskFolder::new(&env.repo, &env.options, env.grammars);
    let request = Request {
        head,
        target,
        new,
        writing,
    };
    let renamed = rename(
        &env.view(),
        &mut half.asking(),
        &folder,
        &SystemClock,
        &request,
    )?;
    answer(&renamed, format)
}

/// The status of a rename whose three lists of what was not updated are empty.
const SETTLED: u8 = 0;
/// The status of a rename with an item in one of the three lists.
const LISTED: u8 = 3;

/// The answer of `renamed` in `format`, and its status: 0, or 3 when a list of what was
/// not updated holds an item, whether or not the files were written.
fn answer(renamed: &Renamed, format: Format) -> Result<(String, u8), Failure> {
    let status = if renamed.report.a_list_is_not_empty() {
        LISTED
    } else {
        SETTLED
    };
    let out = match format {
        Format::Json => json(&rename_json(renamed))?,
        Format::Text => text(&renamed.report, renamed.written),
    };
    Ok((out, status))
}

/// The report in text: the members of the family, when there are any; each definition
/// that holds edits with how many; the files; the export-list entries, when there are
/// any; each of the three lists, headed by its count and given whole; the users that
/// read as changed, when there are any; then a line that says what was written, or, when
/// nothing was, what would be.
fn text(answer: &Report, written: Writing) -> String {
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
        plural(answer.places, "place", "places"),
        plural(answer.files.len(), "file", "files"),
    );
    if written == Writing::InTheFolder {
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

/// What a rename says, as JSON, in this order.
#[derive(Serialize)]
struct RenameJson<'a> {
    target: &'a str,
    new: &'a str,
    family: &'a [String],
    edits: Vec<HeldJson<'a>>,
    files: Vec<InFileJson<'a>>,
    exports: Vec<ExportAtJson<'a>>,
    not_settled: Vec<NotSettledJson<'a>>,
    mentions: Vec<MentionJson<'a>>,
    files_not_read: Vec<NotReadJson<'a>>,
    read_as_changed: &'a [String],
    /// Whether the files were written: never, in a dry run.
    written: bool,
}

/// A definition that holds edits, and how many.
#[derive(Serialize)]
struct HeldJson<'a> {
    address: &'a str,
    places: u32,
}

/// A file that holds edits, and how many.
#[derive(Serialize)]
struct InFileJson<'a> {
    path: &'a str,
    places: u32,
}

/// An export-list entry that is an edit: its file and its line, from 1.
#[derive(Serialize)]
struct ExportAtJson<'a> {
    path: &'a str,
    line: u32,
}

/// A place not settled: no line for a file listed whole, no definition for a place no
/// definition holds.
#[derive(Serialize)]
struct NotSettledJson<'a> {
    path: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    definition: Option<&'a str>,
    text: &'a str,
    reason: &'a str,
}

/// A line that holds the old name as a whole word that is no identifier.
#[derive(Serialize)]
struct MentionJson<'a> {
    path: &'a str,
    line: u32,
}

/// A file that was not read, and why.
#[derive(Serialize)]
struct NotReadJson<'a> {
    path: &'a str,
    reason: &'a str,
}

/// `renamed` as its JSON says it.
fn rename_json(renamed: &Renamed) -> RenameJson<'_> {
    let r = &renamed.report;
    RenameJson {
        target: &r.target,
        new: &r.new,
        family: &r.family,
        edits: r.edits.iter().map(held_json).collect(),
        files: r.files.iter().map(in_file_json).collect(),
        exports: r.exports.iter().map(export_json).collect(),
        not_settled: r.not_settled.iter().map(not_settled_json).collect(),
        mentions: r.mentions.iter().map(mention_json).collect(),
        files_not_read: r.files_not_read.iter().map(not_read_json).collect(),
        read_as_changed: &r.read_as_changed,
        written: renamed.written == Writing::InTheFolder,
    }
}

fn held_json(held: &Held) -> HeldJson<'_> {
    HeldJson {
        address: &held.address,
        places: held.places,
    }
}

fn in_file_json(file: &InFile) -> InFileJson<'_> {
    InFileJson {
        path: &file.path,
        places: file.places,
    }
}

fn export_json(entry: &ExportAt) -> ExportAtJson<'_> {
    ExportAtJson {
        path: &entry.path,
        line: entry.line,
    }
}

fn not_settled_json(item: &NotSettled) -> NotSettledJson<'_> {
    NotSettledJson {
        path: &item.path,
        line: item.line,
        definition: item.definition.as_deref(),
        text: &item.text,
        reason: &item.reason,
    }
}

fn mention_json(item: &Mention) -> MentionJson<'_> {
    MentionJson {
        path: &item.path,
        line: item.line,
    }
}

fn not_read_json(item: &NotRead) -> NotReadJson<'_> {
    NotReadJson {
        path: &item.path,
        reason: &item.reason,
    }
}
