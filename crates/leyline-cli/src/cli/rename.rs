//! `leyline rename TARGET NEW`: the report of a rename in text.

use crate::cli::render::clean;
use crate::domain::reports::rename::Report;

/// The report in text: the members of the family, when there are any; each definition
/// that holds edits with how many; the files; the export-list entries, when there are
/// any; each of the three lists, headed by its count and given whole; the users that
/// read as changed, when there are any; then a line that says what was written, or, when
/// nothing was, what would be.
pub(crate) fn text(answer: &Report, places: usize) -> String {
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
