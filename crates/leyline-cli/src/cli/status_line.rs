//! The text of the answer every question command writes (design 6.3): the answer, what
//! was not settled when asked, and a last line that says whether the answer is complete.

use crate::domain::answer::{Answer, TARGET_NOT_COVERED};
use crate::domain::clean::clean;

/// The last part of the status line of an answer that depends on how far back a
/// shallow history goes.
pub(crate) const SHALLOW: &str = "the history is shallow";

/// Addresses one a line, `-` alone when there is none.
pub(crate) fn lines(addresses: &[String]) -> String {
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
pub(crate) fn text<T>(answer: &Answer<T>, body: &str, remainder: bool) -> String {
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
/// (for `changes` and `origin`, how many steps are guesses; for `reach`, how many names
/// on the way and how many of them might name the target), left out when there is
/// none and something else is said; then, each when it applies, how many places
/// resolved to something else, how many files were not read, that the target's file is
/// not covered, and that the history is shallow. After `complete` the first of these is
/// in parentheses.
pub(crate) fn status_line<T, I>(answer: &Answer<T, I>) -> String {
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
    if answer.shallow {
        parts.push(SHALLOW.to_string());
    }
    if let Some(folder) = &answer.folder {
        let files = |n: usize| if n == 1 { "file" } else { "files" };
        match folder.held.len() {
            0 => {}
            n => parts.push(format!(
                "{n} {} of the working folder held at HEAD's reading",
                files(n)
            )),
        }
        match folder.broken.len() {
            0 => {}
            n => parts.push(format!("{n} {} of the working folder not read", files(n))),
        }
    }
    match answer.edited.as_ref().map_or(0, Vec::len) {
        0 => {}
        1 => parts.push("1 definition of the working folder edited since HEAD".to_string()),
        n => parts.push(format!(
            "{n} definitions of the working folder edited since HEAD"
        )),
    }
    match answer.inputs_changed.as_ref().map_or(0, Vec::len) {
        0 => {}
        1 => parts.push("1 file shown to the indexer differs from HEAD".to_string()),
        n => parts.push(format!("{n} files shown to the indexer differ from HEAD")),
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
    let head = match (answer.remainder.count, answer.question) {
        (0, _) if !parts.is_empty() => None,
        (1, "changes" | "origin") => Some("1 step is a guess".to_string()),
        (n, "changes" | "origin") => Some(format!("{n} steps are guesses")),
        // `reach` lists only the names on the way that might name the target.
        (n, "reach") => {
            let names = match n {
                1 => "1 name".to_string(),
                n => format!("{n} names"),
            };
            Some(match answer.remainder.listed {
                0 => format!("{names} not settled on the way, none of them a name of the target"),
                k => format!(
                    "{names} not settled on the way, {k} of them might name the target \
                     (--remainder lists those)"
                ),
            })
        }
        (1, _) => Some("1 place not settled (--remainder lists it)".to_string()),
        (n, _) => Some(format!("{n} places not settled (--remainder lists them)")),
    };
    head.into_iter().chain(parts).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::answer::{Counts, Elsewhere, Item, NOT_COVERED, Remainder};
    use crate::domain::folder_keys::FolderKeys;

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
            shallow: false,
            folder: None,
            edited: None,
            inputs_changed: None,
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
    fn guessed_steps_and_a_shallow_history() {
        let mut a = answer(false, 1, 0, 0);
        a.question = "changes";
        assert_eq!(status_line(&a), "1 step is a guess");
        a.shallow = true;
        assert_eq!(status_line(&a), "1 step is a guess; the history is shallow");
        let mut a = answer(false, 2, 0, 0);
        a.question = "origin";
        assert_eq!(status_line(&a), "2 steps are guesses");
        let mut a = answer(false, 0, 0, 0);
        a.question = "origin";
        a.shallow = true;
        assert_eq!(status_line(&a), "the history is shallow");
    }

    /// `reach` counts the names on the way, and of them those that might name the
    /// target, all of them however many are listed.
    #[test]
    fn the_status_line_of_reach() {
        let item = || Item {
            in_def: "a.x:f".to_string(),
            line: 1,
            text: "g".to_string(),
            why: "unresolved",
        };
        let reach = |unsettled: u32, named: usize| {
            let mut a = answer(false, unsettled, 0, 0);
            a.question = "reach";
            let places = (0..named).map(|_| (item(), "a.x")).collect();
            a.remainder = Remainder::new(unsettled, places, false);
            status_line(&a)
        };
        assert_eq!(
            reach(2, 1),
            "2 names not settled on the way, 1 of them might name the target (--remainder \
             lists those)"
        );
        assert_eq!(
            reach(1, 0),
            "1 name not settled on the way, none of them a name of the target"
        );
        assert_eq!(
            reach(3, 0),
            "3 names not settled on the way, none of them a name of the target"
        );
        assert_eq!(
            reach(1, 1),
            "1 name not settled on the way, 1 of them might name the target (--remainder \
             lists those)"
        );
        // The whole number, also past the limit of the items.
        assert_eq!(
            reach(80, 60),
            "80 names not settled on the way, 60 of them might name the target (--remainder \
             lists those)"
        );
    }

    /// The edited definitions of an answer about the working folder come after its held
    /// and broken files.
    #[test]
    fn the_edited_definitions() {
        let mut a = answer(false, 0, 0, 0);
        a.folder = Some(FolderKeys {
            base: "0".repeat(40),
            held: vec!["a.x".to_string()],
            broken: Vec::new(),
        });
        a.edited = Some(vec!["a.x:f".to_string()]);
        assert_eq!(
            status_line(&a),
            "1 file of the working folder held at HEAD's reading; 1 definition of the \
             working folder edited since HEAD"
        );
        a.folder.as_mut().unwrap().held.clear();
        a.edited = Some(vec!["a.x:f".to_string(), "a.x:g".to_string()]);
        assert_eq!(
            status_line(&a),
            "2 definitions of the working folder edited since HEAD"
        );
        a.edited = Some(Vec::new());
        a.complete = true;
        assert_eq!(status_line(&a), "complete");
    }

    #[test]
    fn an_answer_not_complete_with_nothing_unsettled_says_why() {
        assert_eq!(status_line(&answer(false, 0, 0, 2)), "2 files not read");
    }
}
