//! What `users`, `uses` and `reach` make of a table's lists: the addresses and places an
//! answer writes, as the view writes them, and the notes it carries.

use std::collections::BTreeMap;

use sorcerer_leyline_deps::domain::graph::DefId;
use sorcerer_leyline_deps::domain::lists::{
    Elsewhere as To, Lists, Reach, Unsettled, reach, target, whole, without_ordinals,
};
use sorcerer_leyline_deps::domain::places::Places;

use crate::domain::answer::{
    Answer, Counts, Elsewhere, Item, NOT_COVERED, Remainder, TARGET_NOT_COVERED,
};
use crate::domain::file_not_covered::files_not_covered;
use crate::domain::questions::tables::{Found, Tables, Target};
use crate::domain::questions::view::View;

/// How many of the places not settled, and of their directories, an answer lists.
#[derive(Clone, Copy)]
pub(crate) enum Listing {
    /// The first [`crate::domain::answer::LIMIT`] of each.
    UpToTheLimit,
    /// Every one (`--all`).
    Every,
}

/// The note of `users` of an implied member.
pub(crate) const IMPLIED_USERS: &str = "implied lists the definitions that write the name of the target's \
                             container; which of them call it is not known";
/// The note of `reach` between definitions of two languages.
pub(crate) const ACROSS: &str = "the two are in different languages: the dependency half follows no \
                      name from one to the other";
/// The note of `uses` of a target that holds other definitions.
pub(crate) const USES_WHOLE: &str = "the target holds other definitions: what they use is listed too, and \
                          nothing inside the target is listed";
/// The note of `reach` when a target holds other definitions.
pub(crate) const REACH_WHOLE: &str = "a target that holds other definitions stands for all of them";
/// The note of `uses` with something implied.
pub(crate) const IMPLIED_USES: &str = "implied lists the members a mention of their container implies; \
                            whether it is called is not known";

/// A table with nothing in it: where a target new in the working folder is answered
/// when its language has no table at HEAD.
pub(crate) fn no_table() -> Places {
    Places {
        texts: Vec::new(),
        files: Vec::new(),
        defs: Vec::new(),
        names: Vec::new(),
        unread: Vec::new(),
    }
}

/// The lists of a target that has nothing at HEAD.
pub(crate) fn no_lists() -> Lists {
    Lists {
        answer: Vec::new(),
        implied: Vec::new(),
        answer_places: 0,
        remainder: Vec::new(),
        elsewhere: Vec::new(),
        files_not_read: 0,
        target_not_covered: false,
        complete: true,
    }
}

/// The table of `target`: that of its definition at HEAD, else that of its language,
/// else none.
pub(crate) fn table_of<'t>(
    tables: &'t Tables,
    target: &Target,
    view: &View,
    empty: &'t Places,
) -> &'t Places {
    if let Some(f) = target.found {
        return &tables.tables[f.table];
    }
    let language = view
        .folder
        .as_ref()
        .and_then(|w| w.def(&target.here))
        .map(|(_, file, _)| file.language.name);
    match tables.languages.iter().position(|l| Some(*l) == language) {
        Some(table) => &tables.tables[table],
        None => empty,
    }
}

/// Whether the whole of `target` is more than its own definitions.
pub(crate) fn holds_others(places: &Places, target: &[DefId]) -> bool {
    whole(places, target).len() > target.len()
}

/// The addresses of `ids` as `view` writes them, without ordinals, sorted, each once;
/// those removed in the working folder left out.
pub(crate) fn addresses(places: &Places, ids: &[DefId], view: &View) -> Vec<String> {
    let mut out: Vec<String> = ids
        .iter()
        .filter_map(|&d| view.here(&places.defs[d as usize].address))
        .map(|a| without_ordinals(&a))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The places of `unsettled`, each with the path of its file, as `view` writes them;
/// those in a definition removed in the working folder left out.
pub(crate) fn places_of(
    places: &Places,
    unsettled: &[Unsettled],
    view: &View,
) -> Vec<(Item, String)> {
    unsettled
        .iter()
        .filter_map(|u| {
            let name = &places.names[u.name as usize];
            let here = view.here(&places.defs[name.def as usize].address)?;
            let path = view.path_of(&here, &places.file_of(name).path).to_string();
            let item = Item {
                in_def: without_ordinals(&here),
                line: name.line,
                text: places.texts[name.text as usize].clone(),
                why: u.why.as_str(),
            };
            Some((item, path))
        })
        .collect()
}

/// The remainder of `count` places of which `placed` are listed, as `listing` says.
pub(crate) fn remainder(count: u32, placed: Vec<(Item, String)>, listing: Listing) -> Remainder {
    let (items, paths): (Vec<Item>, Vec<String>) = placed.into_iter().unzip();
    let placed = items
        .into_iter()
        .zip(paths.iter().map(String::as_str))
        .collect();
    Remainder::new(count, placed, matches!(listing, Listing::Every))
}

/// What resolved to something else, by address without ordinals as `view` writes it,
/// `local` and `outside`: largest first, then a definition by its address, then
/// `local`, then `outside`, as [`Lists::elsewhere`] orders them. A definition removed in
/// the working folder is left out.
pub(crate) fn elsewhere(places: &Places, lists: &Lists, view: &View) -> Elsewhere {
    let mut by: BTreeMap<(u8, String), u32> = BTreeMap::new();
    for &(to, n) in &lists.elsewhere {
        let key = match to {
            To::Def(d) => match view.here(&places.defs[d as usize].address) {
                Some(here) => (0, without_ordinals(&here)),
                None => continue,
            },
            To::Local => (1, "local".to_string()),
            To::Outside => (2, "outside".to_string()),
        };
        *by.entry(key).or_default() += n;
    }
    let mut by: Vec<((u8, String), u32)> = by.into_iter().collect();
    // Stable: equal counts stay in the order of their keys.
    by.sort_by(|(_, a), (_, b)| b.cmp(a));
    Elsewhere {
        count: by.iter().map(|(_, n)| n).sum(),
        by: Counts(by.into_iter().map(|((_, key), n)| (key, n)).collect()),
    }
}

/// What the answer of `users` or `uses` is made from besides its lists: the question,
/// the table, the target as the answer writes it, the view and how many places it lists.
pub(crate) struct ListsOf<'a> {
    pub(crate) question: &'static str,
    pub(crate) places: &'a Places,
    pub(crate) here: &'a str,
    pub(crate) view: &'a View,
    pub(crate) listing: Listing,
}

