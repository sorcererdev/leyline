//! The answer every question command writes (design 6.3): one JSON shape, and in text
//! the answer, what was not settled when asked, and a last line that says whether the
//! answer is complete.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

use crate::render::{NotCoveredJson, clean};

/// What no answer covers, as every answer says it.
pub const NOT_COVERED: [&str; 2] = [
    "names not written (getattr, a value bound to another name by assignment)",
    "calls that reach an override at run time",
];

/// The note of an answer whose target is in a file the indexer was not shown; also the
/// last part of its status line.
pub const TARGET_NOT_COVERED: &str = "the target's file is not covered by the dependency half";

/// How many places and directories an answer lists unless `--all` is given.
pub const LIMIT: usize = 50;

/// The answer of a question. `answer` is what the question asks for: a list of
/// addresses, or an object.
#[derive(Serialize)]
pub struct Answer<T> {
    pub question: &'static str,
    pub target: String,
    /// The full commit id.
    pub at: String,
    pub answer: T,
    pub complete: bool,
    pub remainder: Remainder,
    pub elsewhere: Elsewhere,
    pub implied: Vec<String>,
    /// The path from the root the answer is cut to, when one was given.
    pub within: Option<String>,
    pub files_not_read: u32,
    pub files_not_covered: Vec<NotCoveredJson>,
    pub not_covered: [&'static str; 2],
    pub notes: Vec<String>,
    /// A definition of the target is in a file the indexer was not shown: the status
    /// line says so. Set together with the note [`TARGET_NOT_COVERED`].
    #[serde(skip)]
    pub target_not_covered: bool,
}

/// The places the engine did not settle.
#[derive(Serialize)]
pub struct Remainder {
    /// All of them, however many are listed.
    pub count: u32,
    /// How many files the places listed are in.
    pub files: u32,
    /// How many places listed each directory holds, by the directory that holds the
    /// file (`.` at the root): largest first, then by name.
    pub by_directory: Counts,
    pub items: Vec<Item>,
    /// How many places there were to list, before the limit.
    #[serde(skip)]
    pub listed: usize,
}

/// One place not settled.
#[derive(Serialize)]
pub struct Item {
    /// The address of the definition the place is in.
    #[serde(rename = "in")]
    pub in_def: String,
    pub line: u32,
    /// The name as written.
    pub text: String,
    pub why: &'static str,
}

impl Remainder {
    /// `count` places not settled, of which `places` are listed, each with the path of
    /// its file; at most [`LIMIT`] of them and of the directories unless `all`.
    pub fn new(count: u32, places: Vec<(Item, &str)>, all: bool) -> Remainder {
        let files: BTreeSet<&str> = places.iter().map(|(_, path)| *path).collect();
        let mut by_directory: BTreeMap<&str, u32> = BTreeMap::new();
        for (_, path) in &places {
            let directory = path.rsplit_once('/').map_or(".", |(d, _)| d);
            *by_directory.entry(directory).or_default() += 1;
        }
        let mut by_directory: Vec<(String, u32)> = by_directory
            .into_iter()
            .map(|(d, n)| (d.to_string(), n))
            .collect();
        // Stable: equal counts stay in name order.
        by_directory.sort_by(|(_, a), (_, b)| b.cmp(a));
        let listed = places.len();
        let mut items: Vec<Item> = places.into_iter().map(|(item, _)| item).collect();
        if !all {
            items.truncate(LIMIT);
            by_directory.truncate(LIMIT);
        }
        Remainder {
            count,
            files: files.len() as u32,
            by_directory: Counts(by_directory),
            items,
            listed,
        }
    }
}

/// What the places that were settled to something else resolved to.
#[derive(Serialize)]
pub struct Elsewhere {
    pub count: u32,
    /// By address, `local` and `outside`.
    pub by: Counts,
}

impl Elsewhere {
    pub fn none() -> Elsewhere {
        Elsewhere {
            count: 0,
            by: Counts(Vec::new()),
        }
    }
}

/// Counts by name, written as a JSON object in this order.
pub struct Counts(pub Vec<(String, u32)>);

impl Serialize for Counts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, n) in &self.0 {
            map.serialize_entry(key, n)?;
        }
        map.end()
    }
}

/// Addresses one a line, `-` alone when there is none.
pub fn lines(addresses: &[String]) -> String {
    if addresses.is_empty() {
        return "-\n".to_string();
    }
    addresses
        .iter()
        .map(|a| format!("{}\n", clean(a)))
        .collect()
}

