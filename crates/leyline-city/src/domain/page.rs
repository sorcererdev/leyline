//! The page: one file that carries the description and shows it.

use crate::domain::describe::Description;

const TEMPLATE: &str = include_str!("../page.html");

/// The line of the template that stands for the description.
const MARKER: &str = "/*DESCRIPTION*/";

/// The line of the template's script where the live page's own script goes. A page of
/// one description holds nothing in its place.
const LIVE: &str = "/*LIVE*/";

/// The live page's own script: it follows the command's stream, fetches each answer and
/// gives it to the page, and says what state it is in.
const LIVE_SCRIPT: &str = include_str!("../live.js");

/// The page with `description` as the text of its `city-description` element: compact
/// JSON in which every `<` is written `\u003c`, so that no text of the description can
/// close the element or open a comment. Only the template's one marker line is replaced,
/// whatever the description holds, and its line `/*LIVE*/` is left out whole.
pub fn page(description: &Description) -> String {
    let json = serde_json::to_string(description)
        .expect("a description is plain data")
        .replace('<', "\\u003c");
    fill(&json, false)
}

/// The page that is given its descriptions after it opens: the template with `null` as
/// the text of its `city-description` element, so that it draws an empty map and an
/// empty panel until its script's `give` is called, and with the text of `live.js` in
/// place of its line `/*LIVE*/`. The legend's rows are the page's key, and are drawn
/// without counts.
pub fn live_page() -> String {
    fill("null", true)
}

/// The template with `json` in place of its marker line, and its line `/*LIVE*/` replaced
/// by the live page's script when `live`, else left out with its line ending.
fn fill(json: &str, live: bool) -> String {
    let mut out = String::with_capacity(TEMPLATE.len() + json.len() + LIVE_SCRIPT.len());
    for line in TEMPLATE.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\r', '\n']);
        if bare == MARKER {
            out.push_str(json);
            out.push_str(&line[MARKER.len()..]);
        } else if bare == LIVE {
            if live {
                out.push_str(LIVE_SCRIPT.trim_end_matches(['\r', '\n']));
                out.push_str(&line[LIVE.len()..]);
            }
        } else {
            out.push_str(line);
        }
    }
    out
}
