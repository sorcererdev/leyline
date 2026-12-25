//! The few sentences that say a change in plain words, made from counts by fixed
//! wording. Nothing here is a number of its own: every one is counted from the input.

use std::collections::{BTreeMap, HashMap};

use crate::domain::describe::DescribedReach;
use crate::domain::describe::any_half_had;
use crate::domain::layout::{Def, Input, Item};
use crate::domain::renames::{files_counted, renamed_files};
use crate::domain::tree::directory;

/// The first definition at each address.
pub(crate) fn index(defs: &[Def]) -> HashMap<&str, &Def> {
    let mut map = HashMap::new();
    for def in defs {
        map.entry(def.address.as_str()).or_insert(def);
    }
    map
}

/// The file of every item: the path of the definition at its address, `B`'s list and
/// `A`'s for a removal. An address that neither list holds is taken for a module's or
/// a member's, and its file is what stands before the first colon.
pub(crate) fn files_of(input: &Input) -> Vec<String> {
    let a = index(&input.a);
    let b = index(&input.b);
    input
        .items
        .iter()
        .map(|item| {
            let (first, second) = if item.change == "removed" {
                (&a, &b)
            } else {
                (&b, &a)
            };
            let address = item.address.as_str();
            first
                .get(address)
                .or_else(|| second.get(address))
                .map(|def| def.path.clone())
                .unwrap_or_else(|| address.split(':').next().unwrap_or("").to_string())
        })
        .collect()
}

fn count(items: &[Item], kinds: &[&str]) -> usize {
    items
        .iter()
        .filter(|item| kinds.contains(&item.change.as_str()))
        .count()
}

/// `n` with the plural wording, or with the singular when it is 1; nothing for 0.
fn clause(n: usize, plural: &str, singular: &str) -> Option<String> {
    match n {
        0 => None,
        1 => Some(format!("1 {singular}")),
        _ => Some(format!("{n} {plural}")),
    }
}

/// One sentence of clauses joined with `, ` and the last with ` and `; none if no clause.
fn sentence(clauses: Vec<Option<String>>) -> Option<String> {
    let clauses: Vec<String> = clauses.into_iter().flatten().collect();
    let (last, first) = clauses.split_last()?;
    if first.is_empty() {
        Some(format!("{last}."))
    } else {
        Some(format!("{} and {last}.", first.join(", ")))
    }
}

fn folder_name(dir: &str) -> &str {
    if dir.is_empty() {
        "the top folder"
    } else {
        dir
    }
}

/// What is said of the change: the sentences of its items, then, when its reach was
/// asked and some item is listed, the sentences of the reach.
pub(crate) fn sentences(input: &Input, reach: Option<&DescribedReach>) -> Vec<String> {
    let mut out = changes_told(input);
    if let Some(reach) = reach
        && !input.items.is_empty()
    {
        out.extend(reach_told(reach, input.within.as_deref()));
    }
    out
}

/// The sentences of what the change reaches, by fixed wording; each number is a count of
/// a list of `reach`.
fn reach_told(reach: &DescribedReach, within: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    // With no dependency half had for any language the engine never looked for users, so
    // it says nothing of them, nor of those outside the path.
    if any_half_had(&reach.languages) {
        out.push(match reach.total {
            0 => "The engine found no other definition that uses what changed.".to_string(),
            1 => "1 other definition uses what changed, directly or through others.".to_string(),
            total => {
                format!("{total} other definitions use what changed, directly or through others.")
            }
        });
        let outside = within.unwrap_or_default();
        match reach.elsewhere {
            0 => {}
            1 => out.push(format!("1 more is outside {outside}.")),
            more => out.push(format!("{more} more are outside {outside}.")),
        }
    }
    match reach.not_known.len() {
        0 => {}
        1 => out.push("For 1 file the engine cannot tell what uses it.".to_string()),
        files => out.push(format!(
            "For {files} files the engine cannot tell what uses them."
        )),
    }
    match reach.cannot_speak_for.len() {
        0 => {}
        1 => out.push(
            "For 1 definition edited here the engine cannot tell what it now uses.".to_string(),
        ),
        edited => out.push(format!(
            "For {edited} definitions edited here the engine cannot tell what they now use."
        )),
    }
    out
}

fn changes_told(input: &Input) -> Vec<String> {
    let items = &input.items;
    let mut out = Vec::new();

    let (held, broken) = input
        .folder
        .as_ref()
        .map_or((0, 0), |folder| (folder.held.len(), folder.broken.len()));
    let unread = input.files_not_read as usize + broken;
    if unread == 1 {
        out.push("1 file could not be read, so what changed in it is not shown.".to_string());
    } else if unread > 1 {
        out.push(format!(
            "{unread} files could not be read, so what changed in them is not shown."
        ));
    }
    if held == 1 {
        out.push(
            "1 file has a syntax error and is shown as it was at the last commit.".to_string(),
        );
    } else if held > 1 {
        out.push(format!(
            "{held} files have a syntax error and are shown as they were at the last commit."
        ));
    }

    if items.is_empty() {
        out.push("Nothing differs in the code.".to_string());
        return out;
    }

    let files = files_of(input);
    // A file whose path changed stands at its new path.
    let renamed: HashMap<&str, &str> = renamed_files(input).into_iter().collect();
    let mut touched: Vec<&str> = files
        .iter()
        .map(|file| renamed.get(file.as_str()).copied().unwrap_or(file.as_str()))
        .collect();
    touched.sort_unstable();
    touched.dedup();
    let total = items.len();
    let noun = if total == 1 {
        "1 definition (a function, a class or the like) differs".to_string()
    } else {
        format!("{total} definitions (functions, classes and the like) differ")
    };
    let total_files = files_counted(input);
    if total_files == 1 {
        out.push(format!("{noun}, in the only file."));
    } else {
        out.push(format!(
            "{noun}, in {} of {total_files} files.",
            touched.len()
        ));
    }

    let changed = count(items, &["body_changed", "identifiers_changed"]);
    out.extend(sentence(vec![
        clause(count(items, &["added"]), "were added", "was added"),
        clause(count(items, &["removed"]), "were removed", "was removed"),
        clause(changed, "were changed", "was changed"),
    ]));
    out.extend(sentence(vec![
        clause(
            count(items, &["moved"]),
            "were moved or renamed with nothing else changed",
            "was moved or renamed with nothing else changed",
        ),
        clause(
            count(items, &["references_updated"]),
            "only had names updated",
            "only had names updated",
        ),
        clause(
            count(items, &["reordered"]),
            "had their parts put in another order",
            "had its parts put in another order",
        ),
    ]));

    let mut folders: BTreeMap<&str, usize> = BTreeMap::new();
    for file in &files {
        *folders.entry(directory(file)).or_default() += 1;
    }
    // Most first, then by path: the map is in path order and the sort is stable.
    let mut ranked: Vec<(&str, usize)> = folders.into_iter().collect();
    ranked.sort_by_key(|x| std::cmp::Reverse(x.1));
    let named = |(dir, n): &(&str, usize)| format!("{} ({n})", folder_name(dir));
    match ranked.as_slice() {
        [only] => out.push(format!("All of it is in {}.", folder_name(only.0))),
        [one, two] => out.push(format!(
            "It is in two folders: {} and {}.",
            named(one),
            named(two)
        )),
        [one, two, three, ..] => out.push(format!(
            "The folders with the most are {}, {} and {}.",
            named(one),
            named(two),
            named(three)
        )),
        [] => {}
    }
    out
}
