//! The page: one file that carries the description and shows it.

use crate::Description;

const TEMPLATE: &str = include_str!("page.html");

/// The line of the template that stands for the description.
const MARKER: &str = "/*DESCRIPTION*/";

/// The page with `description` as the text of its `city-description` element: compact
/// JSON in which every `<` is written `\u003c`, so that no text of the description can
/// close the element or open a comment. Only the template's one marker line is replaced,
/// whatever the description holds.
pub fn page(description: &Description) -> String {
    let json = serde_json::to_string(description)
        .expect("a description is plain data")
        .replace('<', "\\u003c");
    let mut out = String::with_capacity(TEMPLATE.len() + json.len());
    for line in TEMPLATE.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == MARKER {
            out.push_str(&json);
            out.push_str(&line[MARKER.len()..]);
        } else {
            out.push_str(line);
        }
    }
    out
}
