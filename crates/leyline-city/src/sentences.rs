//! The few sentences that say a change in plain words, made from counts by fixed
//! wording. Nothing here is a number of its own: every one is counted from the input.

use std::collections::{BTreeMap, HashMap};

use crate::tree::directory;
use crate::{Def, Input, Item};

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

pub(crate) fn sentences(input: &Input) -> Vec<String> {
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
    let mut touched: Vec<&str> = files.iter().map(String::as_str).collect();
    touched.sort_unstable();
    touched.dedup();
    let total = items.len();
    let noun = if total == 1 {
        "1 definition (a function, a class or the like) differs".to_string()
    } else {
        format!("{total} definitions (functions, classes and the like) differ")
    };
    out.push(format!(
        "{noun}, in {} of {} files.",
        touched.len(),
        input.files
    ));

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