/// The answer of `users` or `uses` of the definition `of` names, from `lists` of its
/// table: cut to the path `within` when one is given, with `notes` and the notes of the
/// lists after them.
pub(crate) fn answer(
    of: &ListsOf<'_>,
    lists: &Lists,
    within: Option<String>,
    mut notes: Vec<String>,
) -> Answer<Vec<String>> {
    let ListsOf {
        question,
        places,
        here,
        view,
        listing,
    } = *of;
    let answer = addresses(places, &lists.answer, view);
    let mut implied = addresses(places, &lists.implied, view);
    implied.retain(|a| !answer.contains(a));
    if lists.target_not_covered {
        notes.push(TARGET_NOT_COVERED.to_string());
    }
    if let Some(path) = &within {
        notes.push(format!("only files under {path}"));
    }
    let placed = places_of(places, &lists.remainder, view);
    Answer {
        question,
        target: without_ordinals(here),
        at: view.at.clone(),
        answer,
        complete: lists.complete,
        remainder: remainder(placed.len() as u32, placed, listing),
        elsewhere: elsewhere(places, lists, view),
        implied,
        within,
        files_not_read: lists.files_not_read,
        files_not_covered: files_not_covered(places),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: lists.target_not_covered,
        shallow: false,
        folder: None,
        edited: None,
        inputs_changed: None,
    }
}

/// What `reach` answers.
pub(crate) struct Reaches {
    /// Whether `a` reaches `b`.
    pub(crate) reaches: bool,
    /// From `a` to `b`, consecutive equal addresses once; empty when it does not reach.
    pub(crate) chain: Vec<String>,
    /// How many definitions were reached: every one when it does not reach; when it does,
    /// those reached when the chain was found.
    pub(crate) reached: u32,
}

/// What the answer of `reach` is made from besides its search: the table searched, the
/// two targets, the view and how many places it lists.
pub(crate) struct ReachOf<'a> {
    pub(crate) places: &'a Places,
    pub(crate) a: &'a Target,
    pub(crate) b: &'a Target,
    pub(crate) view: &'a View,
    pub(crate) listing: Listing,
}

/// The answer of `reach` of the two targets `of` names, from `searched`, the search of
/// its table, with `notes`; the places named on the way that the view leaves out are not
/// counted.
pub(crate) fn reach_answer(
    of: &ReachOf<'_>,
    searched: &Reach,
    notes: Vec<String>,
) -> Answer<Reaches> {
    let ReachOf {
        places,
        a,
        b,
        view,
        listing,
    } = *of;
    let chain = chain_addresses(places, searched.chain.as_deref().unwrap_or_default(), view);
    let placed = places_of(places, &searched.named, view);
    let named_left_out = (searched.named.len() - placed.len()) as u32;
    Answer {
        question: "reach",
        target: format!(
            "{} -> {}",
            without_ordinals(&a.here),
            without_ordinals(&b.here)
        ),
        at: view.at.clone(),
        answer: Reaches {
            reaches: searched.chain.is_some(),
            chain,
            reached: searched.reached,
        },
        complete: searched.complete,
        remainder: remainder(searched.unsettled - named_left_out, placed, listing),
        elsewhere: Elsewhere::none(),
        implied: Vec::new(),
        within: None,
        files_not_read: searched.files_not_read,
        files_not_covered: files_not_covered(places),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: false,
        shallow: false,
        folder: None,
        edited: None,
        inputs_changed: None,
    }
}