/// The text of an answer whose answer is `body`, already written: `body`; then the
/// implied definitions when there are any; with `remainder` (`--remainder`), the places
/// listed and how many more there are; then the status line.
pub fn text<T>(answer: &Answer<T>, body: &str, remainder: bool) -> String {
    let mut out = body.to_string();
    if !answer.implied.is_empty() {
        out.push_str("implied:\n");
        for address in &answer.implied {
            out.push_str(&format!("  {}\n", clean(address)));
        }
    }
    if remainder {
        let r = &answer.remainder;
        for item in &r.items {
            out.push_str(&format!(
                "{}:{}  {}  {}\n",
                clean(&item.in_def),
                item.line,
                clean(&item.text),
                item.why
            ));
        }
        if r.listed > r.items.len() {
            out.push_str(&format!("… {} more (--all)\n", r.listed - r.items.len()));
        }
    }
    out.push_str(&status_line(answer));
    out.push('\n');
    out
}

/// The last line of an answer's text: `complete`, or how many places were not settled
/// (left out when none were and something else is said); then, each when not zero, how many places resolved to something else, how many files
/// were not read, and that the target's file is not covered. After `complete` the first
/// of these is in parentheses.
pub fn status_line<T>(answer: &Answer<T>) -> String {
    let mut parts: Vec<String> = Vec::new();
    match (answer.elsewhere.count, answer.question) {
        (0, _) => {}
        (1, "uses") => parts.push("1 name is a local or outside the repository".to_string()),
        (m, "uses") => parts.push(format!("{m} names are locals or outside the repository")),
        (m, _) => parts.push(format!("{m} resolved to other definitions of that name")),
    }
    match answer.files_not_read {
        0 => {}
        1 => parts.push("1 file not read".to_string()),
        k => parts.push(format!("{k} files not read")),
    }
    if answer.target_not_covered {
        parts.push(TARGET_NOT_COVERED.to_string());
    }
    if answer.complete {
        return match parts.split_first() {
            None => "complete".to_string(),
            Some((first, rest)) => {
                let mut line = format!("complete ({first})");
                for part in rest {
                    line.push_str("; ");
                    line.push_str(part);
                }
                line
            }
        };
    }
    // An answer not complete with every place settled says only why it is not.
    let head = match answer.remainder.count {
        0 if !parts.is_empty() => None,
        1 => Some("1 place not settled (--remainder lists it)".to_string()),
        n => Some(format!("{n} places not settled (--remainder lists them)")),
    };
    head.into_iter().chain(parts).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(complete: bool, unsettled: u32, elsewhere: u32, not_read: u32) -> Answer<()> {
        Answer {
            question: "users",
            target: "a.x:f".to_string(),
            at: "0".repeat(40),
            answer: (),
            complete,
            remainder: Remainder::new(unsettled, Vec::new(), false),
            elsewhere: Elsewhere {
                count: elsewhere,
                by: Counts(Vec::new()),
            },
            implied: Vec::new(),
            within: None,
            files_not_read: not_read,
            files_not_covered: Vec::new(),
            not_covered: NOT_COVERED,
            notes: Vec::new(),
            target_not_covered: false,
        }
    }

    #[test]
    fn the_status_line() {
        assert_eq!(status_line(&answer(true, 0, 0, 0)), "complete");
        assert_eq!(
            status_line(&answer(true, 0, 21, 0)),
            "complete (21 resolved to other definitions of that name)"
        );
        assert_eq!(
            status_line(&answer(false, 7, 21, 0)),
            "7 places not settled (--remainder lists them); 21 resolved to other \
             definitions of that name"
        );
        assert_eq!(
            status_line(&answer(false, 1, 0, 1)),
            "1 place not settled (--remainder lists it); 1 file not read"
        );
        let mut a = answer(false, 2, 3, 4);
        a.question = "uses";
        a.target_not_covered = true;
        assert_eq!(
            status_line(&a),
            "2 places not settled (--remainder lists them); 3 names are locals or outside \
             the repository; 4 files not read; the target's file is not covered by the \
             dependency half"
        );
    }

    #[test]
    fn one_name_is_singular() {
        let mut a = answer(true, 0, 1, 0);
        a.question = "uses";
        assert_eq!(
            status_line(&a),
            "complete (1 name is a local or outside the repository)"
        );
    }

    /// The status line follows the field, not the notes.
    #[test]
    fn the_target_not_covered_is_a_field() {
        let mut a = answer(false, 1, 0, 0);
        a.notes.push(TARGET_NOT_COVERED.to_string());
        assert_eq!(
            status_line(&a),
            "1 place not settled (--remainder lists it)"
        );
    }

    #[test]
    fn an_answer_not_complete_with_nothing_unsettled_says_why() {
        assert_eq!(status_line(&answer(false, 0, 0, 2)), "2 files not read");
    }
}