/// The search from `a` alone, with no end: a complete `no`, with `reached` as the
/// search from `a` gives it.
pub(crate) fn reach_from(places: &Places, a: DefId) -> Reach {
    let searched = reach(places, &target(places, a), &[]);
    Reach {
        chain: None,
        reached: searched.reached,
        unsettled: 0,
        named: Vec::new(),
        files_not_read: 0,
        complete: true,
    }
}

/// Whether the definition `a` reaches `b`, searched in the table of `a`, and the notes
/// of the answer. Two definitions of different tables, so of two languages, are joined
/// by no chain whatever the names on the way: the answer is a complete `no`, with
/// `reached` as the search from `a` gives it and a note that says why.
pub(crate) fn reach_between(tables: &[Places], a: Found, b: Found) -> (Reach, Vec<String>) {
    let places = &tables[a.table];
    if a.table != b.table {
        return (reach_from(places, a.def), vec![ACROSS.to_string()]);
    }
    let from = target(places, a.def);
    (reach(places, &from, &target(places, b.def)), Vec::new())
}

/// The addresses of `chain` as `view` writes them, without ordinals, consecutive equal
/// ones once.
pub(crate) fn chain_addresses(places: &Places, chain: &[DefId], view: &View) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for &d in chain {
        let Some(here) = view.here(&places.defs[d as usize].address) else {
            continue;
        };
        let address = without_ordinals(&here);
        if out.last() != Some(&address) {
            out.push(address);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_deps::{Kind, PlacedName, PlacesDef, PlacesFile, Settled};

    fn commit_view() -> View {
        View {
            at: String::new(),
            folder: None,
        }
    }

    /// A table of one file, `path`, with a module and the functions `f` and `g`; `f`
    /// writes `g`, resolved, and a name that is not settled.
    fn table(path: &str) -> Places {
        let def = |name: &str, container: Option<DefId>| PlacesDef {
            address: match name {
                "" => path.to_string(),
                name => format!("{path}:{name}"),
            },
            file: 0,
            container,
            own: 0,
            implied: false,
        };
        let name = |line: u32, what: Settled| PlacedName {
            def: 1,
            line,
            start: line * 10,
            text: 0,
            bare: true,
            follows: None,
            what,
            kind: Kind::Other,
            bound: Vec::new(),
        };
        Places {
            texts: vec![String::new()],
            files: vec![PlacesFile {
                path: path.to_string(),
                not_covered: None,
                aliases: Vec::new(),
                partial: false,
            }],
            defs: vec![def("", None), def("f", Some(0)), def("g", Some(0))],
            names: vec![
                name(2, Settled::Defs(vec![2])),
                name(3, Settled::Unresolved),
            ],
            unread: Vec::new(),
        }
    }

    #[test]
    fn reach_across_two_tables_is_a_complete_no() {
        let tables = [table("a.x"), table("b.y")];
        let a = Found { table: 0, def: 1 };
        let (r, notes) = reach_between(&tables, a, Found { table: 1, def: 2 });
        assert_eq!(r.chain, None);
        // `f` and the `g` it writes.
        assert_eq!(r.reached, 2);
        assert_eq!(r.unsettled, 0);
        assert!(r.named.is_empty());
        assert!(r.complete);
        assert_eq!(
            notes,
            [
                "the two are in different languages: the dependency half follows no name from \
              one to the other"
            ]
        );
        // In one table, the search as `reach` makes it, and no note.
        let (r, notes) = reach_between(&tables, a, Found { table: 0, def: 2 });
        assert_eq!(r.chain, Some(vec![1, 2]));
        assert!(notes.is_empty());
    }

    /// The fake index gives the parts of one definition one symbol, so a place resolves
    /// to both and is counted under the first: the merging of two parts' counts is
    /// checked here, with the order it gives.
    #[test]
    fn two_parts_are_one_key_with_their_counts_added() {
        let mut places = table("a.x");
        places.defs[2].address = "a.x:f#2".to_string();
        let lists = Lists {
            answer: Vec::new(),
            implied: Vec::new(),
            answer_places: 0,
            remainder: Vec::new(),
            elsewhere: vec![(To::Outside, 4), (To::Def(1), 3), (To::Def(2), 2)],
            files_not_read: 0,
            target_not_covered: false,
            complete: true,
        };
        let e = elsewhere(&places, &lists, &commit_view());
        assert_eq!(e.count, 9);
        assert_eq!(
            e.by.0,
            [("a.x:f".to_string(), 5), ("outside".to_string(), 4)]
        );
    }

    /// From the command line no chain holds two equal addresses in a row, since `reach`
    /// takes no edge between the parts of one definition; the rule is checked here.
    #[test]
    fn consecutive_equal_addresses_are_written_once() {
        let mut places = table("a.x");
        places.defs[2].address = "a.x:f#2".to_string();
        assert_eq!(
            chain_addresses(&places, &[0, 1, 2, 1], &commit_view()),
            ["a.x", "a.x:f"]
        );
    }
}
